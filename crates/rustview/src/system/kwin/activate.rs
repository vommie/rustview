//! Activating the main window through `KWin`: on native Wayland when no activation token came with a forwarded start (a start
//! from a terminal, a launcher without startup notification) or the token could not be handed over, and on X11 under `KWin`,
//! whose focus stealing prevention refuses `_NET_ACTIVE_WINDOW` of an `XWayland` client while a Wayland window has the focus. A
//! one-shot script (`activate.js`) is loaded, run and unloaded on a worker thread; nothing happens without `KWin`.

use super::{KWIN, SCRIPTING, TITLE};
use std::path::{Path, PathBuf};
use std::time::Duration;
use zbus::blocking::Connection;

const SCRIPT: &str = include_str!("activate.js");
const PLUGIN: &str = "rustview_activate";
/// How long the script may take to run before it is unloaded.
const RUN_TIME: Duration = Duration::from_millis(500);

fn script(pid: u32) -> String {
    SCRIPT
        .replace("%PID%", &pid.to_string())
        .replace("%TITLE%", &format!("{TITLE:?}"))
}

/// Starts the activation on a worker thread; `runtime` is the folder for the script file.
pub fn activate_main_window(runtime: PathBuf) {
    let spawned = std::thread::Builder::new()
        .name("kwin-activate".into())
        .spawn(move || match run(&runtime.join("kwin-activate.js")) {
            Ok(true) => tracing::info!("[SingleInstance: Activate] KWin brought the main window to the front"),
            Ok(false) => tracing::info!("[SingleInstance: Activate] No KWin: the window manager decides about the focus"),
            Err(e) => tracing::warn!(error = %e, "[SingleInstance: Activate] KWin could not bring the main window to the front"),
        });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "[SingleInstance: Activate] The KWin activation could not start");
    }
}

/// `Ok(false)` when `KWin` is not on the session bus.
fn run(file: &Path) -> zbus::Result<bool> {
    let fail = |e: std::io::Error| zbus::Error::Failure(e.to_string());
    let connection = Connection::session()?;
    let kwin = zbus::names::BusName::try_from(KWIN)?;
    if !zbus::blocking::fdo::DBusProxy::new(&connection)?.name_has_owner(kwin)? {
        return Ok(false);
    }
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir).map_err(fail)?;
    }
    std::fs::write(file, script(std::process::id())).map_err(fail)?;
    let unload = || {
        let _ = connection.call_method(Some(KWIN), "/Scripting", Some(SCRIPTING), "unloadScript", &(PLUGIN,));
    };
    unload();
    let loaded = connection
        .call_method(
            Some(KWIN),
            "/Scripting",
            Some(SCRIPTING),
            "loadScript",
            &(file.to_string_lossy().into_owned(), PLUGIN),
        )
        .and_then(|reply| reply.body().deserialize::<i32>());
    let result = match loaded {
        Ok(id) if id >= 0 => connection
            .call_method(Some(KWIN), "/Scripting", Some(SCRIPTING), "start", &())
            .map(drop),
        Ok(_) => Err(zbus::Error::Failure("KWin did not load the script".into())),
        Err(e) => Err(e),
    };
    std::thread::sleep(RUN_TIME);
    unload();
    let _ = std::fs::remove_file(file);
    result.map(|()| true)
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_script_names_this_process_and_the_main_window() {
        let script = super::script(42);
        assert!(script.contains("const pid = 42;"));
        assert!(script.contains("const title = \"RustView\";"));
        assert!(!script.contains('%'));
    }
}
