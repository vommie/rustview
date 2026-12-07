//! "A media record was changed by another process": a D-Bus signal on the session bus that a `rustview api` call sends after
//! it rewrote a record and its thumbnail (`regenerate-thumbnail`), so a running `RustView` shows the new thumbnail and facts
//! at once instead of after its next folder load. A signal, not a method: it needs no owner on the bus (`RustView` may be
//! closed, or several instances may run), and every instance that listens checks whether it is about its own library
//! (test profiles run next to the real one). Best effort: without a session bus nothing is sent and nothing fails.

use super::models::MediaId;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::Duration;

/// The object path the signal is sent from.
pub const PATH: &str = "/io/github/vommie/rustview/Library";
/// The signal's interface.
pub const INTERFACE: &str = "io.github.vommie.rustview.Library";
/// The signal: `MediaChanged(library: s, media_id: t)`.
pub const MEMBER: &str = "MediaChanged";

/// The longest a sender waits for the bus; the API call must never hang on it.
const SEND_TIMEOUT: Duration = Duration::from_secs(2);

/// The name of a library in the signal: the absolute path of its LMDB folder (canonical where it exists), so the app and
/// the API compute the same string for the same data folder.
pub fn library_key(data_dir: &Path) -> String {
    let db = data_dir.join("library.lmdb");
    let resolved: PathBuf = db.canonicalize().unwrap_or(db);
    resolved.to_string_lossy().into_owned()
}

/// Sends `MediaChanged(library, media_id)` on the session bus; `true` when it was sent. Waits at most [`SEND_TIMEOUT`].
pub fn emit(library: &str, media_id: MediaId) -> bool {
    let (tx, rx) = mpsc::channel();
    let library = library.to_owned();
    let spawned = std::thread::Builder::new()
        .name("library-signal".into())
        .spawn(move || {
            let sent = zbus::blocking::Connection::session().and_then(|connection| {
                connection.emit_signal(None::<&str>, PATH, INTERFACE, MEMBER, &(library.as_str(), media_id))
            });
            let _ = tx.send(sent);
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "[LibrarySignal] No thread for the change signal");
        return false;
    }
    match rx.recv_timeout(SEND_TIMEOUT) {
        Ok(Ok(())) => {
            tracing::debug!(media_id, "[LibrarySignal] Change signal sent");
            true
        }
        Ok(Err(e)) => {
            tracing::debug!(error = %e, "[LibrarySignal] No session bus; the change signal was not sent");
            false
        }
        Err(_) => {
            tracing::warn!("[LibrarySignal] The session bus did not answer in time; the change signal was not sent");
            false
        }
    }
}

/// The match rule a listener subscribes with.
pub fn match_rule() -> zbus::Result<zbus::MatchRule<'static>> {
    Ok(zbus::MatchRule::builder()
        .msg_type(zbus::message::Type::Signal)
        .interface(INTERFACE)?
        .member(MEMBER)?
        .path(PATH)?
        .build())
}

/// The media id of a received signal when it is about `library`; `None` for another library or a malformed body.
pub fn media_id_for(message: &zbus::Message, library: &str) -> Option<MediaId> {
    let (from, media_id): (String, MediaId) = message.body().deserialize().ok()?;
    (from == library).then_some(media_id)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_library_key_is_the_lmdb_folder() {
        let dir = tempfile::tempdir().expect("temp dir");
        std::fs::create_dir_all(dir.path().join("library.lmdb")).expect("create the library folder");
        let key = library_key(dir.path());
        assert!(key.ends_with("library.lmdb"), "{key}");
        assert!(Path::new(&key).is_absolute());
        // A folder that does not exist (yet) still has a stable name.
        let missing = library_key(Path::new("/nonexistent/rustview"));
        assert_eq!(missing, "/nonexistent/rustview/library.lmdb");
    }

    #[test]
    fn the_match_rule_names_the_signal() {
        let rule = match_rule().expect("rule").to_string();
        assert!(
            rule.contains(INTERFACE) && rule.contains(MEMBER) && rule.contains(PATH),
            "{rule}"
        );
    }
}
