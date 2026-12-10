//! Whether a desktop entry can be used by the desktop at all (freedesktop.org Desktop Entry spec 1.5): a desktop hides an entry
//! whose `TryExec` names no program, that is `Hidden=true` or that is no application, and a default application in
//! `mimeapps.list` that names such an entry is skipped. `RustView` checks its own entry this way before it claims to be the
//! default of a format, so the page never shows an association the desktop ignores.

use std::path::{Path, PathBuf};

/// Why a desktop entry is not used.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum EntryProblem {
    /// No file of this id in the `applications` folders.
    Missing,
    /// The file cannot be read or parsed.
    Unreadable(String),
    /// `Hidden=true`: the entry counts as deleted.
    Hidden,
    /// `Type` is not `Application`.
    NotAnApplication,
    /// `TryExec` names no program on this system (or is a command line, not a program).
    TryExec(String),
}

impl EntryProblem {
    /// The reason for the user, about `RustView`'s own entry at `path`.
    pub fn text(&self, path: Option<&Path>) -> String {
        let at = path.map_or_else(String::new, |p| format!(" ({})", p.display()));
        match self {
            Self::Missing => {
                "RustView's desktop entry is not installed, so the desktop cannot use RustView as a default \
                application. Install the RustView package (a build started from the source folder has none)."
                    .to_owned()
            }
            Self::Unreadable(e) => format!("RustView's desktop entry{at} cannot be read: {e}"),
            Self::Hidden => format!("RustView's desktop entry{at} is marked as hidden, so the desktop ignores it."),
            Self::NotAnApplication => format!("RustView's desktop entry{at} is not an application entry."),
            Self::TryExec(value) => format!(
                "RustView's desktop entry{at} names TryExec={value}, which is no program, so the desktop hides RustView and \
                 ignores every association with it. Install RustView 0.6.36 or newer."
            ),
        }
    }
}

/// The file of desktop entry `id` that the desktop uses: the first one in the `applications` folders of `data_folders`
/// (the user's first), also under its sub-folder form (`kde-foo.desktop` = `kde/foo.desktop`).
pub fn locate(id: &str, data_folders: &[PathBuf]) -> Option<PathBuf> {
    let relative = id.replace('-', "/");
    data_folders
        .iter()
        .map(|d| d.join("applications"))
        .flat_map(|apps| [apps.join(id), apps.join(&relative)])
        .find(|path| path.is_file())
}

/// Checks the entry `text` (`program_exists` answers for `TryExec`).
pub fn check_text(text: &str, program_exists: &dyn Fn(&str) -> bool) -> Result<(), EntryProblem> {
    let conf = crate::system::kwin::rules::parse(text).map_err(|e| EntryProblem::Unreadable(e.to_string()))?;
    let section = conf
        .section(Some("Desktop Entry"))
        .ok_or_else(|| EntryProblem::Unreadable("no [Desktop Entry] group".to_owned()))?;
    if section.get("Hidden").is_some_and(|v| v.trim() == "true") {
        return Err(EntryProblem::Hidden);
    }
    if section.get("Type").is_some_and(|v| v.trim() != "Application") {
        return Err(EntryProblem::NotAnApplication);
    }
    if let Some(try_exec) = section.get("TryExec").map(str::trim).filter(|v| !v.is_empty())
        && !program_exists(try_exec)
    {
        return Err(EntryProblem::TryExec(try_exec.to_owned()));
    }
    Ok(())
}

/// Checks the entry file at `path` against the programs of this system.
pub fn check_file(path: &Path) -> Result<(), EntryProblem> {
    let text = std::fs::read_to_string(path).map_err(|e| EntryProblem::Unreadable(e.to_string()))?;
    check_text(&text, &|program| which::which(program).is_ok())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn exists(program: &str) -> bool {
        program == "rustview" || program == "/usr/bin/rustview"
    }

    #[test]
    fn a_try_exec_with_arguments_hides_the_entry() {
        let good = "[Desktop Entry]\nType=Application\nExec=rustview %F\nTryExec=rustview\n";
        assert_eq!(check_text(good, &exists), Ok(()));
        let broken = "[Desktop Entry]\nType=Application\nExec=rustview %F\nTryExec=rustview %F\n";
        assert_eq!(
            check_text(broken, &exists),
            Err(EntryProblem::TryExec("rustview %F".to_owned()))
        );
        assert!(
            EntryProblem::TryExec("rustview %F".to_owned())
                .text(None)
                .contains("TryExec=rustview %F")
        );
        assert_eq!(
            check_text("[Desktop Entry]\nType=Application\nHidden=true\n", &exists),
            Err(EntryProblem::Hidden)
        );
        assert_eq!(
            check_text("[Desktop Entry]\nType=Link\n", &exists),
            Err(EntryProblem::NotAnApplication)
        );
        assert_eq!(
            check_text("[Desktop Entry]\nType=Application\nExec=x\n", &exists),
            Ok(())
        );
        assert!(matches!(
            check_text("Exec=x\n", &exists),
            Err(EntryProblem::Unreadable(_))
        ));
    }

    #[test]
    fn the_users_entry_is_found_first() {
        let dir = tempfile::tempdir().expect("dir");
        let (user, system) = (dir.path().join("user"), dir.path().join("system"));
        for folder in [&user, &system] {
            std::fs::create_dir_all(folder.join("applications/kde")).expect("mkdir");
        }
        std::fs::write(system.join("applications/a.desktop"), "").expect("write");
        std::fs::write(system.join("applications/kde/b.desktop"), "").expect("write");
        let folders = [user.clone(), system.clone()];
        assert_eq!(
            locate("a.desktop", &folders),
            Some(system.join("applications/a.desktop"))
        );
        std::fs::write(user.join("applications/a.desktop"), "").expect("write");
        assert_eq!(locate("a.desktop", &folders), Some(user.join("applications/a.desktop")));
        assert_eq!(
            locate("kde-b.desktop", &folders),
            Some(system.join("applications/kde/b.desktop"))
        );
        assert_eq!(locate("c.desktop", &folders), None);
    }
}
