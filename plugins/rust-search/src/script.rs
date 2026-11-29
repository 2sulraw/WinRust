//! Script mods (`*.rhai` in %APPDATA%\WinRust\mods\): a small, sandboxed language for the community's own features.
//!
//! ```text
//! // name: Date stamp
//! hotkey("Win+Shift+D", || set_clipboard(now()));
//! command("Open GitHub", || open("https://github.com"));
//! ```
//!
//! The script's top level runs once when it is loaded and registers hotkeys and search-card commands; their closures run
//! later on a worker thread. A script sees only the functions below: it cannot start programs, read or write files, load
//! other code or reach the network, and runaway loops stop after a fixed number of operations.
use rhai::{AST, Engine, FnPtr};
use std::sync::{Arc, Mutex};

#[derive(Default)]
struct Reg {
    hotkeys: Vec<(String, FnPtr)>,
    commands: Vec<(String, FnPtr)>,
}

pub struct Script {
    engine: Engine,
    ast: AST,
    pub hotkeys: Vec<(String, FnPtr)>,
    pub commands: Vec<(String, FnPtr)>,
}

/// What `open()` may open: web pages, Windows settings pages, shell folders, existing folders and documents. Never a
/// program or a script (an .exe, a shortcut, a .bat ...): a script mod must not be able to run code outside the sandbox.
pub fn may_open(t: &str) -> bool {
    let l = t.trim().to_ascii_lowercase();
    if l.starts_with("https://") || l.starts_with("http://") || l.starts_with("ms-settings:") || l.starts_with("shell:") {
        return true;
    }
    const RUNS: &[&str] = &[
        "exe", "com", "bat", "cmd", "ps1", "psm1", "vbs", "vbe", "js", "jse", "wsf", "wsh", "msi", "msp", "scr", "pif", "lnk", "url", "reg", "hta", "cpl", "msc", "jar", "appref-ms", "application", "settingcontent-ms", "library-ms", "search-ms",
    ];
    let p = std::path::Path::new(t.trim());
    p.is_absolute() && (p.is_dir() || (p.is_file() && p.extension().is_some_and(|e| !RUNS.contains(&e.to_string_lossy().to_ascii_lowercase().as_str()))))
}

/// The host side of the API, so tests can run scripts without touching the desktop.
pub struct Host {
    pub open: fn(&str),
    pub notify: fn(&str, &str),
    pub clipboard: fn() -> String,
    pub set_clipboard: fn(&str),
    pub now: fn() -> String,
}

fn engine(host: &Host, reg: Option<Arc<Mutex<Reg>>>) -> Engine {
    let mut e = Engine::new();
    e.set_max_operations(2_000_000);
    e.set_max_call_levels(48);
    e.set_max_expr_depths(64, 32);
    e.set_max_string_size(1 << 20);
    e.set_max_array_size(100_000);
    e.set_max_map_size(100_000);
    e.disable_symbol("eval");
    e.on_print(|_| {});
    e.on_debug(|_, _, _| {});
    let (open, notify, clip, set_clip, now) = (host.open, host.notify, host.clipboard, host.set_clipboard, host.now);
    e.register_fn("open", move |t: &str| -> bool {
        let ok = may_open(t);
        if ok {
            open(t);
        }
        ok
    });
    e.register_fn("notify", move |text: &str| notify("WinRust", text));
    e.register_fn("notify", move |title: &str, text: &str| notify(title, text));
    e.register_fn("clipboard", move || clip());
    e.register_fn("set_clipboard", move |t: &str| set_clip(t));
    e.register_fn("now", move || now());
    if let Some(reg) = reg {
        let r = reg.clone();
        e.register_fn("hotkey", move |combo: &str, f: FnPtr| r.lock().unwrap().hotkeys.push((combo.to_string(), f)));
        e.register_fn("command", move |name: &str, f: FnPtr| reg.lock().unwrap().commands.push((name.to_string(), f)));
    } else {
        // after loading: registering again from a callback does nothing
        e.register_fn("hotkey", |_: &str, _: FnPtr| {});
        e.register_fn("command", |_: &str, _: FnPtr| {});
    }
    e
}

/// Compiles the script and runs its top level once (registration). Errors carry the line.
pub fn load(src: &str, host: &Host) -> Result<Script, String> {
    let reg = Arc::new(Mutex::new(Reg::default()));
    let loader = engine(host, Some(reg.clone()));
    let ast = loader.compile(src).map_err(|e| e.to_string())?;
    loader.run_ast(&ast).map_err(|e| e.to_string())?;
    drop(loader);
    let r = std::mem::take(&mut *reg.lock().unwrap());
    Ok(Script { engine: engine(host, None), ast, hotkeys: r.hotkeys, commands: r.commands })
}

/// Only compiles: the store's check before a downloaded script is saved.
pub fn check(src: &str, host: &Host) -> Result<(), String> {
    engine(host, None).compile(src).map(|_| ()).map_err(|e| e.to_string())
}

impl Script {
    pub fn call(&self, f: &FnPtr) -> Result<(), String> {
        f.call::<rhai::Dynamic>(&self.engine, &self.ast, ()).map(|_| ()).map_err(|e| e.to_string())
    }
}

/// `// name: ...`, `// author: ...`, `// description: ...` from the head comment.
pub fn header<'a>(src: &'a str, key: &str) -> Option<&'a str> {
    src.lines().take_while(|l| l.trim_start().starts_with("//") || l.trim().is_empty()).find_map(|l| {
        let (k, v) = l.trim_start().trim_start_matches('/').split_once(':')?;
        k.trim().eq_ignore_ascii_case(key).then(|| v.trim())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Mutex as M;
    static LOG: M<Vec<String>> = M::new(Vec::new());
    fn host() -> Host {
        Host {
            open: |t| LOG.lock().unwrap().push(format!("open {t}")),
            notify: |a, b| LOG.lock().unwrap().push(format!("notify {a}: {b}")),
            clipboard: || "clip".into(),
            set_clipboard: |t| LOG.lock().unwrap().push(format!("set {t}")),
            now: || "2026-11-29 12:00".into(),
        }
    }

    #[test]
    fn registers_and_calls() {
        let s = load("// name: Stamp\nlet x = 2;\nhotkey(\"Win+Shift+D\", || set_clipboard(now()));\ncommand(\"Say\", || notify(\"hi \" + x + clipboard()));", &host()).unwrap();
        assert_eq!(s.hotkeys[0].0, "Win+Shift+D");
        assert_eq!(s.commands[0].0, "Say");
        s.call(&s.hotkeys[0].1).unwrap();
        s.call(&s.commands[0].1).unwrap();
        let log = LOG.lock().unwrap().clone();
        assert!(log.contains(&"set 2026-11-29 12:00".to_string()));
        assert!(log.contains(&"notify WinRust: hi 2clip".to_string()), "{log:?}");
    }

    #[test]
    fn sandbox_holds() {
        assert!(load("loop {}", &host()).err().unwrap().contains("operations"), "a runaway loop stops");
        assert!(load("eval(\"1\")", &host()).is_err(), "no eval");
        assert!(load("import \"x\" as y;", &host()).is_err(), "no modules");
        let s = load("command(\"x\", || open(\"C:\\\\Windows\\\\System32\\\\cmd.exe\"))", &host()).unwrap();
        s.call(&s.commands[0].1).unwrap();
        assert!(!LOG.lock().unwrap().iter().any(|l| l.contains("cmd.exe")), "programs are refused");
        assert!(may_open("https://github.com") && may_open("ms-settings:display"));
        assert!(!may_open("C:\\Windows\\System32\\cmd.exe") && !may_open("notepad") && !may_open("file.lnk"));
        assert!(may_open("C:\\Windows"), "an existing folder");
        assert!(check("let = ;", &host()).is_err());
    }

    #[test]
    fn head_comment() {
        let src = "// name: Date stamp\n// author: lemxy\n\nhotkey(\"Win+D\", || 1);\n// name: not this";
        assert_eq!(header(src, "name"), Some("Date stamp"));
        assert_eq!(header(src, "Author"), Some("lemxy"));
        assert_eq!(header(src, "description"), None);
    }

    /// Every script mod in the repository's store folder compiles and loads (checked on every PR).
    #[test]
    fn repo_scripts_load() {
        let d = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../mods");
        for e in std::fs::read_dir(d).unwrap().flatten().filter(|e| e.path().extension().is_some_and(|x| x == "rhai")) {
            let src = std::fs::read_to_string(e.path()).unwrap();
            load(&src, &host()).unwrap_or_else(|err| panic!("{}: {err}", e.path().display()));
            assert!(header(&src, "name").is_some(), "{}: no // name: line", e.path().display());
        }
    }
}
