// name: Date stamp
// author: Lemxy
// description: Win+Shift+D puts the date and time on the clipboard; "Copy date" in the search card does the same
hotkey("Win+Shift+D", || set_clipboard(now()));
command("Copy date", || {
    set_clipboard(now());
    notify("Copied: " + now());
});
