//! "Before / after": the memory the Windows shell used before WinRust was installed against what the shell uses now.
//! The installer saves the "before" once (first install), the topbar draws the share card from it.
use std::path::PathBuf;
use windows_sys::Win32::{
    Foundation::CloseHandle,
    System::{
        ProcessStatus::{K32GetProcessMemoryInfo, PROCESS_MEMORY_COUNTERS},
        Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION},
    },
};

/// The stock shell's processes: what WinRust replaces or switches off.
pub const STOCK: &[&str] = &[
    "explorer.exe", "SearchHost.exe", "SearchApp.exe", "SearchIndexer.exe", "StartMenuExperienceHost.exe", "ShellExperienceHost.exe",
    "Widgets.exe", "WidgetService.exe", "TextInputHost.exe", "PhoneExperienceHost.exe",
];
/// WinRust's own resident programs.
pub const OURS: &[&str] = &["topbar.exe", "reshell.exe", "rs.exe", "rs-launcher.exe", "rust-explorer.exe", "rs-shell.exe"];

/// (working set bytes, process count) of the running processes named in `names`, any case.
pub fn measure(names: &[&str]) -> (u64, usize) {
    crate::proc::list()
        .into_iter()
        .filter(|(_, n)| names.iter().any(|m| m.eq_ignore_ascii_case(n)))
        .filter_map(|(pid, _)| working_set(pid))
        .fold((0, 0), |(b, c), ws| (b + ws, c + 1))
}

fn working_set(pid: u32) -> Option<u64> {
    unsafe {
        let h = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, 0, pid);
        if h.is_null() {
            return None;
        }
        let mut m: PROCESS_MEMORY_COUNTERS = std::mem::zeroed();
        m.cb = size_of::<PROCESS_MEMORY_COUNTERS>() as u32;
        let ok = K32GetProcessMemoryInfo(h, &mut m, m.cb) != 0;
        CloseHandle(h);
        ok.then_some(m.WorkingSetSize as u64)
    }
}

/// %ProgramData%\plugin-launcher\before.txt: "<bytes> <processes>", readable by every user.
pub fn before_file() -> PathBuf {
    PathBuf::from(std::env::var("ProgramData").unwrap_or(r"C:\ProgramData".into())).join(r"plugin-launcher\before.txt")
}

/// Saves the stock shell's footprint, only the first time (a later install would measure WinRust's own changes).
pub fn save_before() {
    let f = before_file();
    if f.exists() {
        return;
    }
    let (b, n) = measure(STOCK);
    if n > 0 {
        let _ = std::fs::create_dir_all(f.parent().unwrap()).and_then(|_| std::fs::write(&f, format!("{b} {n}\n")));
    }
}

pub fn load_before() -> Option<(u64, usize)> {
    parse(&std::fs::read_to_string(before_file()).ok()?)
}

fn parse(s: &str) -> Option<(u64, usize)> {
    let mut it = s.split_whitespace();
    Some((it.next()?.parse().ok()?, it.next()?.parse().ok()?))
}

/// What the shell uses now: the stock processes still running plus ours.
pub fn now() -> (u64, usize) {
    let (a, b) = (measure(STOCK), measure(OURS));
    (a.0 + b.0, a.1 + b.1)
}

#[cfg(test)]
mod tests {
    #[test]
    fn parses_saved_line() {
        assert_eq!(super::parse("383778816 7\n"), Some((383778816, 7)));
        assert_eq!(super::parse("garbage"), None);
    }

    #[test]
    fn measures_something() {
        // this test process itself is not in the lists; the system always runs at least one known name somewhere
        let (b, n) = super::measure(&["svchost.exe"]);
        assert!(n == 0 || b > 0);
    }
}
