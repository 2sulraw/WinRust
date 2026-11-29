# WinRust mods

A mod is a `.txt` file in `%APPDATA%\WinRust\mods\`. The search card (Alt+Space / Win+S) reads them each time it opens: no restart needed.

```text
# lines starting with # are comments
hotkey Win+Shift+T = wt.exe
command Restart Explorer = taskkill /f /im explorer.exe
```

- `hotkey <combo> = <command>`: a global shortcut. Modifiers `Win`, `Ctrl`, `Alt`, `Shift` (at least one), then a letter, a digit, `F1`–`F24`, `Space`, `Enter`, `Tab`, `Esc`, arrows, `Home`, `End`, `Insert`, `Delete`. A combo another program already holds is skipped.
- `command <name> = <command>`: a row in the search card when you type part of the name.
- Commands run like the Run box (Win+R), always with your normal rights, never as administrator.

Type `mods` in the search card to open the folder. To share a mod, open a pull request that adds a file to this folder.
