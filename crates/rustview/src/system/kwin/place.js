// RustView's place helper, loaded into KWin by RustView on native Wayland and removed when it quits. Wayland tells
// no program where its window is; KWin knows. The script reports where the user moved or resized RustView's main
// window to, so RustView can open it there next time (through a KWin window rule). A window that opens maximized never
// had a normal place in KWin, so its first restore would land in the corner: the script puts it at PLACE (the place the
// rule opens it at) instead. It also ties RustView's dialogs to the window they were opened from, as X11's WM_TRANSIENT_FOR
// does (winit cannot say it on Wayland): a dialog opens centered on that window, and activating that window brings the
// dialog to the front. Placeholders are filled in by the app.
const SERVICE = "%SERVICE%";
const PID = %PID%;
const TITLE = "%TITLE%";
const PLACE = %PLACE%;
// Captions of RustView's windows that are not dialogs (the main window is TITLE).
const NOT_DIALOGS = %NOT_DIALOGS%;
// Modal dialogs and the settings window are called "RustView - ..."; the color picker (named after what it picks) stays above its
// parent without locking it, so activating the parent does not bring it to the front.
const MODAL_PREFIX = TITLE + " - ";
// The app maximizes a window that was maximized at quit right as it appears.
const OPENING_MS = 3000;

function report(w) {
    const g = w.frameGeometry;
    callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Moved", Math.round(g.x), Math.round(g.y));
}

function restoreToPlace(w) {
    const opened = Date.now();
    let armed = w.maximizeMode !== 0;
    w.maximizedChanged.connect(function () {
        if (w.maximizeMode !== 0) {
            armed = armed || Date.now() - opened < OPENING_MS;
            return;
        }
        if (!armed) {
            return;
        }
        armed = false;
        if (w.move) {
            return; // dragged out of the maximized state: the user places it
        }
        const g = w.frameGeometry;
        w.frameGeometry = { x: PLACE.x, y: PLACE.y, width: g.width, height: g.height };
    });
    w.interactiveMoveResizeStarted.connect(function () {
        armed = false;
    });
}

function own(w) {
    return w && w.pid === PID && !w.deleted;
}

function isDialog(w) {
    return own(w) && w.caption !== TITLE && NOT_DIALOGS.indexOf(w.caption) < 0;
}

// RustView's window that had the focus last (a dialog's parent), and the open dialogs with their parents, newest last.
let lastOwnActive = null;
let dialogs = [];

function centerOn(dialog, parent) {
    const p = parent.frameGeometry;
    const d = dialog.frameGeometry;
    const area = workspace.clientArea(KWin.PlacementArea, parent);
    const x = Math.max(area.x, Math.min(p.x + (p.width - d.width) / 2, area.x + area.width - d.width));
    const y = Math.max(area.y, Math.min(p.y + (p.height - d.height) / 2, area.y + area.height - d.height));
    dialog.frameGeometry = { x: Math.round(x), y: Math.round(y), width: d.width, height: d.height };
}

function adoptDialog(w) {
    let parent = own(lastOwnActive) && lastOwnActive !== w ? lastOwnActive : null;
    if (!parent) {
        parent = workspace.windowList().find(function (o) { return own(o) && o.caption === TITLE; }) || null;
    }
    if (parent) {
        centerOn(w, parent);
    }
    dialogs.push({ dialog: w, parent: parent, modal: w.caption.indexOf(MODAL_PREFIX) === 0 });
    w.closed.connect(function () {
        dialogs = dialogs.filter(function (e) { return e.dialog !== w; });
    });
}

workspace.windowActivated.connect(function (w) {
    if (!own(w)) {
        return;
    }
    // The parent of an open modal dialog was activated (a click on it): the dialog comes to the front, as on X11.
    for (let i = dialogs.length - 1; i >= 0; i--) {
        const e = dialogs[i];
        if (e.modal && e.parent === w && own(e.dialog) && !e.dialog.minimized) {
            workspace.activeWindow = e.dialog;
            return;
        }
    }
    lastOwnActive = w;
});

function adopt(w) {
    if (isDialog(w)) {
        adoptDialog(w);
        return;
    }
    if (!own(w) || w.caption !== TITLE) {
        return;
    }
    w.interactiveMoveResizeFinished.connect(function () {
        report(w);
    });
    if (PLACE) {
        restoreToPlace(w);
    }
}

workspace.windowAdded.connect(adopt);
workspace.windowList().forEach(function (w) {
    if (own(w) && w.caption === TITLE) {
        adopt(w);
    }
});
lastOwnActive = own(workspace.activeWindow) ? workspace.activeWindow : null;
