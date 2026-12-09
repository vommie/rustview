//! The requests the primary instance takes: its own command line at start and every `Activate`/`Open` another process forwards.
//! They are queued from any thread (the D-Bus connection's) and handled on the UI thread by the handler the application installs
//! once its window and library are ready; requests that come before that wait in the queue, so none is lost while `RustView` starts.

use std::cell::RefCell;
use std::path::PathBuf;
use std::sync::Mutex;

/// What another process (or this one's command line) asks for.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct Request {
    /// The files and folders to open, absolute; empty = only bring the window to the front.
    pub paths: Vec<PathBuf>,
    /// Activation token of the launching program (Wayland `xdg_activation_v1`, `platform_data["activation-token"]`).
    pub activation_token: Option<String>,
    /// Startup notification id (X11, `platform_data["desktop-startup-id"]`); its `_TIME<n>` part is the launch timestamp.
    pub startup_id: Option<String>,
    /// The request came from another process (the window is activated); `false` for this process's own command line.
    pub forwarded: bool,
}

type Handler = Box<dyn Fn(Request)>;

/// Requests not handled yet, and whether a handler is installed on the UI thread.
static QUEUE: Mutex<(Vec<Request>, bool)> = Mutex::new((Vec::new(), false));

thread_local! {
    static HANDLER: RefCell<Option<Handler>> = const { RefCell::new(None) };
}

/// Queues `request`; once a handler is installed it runs on the UI thread at its next turn.
pub fn submit(request: Request) {
    let ready = {
        let Ok(mut queue) = QUEUE.lock() else { return };
        queue.0.push(request);
        queue.1
    };
    if ready && let Err(e) = slint::invoke_from_event_loop(drain) {
        tracing::warn!(error = %e, "[SingleInstance] A forwarded request could not reach the UI thread");
    }
}

/// Installs the handler (UI thread, once the window and library are ready) and hands it every request that came before.
pub fn install(handler: impl Fn(Request) + 'static) {
    HANDLER.with(|slot| *slot.borrow_mut() = Some(Box::new(handler)));
    if let Ok(mut queue) = QUEUE.lock() {
        queue.1 = true;
    }
    drain();
}

/// Hands the queued requests to the handler (UI thread).
fn drain() {
    let pending = match QUEUE.lock() {
        Ok(mut queue) => std::mem::take(&mut queue.0),
        Err(_) => return,
    };
    HANDLER.with(|slot| {
        let slot = slot.borrow();
        let Some(handler) = slot.as_ref() else {
            return;
        };
        for request in pending {
            handler(request);
        }
    });
}
