//! Mods: small text files in %APPDATA%\WinRust\mods\*.txt that add hotkeys and search-card commands.
//!
//! ```text
//! # Quick terminal
//! hotkey Win+Shift+T = wt.exe
//! command Restart Wi-Fi = netsh interface set interface "Wi-Fi" disable
//! ```
//!
//! rs-launcher reads them (with the user's own rights, never elevated) each time the card opens.
use std::path::PathBuf;

#[derive(Debug, PartialEq, Clone)]
pub enum Mod {
    /// RegisterHotKey modifiers (MOD_ALT 1, MOD_CONTROL 2, MOD_SHIFT 4, MOD_WIN 8), virtual key, command line.
    Hotkey { mods: u32, vk: u32, cmd: String },
    Command { name: String, cmd: String },
}

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("APPDATA").map(|a| PathBuf::from(a).join(r"WinRust\mods"))
}

/// Every mod line of every file, files in name order. Bad lines are skipped.
pub fn load() -> Vec<Mod> {
    let Some(d) = dir() else { return vec![] };
    let mut files: Vec<PathBuf> = std::fs::read_dir(d).into_iter().flatten().flatten().map(|e| e.path()).filter(|p| p.extension().is_some_and(|e| e.eq_ignore_ascii_case("txt"))).collect();
    files.sort();
    files.iter().filter_map(|f| std::fs::read_to_string(f).ok()).flat_map(|t| parse(&t)).collect()
}

pub fn parse(text: &str) -> Vec<Mod> {
    text.lines().filter_map(line).collect()
}

fn line(l: &str) -> Option<Mod> {
    let l = l.trim().trim_start_matches('\u{FEFF}');
    let (kind, rest) = l.split_once(char::is_whitespace)?;
    let (what, cmd) = rest.split_once('=')?;
    let (what, cmd) = (what.trim(), cmd.trim());
    if cmd.is_empty() || what.is_empty() {
        return None;
    }
    match kind.to_ascii_lowercase().as_str() {
        "hotkey" => combo(what).map(|(mods, vk)| Mod::Hotkey { mods, vk, cmd: cmd.into() }),
        "command" => Some(Mod::Command { name: what.into(), cmd: cmd.into() }),
        _ => None,
    }
}

/// "Win+Shift+T" → (MOD_WIN | MOD_SHIFT, 'T'). At least one modifier: a bare key would be taken from every app.
pub fn combo(s: &str) -> Option<(u32, u32)> {
    let (mut mods, mut vk) = (0, None);
    for p in s.split('+').map(str::trim) {
        match p.to_ascii_lowercase().as_str() {
            "win" => mods |= 8,
            "ctrl" | "control" => mods |= 2,
            "alt" => mods |= 1,
            "shift" => mods |= 4,
            k if vk.is_none() => vk = Some(key(k)?),
            _ => return None,
        }
    }
    (mods != 0).then_some(())?;
    Some((mods, vk?))
}

fn key(k: &str) -> Option<u32> {
    let b = k.as_bytes();
    if b.len() == 1 && b[0].is_ascii_alphanumeric() {
        return Some(b[0].to_ascii_uppercase() as u32);
    }
    if let Some(n) = k.strip_prefix('f').and_then(|n| n.parse::<u32>().ok()).filter(|n| (1..=24).contains(n)) {
        return Some(0x6F + n);
    }
    Some(match k {
        "space" => 0x20,
        "enter" => 0x0D,
        "tab" => 0x09,
        "esc" | "escape" => 0x1B,
        "home" => 0x24,
        "end" => 0x23,
        "up" => 0x26,
        "down" => 0x28,
        "left" => 0x25,
        "right" => 0x27,
        "delete" | "del" => 0x2E,
        "insert" | "ins" => 0x2D,
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_lines() {
        let m = parse("# comment\nhotkey Win+Shift+T = wt.exe\ncommand Restart Wi-Fi = netsh a = b\nhotkey T = x\nbogus line\ncommand = x\n");
        assert_eq!(m, vec![Mod::Hotkey { mods: 12, vk: b'T' as u32, cmd: "wt.exe".into() }, Mod::Command { name: "Restart Wi-Fi".into(), cmd: "netsh a = b".into() }]);
    }

    #[test]
    fn combos() {
        assert_eq!(combo("Ctrl+Alt+F5"), Some((3, 0x74)));
        assert_eq!(combo("win+space"), Some((8, 0x20)));
        assert_eq!(combo("Win+A+B"), None);
        assert_eq!(combo("Q"), None);
    }
}
