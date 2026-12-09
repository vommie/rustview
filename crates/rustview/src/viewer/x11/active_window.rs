//! Bringing a top level window to the front (EWMH `_NET_ACTIVE_WINDOW`), for a file another start forwarded. With the launch's
//! timestamp (the `_TIME<n>` part of its startup id) the request is an application's (source 1), which the window manager's focus
//! stealing prevention weighs against what the user did since; without one it comes as the user's own request (source 2, like a
//! pager or a task bar), because the user just started `RustView` again.

use super::session::Session;
use super::wm_state::{SOURCE_APPLICATION, send_to_window_manager};

/// "Pager" (an explicit user request) as the source of the client message.
const SOURCE_PAGER: u32 = 2;

/// The timestamp of a startup notification id (`..._TIME<n>`), `None` without one.
pub fn startup_timestamp(startup_id: &str) -> Option<u32> {
    let (_, rest) = startup_id.rsplit_once("_TIME")?;
    let digits: String = rest.chars().take_while(char::is_ascii_digit).collect();
    digits.parse().ok().filter(|&t| t != 0)
}

/// Asks the window manager to activate `window_xid` (restored when it is minimized).
pub fn activate_x11_window(window_xid: u64, startup_id: Option<&str>) -> bool {
    let Some(window) = u32::try_from(window_xid).ok().filter(|&xid| xid != 0) else {
        return false;
    };
    let Ok(session) = Session::open("activating the window") else {
        return false;
    };
    let Some(active) = session.atom("_NET_ACTIVE_WINDOW", false) else {
        return false;
    };
    let (source, time) = match startup_id.and_then(startup_timestamp) {
        Some(time) => (SOURCE_APPLICATION, time),
        None => (SOURCE_PAGER, x11rb::CURRENT_TIME),
    };
    send_to_window_manager(&session, window, active, [source, time, 0, 0, 0]);
    session.flush();
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_timestamp_comes_from_the_startup_id() {
        assert_eq!(startup_timestamp("dolphin-1234-host-_TIME98765"), Some(98765));
        assert_eq!(startup_timestamp("a_TIME12_b"), Some(12));
        assert_eq!(startup_timestamp("no-time"), None);
        assert_eq!(startup_timestamp("x_TIME0"), None);
    }
}
