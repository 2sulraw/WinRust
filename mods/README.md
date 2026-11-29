# WinRust mods

Mods add your own features to WinRust: global hotkeys, commands in the search card, programs that start at logon, and small scripts.

## The mod store

Open Start: **Mod store** is pinned at the top and opens the store window (typing `mods` in the search card, Alt+Space / Win+S, opens it too). Every mod in this folder is a card, checked ones first; the tabs show all, checked or installed mods, and typing searches names, descriptions and authors:

- **✓ Checked by a moderator**: a WinRust moderator reviewed this exact file and signed it. WinRust verifies the signature and the file's hash before installing; a file changed after the review loses the mark and is refused.
- **Not checked**: in the catalog but not reviewed yet. You are warned before installing.

**Install** shows what the mod is and does and asks first; **Remove** takes it away. Installed mods live in `%APPDATA%\WinRust\mods\`; the search card picks up changes the next time it opens.

## Script mods (`.rhai`)

The WinRust mod language: a small sandboxed scripting language ([Rhai](https://rhai.rs) syntax). A script **cannot** start programs, read or write files, load other code or use the network, and a runaway loop is stopped, so a script mod cannot harm the system.

```rust
// name: Date stamp
// author: your-github-name
// description: Win+Shift+D puts the date and time on the clipboard
hotkey("Win+Shift+D", || set_clipboard(now()));
command("Copy date", || {
    set_clipboard(now());
    notify("Copied: " + now());
});
```

The head comment (`name`, `author`, `description`) is shown in the store. The top level runs once when the mod loads; put the work into the closures.

| Function | What it does |
|---|---|
| `hotkey(combo, \|\| ...)` | runs the closure on a global shortcut (`"Win+Shift+D"`, see the key names below) |
| `command(name, \|\| ...)` | adds a row to the search card |
| `open(target)` | opens a web page (`https://...`), a Settings page (`ms-settings:...`), a shell folder (`shell:...`), a folder or a document. Never a program or a script: returns `false` |
| `notify(text)`, `notify(title, text)` | shows a message |
| `clipboard()`, `set_clipboard(text)` | reads / writes the clipboard text |
| `now()` | the local date and time, `"2026-11-29 12:00:00"` |

Everything else is plain Rhai: variables, `if`, loops, functions, strings, numbers, arrays, maps.

## Command mods (`.txt`)

One line per feature:

```text
# lines starting with # are comments
hotkey Win+Shift+T = wt.exe
command Restart Explorer = taskkill /f /im explorer.exe
startup Clipboard tool = ditto.exe
```

- `hotkey <combo> = <command>`: a global shortcut.
- `command <name> = <command>`: a row in the search card.
- `startup <name> = <command>`: started at logon and right after the mod is installed.

Commands run like the Run box (Win+R) with your normal rights: unlike scripts they can start any program, so they get a closer review.

Key names: modifiers `Win`, `Ctrl`, `Alt`, `Shift` (at least one), then a letter, a digit, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Esc`, arrows, `Home`, `End`, `Insert`, `Delete`. A combo another program already holds is skipped.

To try a mod, drop the file into `%APPDATA%\WinRust\mods\` (type `mods` in the search card, then pick **Mods folder**).

## Publishing a mod

1. Open a pull request that adds your file to this folder (`name.txt` or `name.rhai`: letters, digits, `-`, `_`) and one line to [`index.txt`](index.txt): `name.rhai | Name | What it does`. CI checks that the catalog and the files match, that command mods are valid and that scripts load.
2. A moderator reviews the code. Accepted mods are merged and signed: they appear in everyone's store with **✓ Checked by a moderator**, no WinRust update needed.

### For moderators

After reviewing a mod (and its every later change):

```powershell
powershell -ExecutionPolicy Bypass -File scripts\sign-mods.ps1 name.rhai
```

It writes the file's SHA-256 into `verified.txt` and signs the list into `verified.sig` with the project key (the same key as the update manifests). Commit both with the mod. Files in this folder keep LF line ends (`.gitattributes`), so the hash matches what GitHub serves.
