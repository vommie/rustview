// RustView's place helper, loaded into KWin by RustView on native Wayland and removed when it quits. Wayland tells
// no program where its window is; KWin knows. The script reports every place RustView's main window gets while it is a normal
// window (dragged, moved by a key, tiled, sent to another output), and for a maximized window sent to another output its normal
// place moved along, so RustView can open it there next time (through a KWin window rule). A window that opens maximized never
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

// The place reported last and the one before (frame position and size, and the area of the output it was on, KWin's logical
// coordinates).
let last = null;
let prev = null;
// The normal place as it was while the window was maximized: where the first restore of a window that opened maximized goes.
let whileMaximized = null;

function sendPlace(w, x, y) {
    const g = w.frameGeometry;
    const place = { x: Math.round(x), y: Math.round(y), width: Math.round(g.width), height: Math.round(g.height),
                    area: w.output ? w.output.geometry : null };
    if (last && last.x === place.x && last.y === place.y) {
        last = place;
        return;
    }
    prev = last;
    last = place;
    callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Moved", place.x, place.y);
}

function report(w) {
    const g = w.frameGeometry;
    sendPlace(w, g.x, g.y);
}

// Every change of a normal window's place counts, however it came about: a drag (reported when it ends), a key, a tile, a move
// to another output, a script.
function onGeometry(w) {
    if (w.move || w.resize || w.fullScreen || w.minimized || w.maximizeMode !== 0) {
        return;
    }
    report(w);
}

// The window was just maximized or made fullscreen: when its geometry reached the new state a moment before the state itself (a
// report of the maximized frame as a place), the place before it counts again.
function onState(w) {
    if (w.maximizeMode === 0 && !w.fullScreen) {
        onGeometry(w);
        return;
    }
    const g = w.frameGeometry;
    if (last && prev && last.x === Math.round(g.x) && last.y === Math.round(g.y) && last.width === Math.round(g.width)
        && last.height === Math.round(g.height)) {
        last = prev;
        prev = null;
        callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Moved", last.x, last.y);
    }
    whileMaximized = last;
}

// A maximized (or fullscreen) window went to another output (Window to Next Screen and the like): its last normal place moves
// along to the new output, which is where KWin puts it when it is restored there, so the next start opens it on that output.
function followOutput(w) {
    if (w.maximizeMode === 0 && !w.fullScreen) {
        onGeometry(w);
        return;
    }
    if (!last || !last.area || !w.output) {
        return;
    }
    const from = last.area;
    const to = w.output.geometry;
    if (from.x === to.x && from.y === to.y) {
        return;
    }
    const x = Math.max(to.x, Math.min(last.x - from.x + to.x, to.x + to.width - Math.min(last.width, to.width)));
    const y = Math.max(to.y, Math.min(last.y - from.y + to.y, to.y + to.height - Math.min(last.height, to.height)));
    prev = last;
    last = { x: Math.round(x), y: Math.round(y), width: last.width, height: last.height, area: to };
    whileMaximized = last;
    callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Moved", last.x, last.y);
}

// The output the main window is on (KWin's: the one under its center), for the Multiview's "other monitor than the main window".
function reportOutput(w) {
    if (w.output) {
        callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Output", w.output.name);
    }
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
        const to = whileMaximized || PLACE; // PLACE, or where it went since (another output)
        w.frameGeometry = { x: to.x, y: to.y, width: g.width, height: g.height };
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
    if (PLACE) {
        const g = w.frameGeometry;
        last = { x: PLACE.x, y: PLACE.y, width: Math.round(g.width), height: Math.round(g.height),
                 area: w.output ? w.output.geometry : null };
        whileMaximized = last;
    }
    w.interactiveMoveResizeFinished.connect(function () {
        onGeometry(w);
    });
    w.frameGeometryChanged.connect(function () {
        onGeometry(w);
    });
    w.maximizedChanged.connect(function () {
        onState(w);
    });
    w.fullScreenChanged.connect(function () {
        onState(w);
    });
    w.outputChanged.connect(function () {
        reportOutput(w);
        followOutput(w);
    });
    reportOutput(w);
    if (PLACE) {
        restoreToPlace(w);
    }
    // Where the window really opened (the rule's place, which may be newer than the saved one after a killed run).
    onGeometry(w);
}

workspace.windowAdded.connect(adopt);
workspace.windowList().forEach(function (w) {
    if (own(w) && w.caption === TITLE) {
        adopt(w);
    }
});
lastOwnActive = own(workspace.activeWindow) ? workspace.activeWindow : null;
// RustView waits for this: the proof that KWin runs the script (a loaded script KWin never ran sends nothing).
callDBus(SERVICE, "/Place", "io.github.vommie.rustview.Place", "Hello");
