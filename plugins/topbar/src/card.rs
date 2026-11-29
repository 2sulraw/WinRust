//! topbar: the "before / after" card. The memory of the Windows shell before WinRust (saved by the installer on the first
//! install) against what the shell uses now, drawn as a 1200×630 picture (the size social sites preview), saved to
//! Pictures\Screenshots and copied to the clipboard, ready to paste into a chat or a post. Only measured numbers.
use super::*;
use winrust_common::footprint;

const W: i32 = 1200;
const H: i32 = 630;

fn mb(b: u64) -> u64 {
    (b + 524_288) / 1_048_576
}

/// "-87%" when the shell got lighter, "+12%" when heavier; None without a saved "before".
pub(crate) fn change(before: u64, now: u64) -> Option<String> {
    (before > 0).then(|| {
        let p = (now as f64 / before as f64 - 1.0) * 100.0;
        format!("{}{}%", if p < 0.0 { "\u{2212}" } else { "+" }, p.abs().round())
    })
}

pub(crate) unsafe fn share() {
    let before = footprint::load_before();
    let now = footprint::now();
    let pl = pal();
    let (scr, dc) = (GetDC(null_mut()), CreateCompatibleDC(GetDC(null_mut())));
    let bmp = CreateCompatibleBitmap(scr, W, H);
    ReleaseDC(null_mut(), scr);
    let old = SelectObject(dc, bmp);
    let fill = |l: i32, t: i32, r: i32, b: i32, c: u32| {
        let br = CreateSolidBrush(c);
        FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, br);
        DeleteObject(br);
    };
    let face = wide(ui_face());
    let put = |s: &str, x: i32, y: i32, px: i32, wt: i32, c: u32| {
        let f = CreateFontW(-px, 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
        let o = SelectObject(dc, f as _);
        SetTextColor(dc, c);
        let w = wide(s);
        TextOutW(dc, x, y, w.as_ptr(), w.len() as i32 - 1);
        SelectObject(dc, o);
        DeleteObject(f as _);
    };
    SetBkMode(dc, TRANSPARENT as i32);
    fill(0, 0, W, H, pl.bg);
    fill(0, 0, 14, H, pl.accent);
    put("WinRust", 80, 60, 64, 700, pl.text);
    put(t!("Память оболочки Windows", "Windows shell memory", ja: "Windows シェルのメモリ", pt: "Memória do shell do Windows", zh: "Windows 外壳内存"), 80, 140, 30, 400, pl.dim);
    let (nb, nn) = now;
    let full = 1000 - 80;
    let bar = |y: i32, label: &str, b: u64, n: usize, max: u64, c: u32| {
        put(&format!("{label}: {} MB  ·  {n} {}", mb(b), t!("проц.", "processes", ja: "プロセス", pt: "processos", zh: "个进程")), 80, y, 30, 600, pl.text);
        fill(80, y + 48, 80 + ((full as u64 * b / max.max(1)) as i32).max(6), y + 84, c);
    };
    match before {
        Some((bb, bn)) => {
            let max = bb.max(nb);
            bar(220, t!("До WinRust", "Before WinRust", ja: "WinRust 導入前", pt: "Antes da WinRust", zh: "安装 WinRust 前"), bb, bn, max, pl.dim);
            bar(340, t!("Сейчас", "Now", ja: "現在", pt: "Agora", zh: "现在"), nb, nn, max, pl.accent);
            if let Some(c) = change(bb, nb) {
                put(&c, 80, 460, 96, 700, pl.accent);
            }
        }
        None => {
            bar(220, t!("Сейчас", "Now", ja: "現在", pt: "Agora", zh: "现在"), nb, nn, nb, pl.accent);
            put(t!("Замер «до» не сохранён (установлено до v0.7)", "No \"before\" measurement (installed before v0.7)", ja: "導入前の計測はありません (v0.7 より前にインストール)", pt: "Sem medição \"antes\" (instalado antes da v0.7)", zh: "没有“安装前”的测量（v0.7 之前安装）"), 80, 360, 26, 400, pl.dim);
        }
    }
    put("github.com/Lemxy/WinRust", 80, H - 70, 26, 400, pl.dim);
    SelectObject(dc, old);
    DeleteDC(dc);
    let msg = match save_bitmap_as(bmp, "WinRust") {
        Some(n) => tf!("Карточка сохранена: {n}\nи скопирована в буфер обмена", "Card saved: {n}\nand copied to the clipboard", ja: "カードを保存しました: {n}\nクリップボードにもコピーしました", pt: "Cartão salvo: {n}\ne copiado para a área de transferência", zh: "卡片已保存：{n}\n并已复制到剪贴板"),
        None => t!("Не удалось сохранить карточку", "Could not save the card", ja: "カードを保存できませんでした", pt: "Não foi possível salvar o cartão", zh: "无法保存卡片").to_string(),
    };
    let bar = BAR.load(Relaxed) as HWND;
    KillTimer(bar, 2);
    show_tip(msg, GetSystemMetrics(SM_CXSCREEN) / 2);
    SetTimer(bar, 6, 3500, None); // timer 6 hides the tip
}

#[cfg(test)]
mod tests {
    #[test]
    fn change_sign() {
        assert_eq!(super::change(400, 50).as_deref(), Some("\u{2212}88%"));
        assert_eq!(super::change(100, 112).as_deref(), Some("+12%"));
        assert_eq!(super::change(0, 5), None);
        assert_eq!(super::mb(1_048_576 * 3), 3);
    }
}
