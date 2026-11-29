//! rust-explorer --bin: the Recycle Bin window. It reads the bin itself ($Recycle.Bin\<user SID>\$I* on every local drive)
//! and restores / deletes by moving or removing the $R files, so it works without Explorer.
#![allow(unsafe_op_in_unsafe_fn)] // Win32 calls throughout, as in main.rs
use super::{date_text, icon_of, menu, put, size_text, ui, w, warn};
use std::{cell::RefCell, fs, io, path::{Path, PathBuf}, ptr};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::{Controls::*, Shell::*, WindowsAndMessaging::*}};
use winrust_common::{t, tf};

pub struct Item { pub info: PathBuf, pub data: PathBuf, pub orig: PathBuf, pub size: u64, pub deleted: u64, pub dir: bool }

thread_local! {
    static ITEMS: RefCell<Vec<Item>> = const { RefCell::new(Vec::new()) };
    static BG: std::cell::Cell<HBRUSH> = const { std::cell::Cell::new(ptr::null_mut()) };
    static CTL: std::cell::Cell<(HWND, [HWND; 4])> = const { std::cell::Cell::new((ptr::null_mut(), [ptr::null_mut(); 4])) };
}

const RESTORE: usize = 101;
const DELETE: usize = 102;
const RESTORE_ALL: usize = 103;
const EMPTY: usize = 104;

/// A `$I` file: u64 version (1 up to Windows 8, 2 since Windows 10), u64 size, u64 FILETIME of the deletion, then the
/// original path: version 1 a fixed 260 chars, version 2 a u32 length (chars with the nul) and the chars.
pub fn parse_info(b: &[u8]) -> Option<(u64, u64, String)> {
    let u = |o: usize| b.get(o..o + 8).map(|s| u64::from_le_bytes(s.try_into().unwrap()));
    let (ver, size, time) = (u(0)?, u(8)?, u(16)?);
    let (start, n): (usize, usize) = match ver {
        1 => (24, 260),
        2 => (28, u32::from_le_bytes(b.get(24..28)?.try_into().ok()?) as usize),
        _ => return None,
    };
    let raw = b.get(start..start.checked_add(n.checked_mul(2)?)?)?;
    let chars: Vec<u16> = raw.chunks_exact(2).map(|c| u16::from_le_bytes([c[0], c[1]])).take_while(|&c| c != 0).collect();
    (!chars.is_empty()).then(|| (size, time, String::from_utf16_lossy(&chars)))
}

/// The SID of the user this runs as: each user's bin is a folder named after it (an elevated window must not show others').
fn user_sid() -> Option<String> {
    use windows_sys::Win32::{Security::{Authorization::ConvertSidToStringSidW, GetTokenInformation, TokenUser, TOKEN_QUERY, TOKEN_USER}, System::Threading::{GetCurrentProcess, OpenProcessToken}};
    unsafe {
        let mut tok = ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), TOKEN_QUERY, &mut tok) == 0 { return None; }
        let mut buf = [0u64; 64];
        let mut need = 0;
        let ok = GetTokenInformation(tok, TokenUser, buf.as_mut_ptr() as _, size_of_val(&buf) as u32, &mut need) != 0;
        CloseHandle(tok);
        if !ok { return None; }
        let mut s = ptr::null_mut();
        if ConvertSidToStringSidW((*(buf.as_ptr() as *const TOKEN_USER)).User.Sid, &mut s) == 0 { return None; }
        let out = super::wstr(s);
        LocalFree(s as _);
        Some(out)
    }
}

/// Fixed and removable drives: those have a bin (network and optical drives have none).
fn drives() -> Vec<String> {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let mask = unsafe { GetLogicalDrives() };
    (0..26u8).filter(|i| mask & (1 << i) != 0).map(|i| format!("{}:\\", (b'A' + i) as char)).filter(|d| matches!(unsafe { GetDriveTypeW(w(d).as_ptr()) }, 2 | 3)).collect()
}

/// Everything in the user's bin, the latest deletion first.
pub fn list() -> Vec<Item> {
    let Some(sid) = user_sid() else { return vec![] };
    let mut v = vec![];
    for root in drives() {
        let dir = PathBuf::from(format!(r"{root}$Recycle.Bin\{sid}"));
        let Ok(rd) = fs::read_dir(&dir) else { continue };
        for e in rd.flatten() {
            let name = e.file_name().to_string_lossy().into_owned();
            let Some(rest) = name.strip_prefix("$I") else { continue };
            let data = dir.join(format!("$R{rest}"));
            let Ok(m) = fs::symlink_metadata(&data) else { continue }; // a $I left without its file
            let Some((size, deleted, orig)) = fs::read(e.path()).ok().as_deref().and_then(parse_info) else { continue };
            v.push(Item { info: e.path(), data, orig: orig.into(), size, deleted, dir: m.is_dir() });
        }
    }
    v.sort_by(|a, b| b.deleted.cmp(&a.deleted));
    v
}

/// Where a restored item goes: its old place, or "name (2).ext", "name (3).ext"... when something is there now.
pub fn free_name(p: &Path, taken: impl Fn(&Path) -> bool) -> PathBuf {
    if !taken(p) { return p.to_path_buf(); }
    let stem = p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    (2..).map(|n| p.with_file_name(format!("{stem} ({n}){ext}"))).find(|c| !taken(c)).unwrap()
}

/// Puts an item back where it was deleted from (the $R file is on the same drive: a rename).
pub fn restore(it: &Item) -> io::Result<PathBuf> {
    let to = free_name(&it.orig, |p| fs::symlink_metadata(p).is_ok());
    if let Some(d) = to.parent() { fs::create_dir_all(d)?; }
    fs::rename(&it.data, &to)?;
    let _ = fs::remove_file(&it.info);
    Ok(to)
}

/// Deletes an item for good.
pub fn purge(it: &Item) -> io::Result<()> {
    remove_all(&it.data)?;
    let _ = fs::remove_file(&it.info);
    Ok(())
}

/// Removes a file or a folder tree, read-only files too. Links and junctions are removed, never followed.
fn remove_all(p: &Path) -> io::Result<()> {
    let m = fs::symlink_metadata(p)?;
    if m.permissions().readonly() {
        let mut pm = m.permissions();
        pm.set_readonly(false);
        let _ = fs::set_permissions(p, pm);
    }
    if m.is_dir() && !m.file_type().is_symlink() {
        for e in fs::read_dir(p)? { remove_all(&e?.path())?; }
        fs::remove_dir(p)
    } else if m.is_dir() {
        fs::remove_dir(p)
    } else {
        fs::remove_file(p)
    }
}

// ---------- the window ----------

pub fn run() {
    unsafe {
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("RxBin");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: inst, lpszClassName: cls.as_ptr(), hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW), hIcon: LoadIconW(inst, 1 as _), hbrBackground: CreateSolidBrush(ui::pal().bg), ..std::mem::zeroed() });
        let h = CreateWindowExW(0, cls.as_ptr(), w(title()).as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, ui::sc(900), ui::sc(560), ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
        ui::dark_title(h);
        ShowWindow(h, SW_SHOWNORMAL);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

fn title() -> &'static str { t!("Корзина", "Recycle Bin", ja: "ごみ箱", pt: "Lixeira", zh: "回收站") }

unsafe fn create(h: HWND) {
    let inst = GetModuleHandleW(ptr::null());
    let font = ui::font(14, 400, "Segoe UI");
    let theme = if winrust_common::style::style().light() { "Explorer" } else { "DarkMode_Explorer" };
    let labels = [
        (RESTORE, t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原")),
        (DELETE, t!("Удалить навсегда", "Delete permanently", ja: "完全に削除", pt: "Excluir permanentemente", zh: "永久删除")),
        (RESTORE_ALL, t!("Восстановить все", "Restore all", ja: "すべて元に戻す", pt: "Restaurar tudo", zh: "全部还原")),
        (EMPTY, t!("Очистить корзину", "Empty Recycle Bin", ja: "ごみ箱を空にする", pt: "Esvaziar Lixeira", zh: "清空回收站")),
    ];
    let mut btns = [ptr::null_mut(); 4];
    for (k, (id, lbl)) in labels.into_iter().enumerate() {
        let b = CreateWindowExW(0, w("BUTTON").as_ptr(), w(lbl).as_ptr(), WS_CHILD | WS_VISIBLE | WS_TABSTOP | BS_PUSHBUTTON as u32, 0, 0, 0, 0, h, id as _, inst, ptr::null());
        SendMessageW(b, WM_SETFONT, font as usize, 1);
        SetWindowTheme(b, w(theme).as_ptr(), ptr::null());
        btns[k] = b;
    }
    let style = WS_CHILD | WS_VISIBLE | WS_TABSTOP | LVS_REPORT as u32 | LVS_SHOWSELALWAYS as u32 | LVS_SHAREIMAGELISTS as u32;
    let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), style, 0, 0, 0, 0, h, ptr::null_mut(), inst, ptr::null());
    put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize);
    let mut fi: SHFILEINFOW = std::mem::zeroed();
    let il = SHGetFileInfoW(w("C:\\").as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON);
    put(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, il as isize);
    let cols = [
        (t!("Имя", "Name", ja: "名前", pt: "Nome", zh: "名称"), 260),
        (t!("Исходное расположение", "Original location", ja: "元の場所", pt: "Local original", zh: "原位置"), 300),
        (t!("Дата удаления", "Date deleted", ja: "削除日時", pt: "Data de exclusão", zh: "删除日期"), 150),
        (t!("Размер", "Size", ja: "サイズ", pt: "Tamanho", zh: "大小"), 100),
    ];
    for (i, (text, width)) in cols.into_iter().enumerate() {
        let mut s = w(text);
        let mut c: LVCOLUMNW = std::mem::zeroed();
        c.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT;
        c.fmt = if i == 3 { LVCFMT_RIGHT } else { LVCFMT_LEFT };
        c.pszText = s.as_mut_ptr();
        c.cx = ui::sc(width);
        put(list, LVM_INSERTCOLUMNW, i, &c as *const _ as isize);
    }
    ui::style_list(list);
    CTL.set((list, btns));
    reload(h);
}

/// Reads the bin again and shows it.
unsafe fn reload(h: HWND) {
    let (lst, _) = CTL.get();
    let items = list();
    put(lst, LVM_DELETEALLITEMS, 0, 0);
    for (i, it) in items.iter().enumerate() {
        let name = it.orig.file_name().map_or_else(|| it.orig.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
        let mut s = w(&name);
        let mut lv: LVITEMW = std::mem::zeroed();
        lv.mask = LVIF_TEXT | LVIF_IMAGE;
        lv.iItem = i as i32;
        lv.pszText = s.as_mut_ptr();
        lv.iImage = icon_of(&it.orig, it.dir);
        put(lst, LVM_INSERTITEMW, 0, &lv as *const _ as isize);
        let parent = it.orig.parent().map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
        for (sub, text) in [(1, parent), (2, date_text(it.deleted)), (3, size_text(it.size))] {
            let mut s = w(&text);
            let mut lv: LVITEMW = std::mem::zeroed();
            lv.iSubItem = sub;
            lv.pszText = s.as_mut_ptr();
            put(lst, LVM_SETITEMTEXTW, i, &lv as *const _ as isize);
        }
    }
    let n = items.len();
    ITEMS.set(items);
    let text = if n == 0 { title().to_string() } else { format!("{} — {}", title(), n) };
    SetWindowTextW(h, w(&text).as_ptr());
}

fn selected() -> Vec<usize> {
    let (list, _) = CTL.get();
    let (mut v, mut i) = (vec![], -1isize);
    loop {
        i = put(list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
        if i < 0 { return v; }
        v.push(i as usize);
    }
}

fn ask(h: HWND, text: &str) -> bool {
    unsafe { MessageBoxW(h, w(text).as_ptr(), w(title()).as_ptr(), MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2) == IDYES }
}

/// Runs `op` on the items at `idx`; the ones that failed are named in one message.
unsafe fn each(h: HWND, idx: &[usize], op: impl Fn(&Item) -> io::Result<()>) {
    let failed: Vec<String> = ITEMS.with_borrow(|v| idx.iter().filter_map(|&i| v.get(i)).filter_map(|it| op(it).err().map(|e| format!("{}: {e}", it.orig.display()))).collect());
    reload(h);
    if !failed.is_empty() { warn(h, &failed.join("\n")); }
}

unsafe fn command(h: HWND, id: usize) {
    let all: Vec<usize> = (0..ITEMS.with_borrow(|v| v.len())).collect();
    match id {
        RESTORE => each(h, &selected(), |it| restore(it).map(|_| ())),
        RESTORE_ALL => each(h, &all, |it| restore(it).map(|_| ())),
        DELETE => {
            let sel = selected();
            if !sel.is_empty() && ask(h, &tf!("Удалить навсегда ({})? Это нельзя отменить.", "Delete {} item(s) permanently? This cannot be undone.", ja: "{} 個の項目を完全に削除しますか? 元に戻せません。", pt: "Excluir {} item(ns) permanentemente? Isso não pode ser desfeito.", zh: "永久删除 {} 个项目？此操作无法撤消。", sel.len())) {
                each(h, &sel, purge);
            }
        }
        EMPTY => {
            if !all.is_empty() && ask(h, &tf!("Очистить корзину ({})? Это нельзя отменить.", "Empty the Recycle Bin ({} item(s))? This cannot be undone.", ja: "ごみ箱を空にしますか ({} 個)? 元に戻せません。", pt: "Esvaziar a Lixeira ({} item(ns))? Isso não pode ser desfeito.", zh: "清空回收站（{} 个项目）？此操作无法撤消。", all.len())) {
                SHEmptyRecycleBinW(h, ptr::null(), SHERB_NOCONFIRMATION);
                reload(h);
            }
        }
        _ => {}
    }
}

unsafe fn layout(h: HWND) {
    let (list, btns) = CTL.get();
    let mut r: RECT = std::mem::zeroed();
    GetClientRect(h, &mut r);
    let (pad, bh) = (ui::sc(8), ui::sc(32));
    let mut x = pad;
    for b in btns {
        let mut s = [0u16; 64];
        let n = GetWindowTextW(b, s.as_mut_ptr(), 64);
        let bw = ui::sc(28) + n * ui::sc(8);
        MoveWindow(b, x, pad, bw, bh, 1);
        x += bw + pad;
    }
    MoveWindow(list, 0, bh + 2 * pad, r.right, (r.bottom - bh - 2 * pad).max(0), 1);
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_CREATE => { create(h); 0 }
        WM_SIZE => { layout(h); 0 }
        WM_COMMAND => { command(h, wp & 0xFFFF); 0 }
        WM_DRAWITEM | WM_MEASUREITEM if menu::message(h, m, lp) => 1,
        WM_CTLCOLORBTN => BG.with(|b| { if b.get().is_null() { b.set(CreateSolidBrush(ui::pal().bg)) } b.get() }) as LRESULT, // the corners round the buttons
        WM_NOTIFY => {
            let nm = &*(lp as *const NMHDR);
            if nm.hwndFrom != CTL.get().0 { return DefWindowProcW(h, m, wp, lp); }
            match nm.code {
                LVN_KEYDOWN => match (*(lp as *const NMLVKEYDOWN)).wVKey {
                    0x2E => command(h, DELETE),
                    0x74 => reload(h), // F5
                    _ => {}
                },
                NM_RCLICK if !selected().is_empty() => {
                    let pm = CreatePopupMenu();
                    menu::item(pm, RESTORE, "\u{E7A7}", t!("Восстановить", "Restore", ja: "元に戻す", pt: "Restaurar", zh: "还原"), false);
                    menu::item(pm, DELETE, "\u{E74D}", t!("Удалить навсегда", "Delete permanently", ja: "完全に削除", pt: "Excluir permanentemente", zh: "永久删除"), false);
                    let id = menu::track(h, pm);
                    if id > 0 { command(h, id as usize); }
                }
                _ => {}
            }
            0
        }
        WM_DESTROY => { PostQuitMessage(0); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    fn v2(path: &str) -> Vec<u8> {
        let p: Vec<u16> = path.encode_utf16().chain([0]).collect();
        let mut b = [2u64, 1234, 99].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        b.extend((p.len() as u32).to_le_bytes());
        b.extend(p.iter().flat_map(|c| c.to_le_bytes()));
        b
    }

    #[test]
    fn reads_info_files() {
        assert_eq!(super::parse_info(&v2(r"C:\Users\a\Отчёт.txt")), Some((1234, 99, r"C:\Users\a\Отчёт.txt".into())));
        let mut v1 = [1u64, 5, 7].iter().flat_map(|x| x.to_le_bytes()).collect::<Vec<u8>>();
        v1.extend(r"D:\x".encode_utf16().chain(std::iter::repeat(0)).take(260).flat_map(|c| c.to_le_bytes()));
        assert_eq!(super::parse_info(&v1), Some((5, 7, r"D:\x".into())));
        assert!(super::parse_info(&v2("")).is_none()); // no path
        assert!(super::parse_info(&v2(r"C:\a")[..30]).is_none()); // cut short
        assert!(super::parse_info(&[3u8; 40]).is_none()); // unknown version
    }

    #[test]
    fn restore_picks_a_free_name() {
        use std::path::Path;
        let taken = |p: &Path| [r"C:\a\b.txt", r"C:\a\b (2).txt"].contains(&p.to_str().unwrap());
        assert_eq!(super::free_name(Path::new(r"C:\a\c.txt"), taken), Path::new(r"C:\a\c.txt"));
        assert_eq!(super::free_name(Path::new(r"C:\a\b.txt"), taken), Path::new(r"C:\a\b (3).txt"));
    }
}
