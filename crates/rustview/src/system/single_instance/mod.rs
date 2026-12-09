//! One `RustView` per library (`docs/system_viewer.md`, "Single instance and hand-over"). Right after the command line is read,
//! before logging, Slint or LMDB, the process asks the session bus for the library's well-known name (`name.rs`) with
//! `DO_NOT_QUEUE`. The bus grants a name to exactly one connection and takes it back when that process ends (also after a
//! crash or `SIGKILL`), so there is no lock file to go stale and two quick starts cannot both win:
//!
//! - **granted**: this is the primary instance; it serves `org.freedesktop.Application` (`service.rs`) and starts as before. Its
//!   own command-line files and every forwarded request are handled on the UI thread (`inbox.rs`) once the window is ready.
//! - **taken**: the files (or only "come to the front") are handed to the owner (`forward.rs`) and the process ends without a
//!   window.
//! - **no session bus**: `RustView` starts as before, without the guarantee (logged).
//!
//! The name goes first thing at shutdown ([`release`]), so a start that comes then finds no owner and starts anew.

mod forward;
pub mod inbox;
pub mod name;
mod service;
pub mod uris;

use crate::system::activation::StartupTokens;
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::time::Instant;

/// How the start went.
#[derive(Debug)]
pub enum Claim {
    /// This process owns the name and runs the application.
    Primary,
    /// The running instance took the request (`Ok`) or did not answer (`Err` with the reason); the process ends either way.
    Forwarded(Result<(), String>),
    /// No session bus or no name: the application starts without the guarantee (the reason is logged).
    Unguarded(String),
}

/// The connection that owns the name (the primary instance only), and the name.
static OWNER: Mutex<Option<(zbus::blocking::Connection, String)>> = Mutex::new(None);
/// The result of [`claim`] with its time, logged once logging runs ([`log_claim`]).
static CLAIMED: Mutex<Option<(String, u128)>> = Mutex::new(None);

/// Asks the session bus for the name of the library in `data_dir`; `paths` are this start's files (absolute), `tokens` the
/// launcher's (forwarded to a running instance).
pub fn claim(data_dir: &Path, paths: Vec<PathBuf>, tokens: &StartupTokens) -> Claim {
    let started = Instant::now();
    let bus_name = name::bus_name(data_dir, name::default_data_dir().as_deref());
    let object_path = name::object_path(&bus_name);
    let owned = zbus::blocking::connection::Builder::session()
        .and_then(|b| b.name(bus_name.as_str()))
        // zbus asks with `AllowReplacement | ReplaceExisting` unless told otherwise: a second start would take the name over.
        .map(|b| b.allow_name_replacements(false).replace_existing_names(false))
        .and_then(|b| b.serve_at(object_path.as_str(), service::Service))
        .and_then(zbus::blocking::connection::Builder::build);
    let claim = match owned {
        Ok(connection) => {
            if let Ok(mut owner) = OWNER.lock() {
                *owner = Some((connection, bus_name.clone()));
            }
            if !paths.is_empty() {
                inbox::submit(inbox::Request {
                    paths,
                    ..inbox::Request::default()
                });
            }
            Claim::Primary
        }
        Err(zbus::Error::NameTaken) => Claim::Forwarded(forward::forward(&bus_name, &object_path, &paths, tokens)),
        Err(e) => Claim::Unguarded(e.to_string()),
    };
    if let Ok(mut claimed) = CLAIMED.lock() {
        *claimed = Some((bus_name, started.elapsed().as_micros()));
    }
    claim
}

/// Logs how [`claim`] went (after logging was set up).
pub fn log_claim(claim: &Claim) {
    let (bus_name, elapsed_us) = CLAIMED.lock().ok().and_then(|c| c.clone()).unwrap_or_default();
    match claim {
        Claim::Primary => {
            tracing::info!(%bus_name, elapsed_us, "[SingleInstance] This start owns the library's bus name");
        }
        Claim::Forwarded(_) => {}
        Claim::Unguarded(reason) => tracing::warn!(
            %bus_name,
            %reason,
            "[SingleInstance] No bus name: another start could open the same library"
        ),
    }
}

/// Gives the bus name back (first thing at shutdown); later calls do nothing.
pub fn release() {
    let owner = OWNER.lock().ok().and_then(|mut o| o.take());
    if let Some((connection, bus_name)) = owner {
        match connection.release_name(bus_name.as_str()) {
            Ok(_) => tracing::info!(%bus_name, "[SingleInstance] Bus name released"),
            Err(e) => tracing::warn!(%bus_name, error = %e, "[SingleInstance] The bus name could not be released"),
        }
    }
}
