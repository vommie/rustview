// Brings RustView's main window to the front (loaded once per request by `activate.rs`, then unloaded): a start that forwarded
// files had no activation token, and a script's activation is the user's own in KWin.
(function () {
    const pid = %PID%;
    const title = %TITLE%;
    const windows = workspace.windowList();
    for (let i = 0; i < windows.length; i++) {
        const w = windows[i];
        if (w.pid === pid && w.caption === title && w.normalWindow) {
            w.minimized = false;
            workspace.activeWindow = w;
            return;
        }
    }
})();
