# WinRust mods

Mods add your own features to WinRust: global hotkeys, commands in the search card and programs that start at logon.

## The mod store

Open the search card (Alt+Space or Win+S) and type `mods`. Every mod in this folder is listed: Enter installs it (you see exactly what it runs and confirm first), Enter on an installed one removes it. Words after `mods` filter the list (`mods network`). Installed mods live in `%APPDATA%\WinRust\mods\`; the search card picks up changes the next time it opens, no restart needed.

## Writing a mod

A mod is a `.txt` file:

```text
# lines starting with # are comments
hotkey Win+Shift+T = wt.exe
command Restart Explorer = taskkill /f /im explorer.exe
startup Clipboard tool = ditto.exe
```

- `hotkey <combo> = <command>`: a global shortcut. Modifiers `Win`, `Ctrl`, `Alt`, `Shift` (at least one), then a letter, a digit, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Esc`, arrows, `Home`, `End`, `Insert`, `Delete`. A combo another program already holds is skipped.
- `command <name> = <command>`: a row in the search card when you type part of the name.
- `startup <name> = <command>`: started at logon (when the search card starts) and right after the mod is installed.
- Commands run like the Run box (Win+R): a program, a script, a folder, a URL, with arguments. Always with your normal rights; a mod can never run as administrator by itself.

To try a mod, drop the file into `%APPDATA%\WinRust\mods\` (type `mods` in the search card, then pick **Mods folder**).

## Adding your mod to the store

Open a pull request that adds:

1. your file to this folder (`name.txt`: letters, digits, `-`, `_`);
2. one line to [`index.txt`](index.txt): `name.txt | Name | What it does`.

A test checks that `index.txt` and the files match and that every file is a valid mod. After the merge the mod shows up in everyone's store.
