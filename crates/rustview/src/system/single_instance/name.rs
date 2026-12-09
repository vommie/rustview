//! The bus name and object path of a `RustView` library. The user's own library (the default data folder) has the application
//! id itself, as the Desktop Entry spec wants for `org.freedesktop.Application`; another library (the test profile, any other
//! `XDG_DATA_HOME`) gets a name of its own, so its instance never takes files meant for the user's `RustView` and the other
//! way round. Two processes on one library never run at once: the library is what the name protects.

use md5::{Digest, Md5};
use rustview_core::util::app_identity::APP_ID;
use std::fmt::Write as _;
use std::os::unix::ffi::OsStrExt;
use std::path::Path;

/// The bus name for the library in `data_dir`; `default_data_dir` is where the user's own library lives.
pub fn bus_name(data_dir: &Path, default_data_dir: Option<&Path>) -> String {
    if default_data_dir.is_some_and(|default| same_folder(default, data_dir)) {
        return APP_ID.to_owned();
    }
    let digest = Md5::digest(data_dir.as_os_str().as_bytes());
    let hex = digest.iter().take(8).fold(String::new(), |mut hex, byte| {
        let _ = write!(hex, "{byte:02x}");
        hex
    });
    // A bus name element must not start with a digit.
    format!("{APP_ID}.p{hex}")
}

/// The object path of the application's interface: the bus name with `/` for `.` (`org.freedesktop.Application`).
pub fn object_path(bus_name: &str) -> String {
    format!("/{}", bus_name.replace('.', "/"))
}

/// `$HOME/.local/share/rustview`: the data folder without `XDG_DATA_HOME`.
pub fn default_data_dir() -> Option<std::path::PathBuf> {
    directories::BaseDirs::new().map(|dirs| dirs.home_dir().join(".local/share/rustview"))
}

fn same_folder(a: &Path, b: &Path) -> bool {
    let trim = |p: &Path| p.components().collect::<std::path::PathBuf>();
    trim(a) == trim(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_users_library_has_the_application_id() {
        let default = Path::new("/home/u/.local/share/rustview");
        assert_eq!(
            bus_name(Path::new("/home/u/.local/share/rustview/"), Some(default)),
            APP_ID
        );
        assert_eq!(object_path(APP_ID), "/io/github/vommie/rustview");
    }

    #[test]
    fn another_library_has_a_stable_name_of_its_own() {
        let default = Path::new("/home/u/.local/share/rustview");
        let test = bus_name(Path::new("/home/u/testenv/profile/data/rustview"), Some(default));
        assert_ne!(test, APP_ID);
        assert!(test.starts_with("io.github.vommie.rustview.p"));
        assert_eq!(test.len(), APP_ID.len() + ".p".len() + 16);
        assert_eq!(test, bus_name(Path::new("/home/u/testenv/profile/data/rustview"), None));
        assert_ne!(test, bus_name(Path::new("/home/u/other/rustview"), Some(default)));
        assert!(zbus::names::WellKnownName::try_from(test.as_str()).is_ok());
        assert!(zbus::zvariant::ObjectPath::try_from(object_path(&test)).is_ok());
    }
}
