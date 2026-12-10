//! Whether `RustView` is the default application of a file format, and making it one (Settings > File Formats, column
//! "Assoc.", `docs/system_viewer.md` section 10). The files and their order follow the freedesktop.org MIME applications
//! spec: desktop-specific lists (`kde-mimeapps.list`) before `mimeapps.list`, the user's config folder before the system's,
//! then the deprecated lists in the data folders. Switching on writes `RustView` first into `[Default Applications]` and
//! `[Added Associations]` of `$XDG_CONFIG_HOME/mimeapps.list` (and of a desktop-specific list of that folder that names a
//! default for the type, since it wins); switching off removes only `RustView`'s own entries, so the earlier default
//! comes back and otherwise the desktop decides. Read when the page is shown, written only on Save. No crate covers this:
//! `xdg-utils` reads only and is GPL-3.0-or-later, `handlr` is a program.

pub mod entry;
mod lists;

use entry::EntryProblem;
use ini::Ini;
use rustview_core::media::MediaFormat;
use rustview_core::media::desktop_mime::format_mime_types;
use rustview_core::util::app_identity::APP_ID;
use std::cell::RefCell;
use std::collections::{HashMap, HashSet};
use std::io;
use std::path::{Path, PathBuf};

/// `RustView`'s desktop entry id.
pub fn desktop_id() -> String {
    format!("{APP_ID}.desktop")
}

/// The folders of the spec, read from the environment with its fallbacks.
#[derive(Debug, Clone)]
pub struct Env {
    pub config_home: PathBuf,
    pub config_dirs: Vec<PathBuf>,
    pub data_home: PathBuf,
    pub data_dirs: Vec<PathBuf>,
    /// `XDG_CURRENT_DESKTOP`, lower case ("kde").
    pub desktops: Vec<String>,
}

impl Env {
    pub fn from_process() -> Option<Self> {
        let home = std::env::var_os("HOME").map(PathBuf::from)?;
        let var = |name: &str| std::env::var_os(name).filter(|v| !v.is_empty()).map(PathBuf::from);
        let dirs = |name: &str, fallback: &str| {
            std::env::var(name)
                .ok()
                .filter(|v| !v.is_empty())
                .unwrap_or_else(|| fallback.to_owned())
                .split(':')
                .filter(|d| !d.is_empty())
                .map(PathBuf::from)
                .collect()
        };
        Some(Self {
            config_home: var("XDG_CONFIG_HOME").unwrap_or_else(|| home.join(".config")),
            config_dirs: dirs("XDG_CONFIG_DIRS", "/etc/xdg"),
            data_home: var("XDG_DATA_HOME").unwrap_or_else(|| home.join(".local/share")),
            data_dirs: dirs("XDG_DATA_DIRS", "/usr/local/share:/usr/share"),
            desktops: std::env::var("XDG_CURRENT_DESKTOP")
                .unwrap_or_default()
                .split(':')
                .filter(|d| !d.is_empty())
                .map(str::to_lowercase)
                .collect(),
        })
    }

    /// The lists in the spec's order of precedence.
    pub fn list_files(&self) -> Vec<PathBuf> {
        let mut folders = vec![self.config_home.clone()];
        folders.extend(self.config_dirs.iter().cloned());
        folders.push(self.data_home.join("applications"));
        folders.extend(self.data_dirs.iter().map(|d| d.join("applications")));
        let mut files = Vec::new();
        for folder in folders {
            for desktop in &self.desktops {
                files.push(folder.join(format!("{desktop}-mimeapps.list")));
            }
            files.push(folder.join("mimeapps.list"));
        }
        files
    }

    fn data_folders(&self) -> Vec<PathBuf> {
        std::iter::once(&self.data_home)
            .chain(&self.data_dirs)
            .cloned()
            .collect()
    }

    /// The file of `RustView`'s own desktop entry, or why the desktop cannot use it (with the file when there is one).
    pub fn own_entry(&self) -> Result<PathBuf, (Option<PathBuf>, EntryProblem)> {
        let path = entry::locate(&desktop_id(), &self.data_folders()).ok_or((None, EntryProblem::Missing))?;
        entry::check_file(&path).map_err(|problem| (Some(path.clone()), problem))?;
        Ok(path)
    }
}

/// Answers "is desktop entry `id` installed and usable" once per id (a read asks for the same few ids many times).
struct Installed<'a> {
    env: &'a Env,
    known: RefCell<HashMap<String, bool>>,
}

impl Installed<'_> {
    fn ask(&self, id: &str) -> bool {
        if let Some(&known) = self.known.borrow().get(id) {
            return known;
        }
        let usable = entry::locate(id, &self.env.data_folders()).is_some_and(|path| entry::check_file(&path).is_ok());
        self.known.borrow_mut().insert(id.to_owned(), usable);
        usable
    }
}

fn read_lists(env: &Env) -> Vec<Ini> {
    env.list_files()
        .iter()
        .filter_map(|path| std::fs::read_to_string(path).ok())
        .filter_map(|text| crate::system::kwin::rules::parse(&text).ok())
        .collect()
}

/// The formats of `formats` whose every MIME type has `RustView` as its effective default (none while `RustView`'s own entry
/// cannot be used: the desktop then skips it, whatever the lists say).
pub fn defaults_among(env: &Env, formats: &[MediaFormat]) -> HashSet<MediaFormat> {
    let lists = read_lists(env);
    let own = desktop_id();
    let cache = Installed {
        env,
        known: RefCell::new(HashMap::new()),
    };
    let installed = |id: &str| cache.ask(id);
    formats
        .iter()
        .copied()
        .filter(|&format| {
            let mimes = format_mime_types(format);
            !mimes.is_empty()
                && mimes
                    .iter()
                    .all(|mime| lists::effective_default(&lists, mime, &installed).as_deref() == Some(own.as_str()))
        })
        .collect()
}

/// Makes `RustView` the default of the types of `on` and removes it from those of `off`. Returns the files written.
pub fn write(env: &Env, on: &[MediaFormat], off: &[MediaFormat]) -> io::Result<Vec<PathBuf>> {
    let types =
        |formats: &[MediaFormat]| -> Vec<&'static str> { formats.iter().flat_map(|&f| format_mime_types(f)).collect() };
    let (on, off) = (types(on), types(off));
    let own = desktop_id();
    let mut written = Vec::new();
    let main = env.config_home.join("mimeapps.list");
    let desktop_lists = env
        .desktops
        .iter()
        .map(|d| env.config_home.join(format!("{d}-mimeapps.list")));
    for path in std::iter::once(main.clone()).chain(desktop_lists) {
        let exists = path.is_file();
        if !exists && path != main {
            continue;
        }
        let text = if exists {
            std::fs::read_to_string(&path)?
        } else {
            String::new()
        };
        let edit = |text: &str, mimes: &[&str], on: bool| {
            if path == main {
                lists::edit(text, &own, mimes, on)
            } else {
                lists::edit_where_listed(text, &own, mimes, on)
            }
        };
        let (text_on, changed_on) = edit(&text, &on, true)?;
        let (new_text, changed_off) = edit(&text_on, &off, false)?;
        if changed_on || changed_off {
            save(&path, &text, &new_text, exists)?;
            written.push(path);
        }
    }
    Ok(written)
}

/// Writes `new_text` atomically; the file as it was before `RustView` changed it the first time is kept next to it (a file
/// that already names `RustView` was changed by it or for it before: no backup of that one).
fn save(path: &Path, old_text: &str, new_text: &str, existed: bool) -> io::Result<()> {
    if let Some(parent) = path.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let backup = path.with_extension("list.rustview-backup");
    if existed && !old_text.contains(&desktop_id()) && !backup.exists() {
        std::fs::write(&backup, old_text)?;
    }
    let mut file = atomic_write_file::AtomicWriteFile::open(path)?;
    io::Write::write_all(&mut file, new_text.as_bytes())?;
    file.commit()
}

/// KDE caches the associations: its cache is rebuilt in the background when `kbuildsycoca6` exists (from `kservice`).
pub fn refresh_desktop_cache() {
    let spawned = std::thread::Builder::new().name("kbuildsycoca".into()).spawn(|| {
        match std::process::Command::new("kbuildsycoca6")
            .stdout(std::process::Stdio::null())
            .stderr(std::process::Stdio::null())
            .status()
        {
            Ok(status) => tracing::info!(?status, "[MimeDefaults] KDE's application cache was rebuilt"),
            Err(e) => {
                tracing::info!(error = %e, "[MimeDefaults] kbuildsycoca6 is not there; KDE reads the change later");
            }
        }
    });
    if let Err(e) = spawned {
        tracing::warn!(error = %e, "[MimeDefaults] The cache rebuild could not start");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ENTRY: &str = "[Desktop Entry]\nType=Application\nExec=app %F\n";

    fn env(root: &Path) -> Env {
        std::fs::create_dir_all(root.join("usr/applications")).expect("mkdir");
        std::fs::write(
            root.join("usr/applications").join(desktop_id()),
            "[Desktop Entry]\nType=Application\nExec=rustview %F\n",
        )
        .expect("own entry");
        Env {
            config_home: root.join("config"),
            config_dirs: vec![root.join("etc")],
            data_home: root.join("data"),
            data_dirs: vec![root.join("usr")],
            desktops: vec!["kde".to_owned()],
        }
    }

    #[test]
    fn writing_makes_rustview_the_default_and_off_gives_it_back() {
        let dir = tempfile::tempdir().expect("dir");
        let env = env(dir.path());
        std::fs::create_dir_all(dir.path().join("usr/applications")).expect("mkdir");
        std::fs::write(dir.path().join("usr/applications/org.kde.gwenview.desktop"), ENTRY).expect("entry");
        std::fs::write(
            dir.path().join("usr/applications/kde-mimeapps.list"),
            "[Default Applications]\nimage/png=org.kde.gwenview.desktop;\nimage/jpeg=org.kde.gwenview.desktop;\n",
        )
        .expect("system list");
        let png = MediaFormat::from_path(Path::new("a.png"));
        let jpeg = MediaFormat::from_path(Path::new("a.jpg"));
        assert!(defaults_among(&env, &[png, jpeg]).is_empty());

        let written = write(&env, &[png], &[]).expect("on");
        assert_eq!(written, [dir.path().join("config/mimeapps.list")]);
        assert_eq!(defaults_among(&env, &[png, jpeg]), HashSet::from([png]));

        write(&env, &[], &[png]).expect("off");
        assert!(defaults_among(&env, &[png, jpeg]).is_empty());
        assert!(
            !dir.path().join("config/mimeapps.list.rustview-backup").exists(),
            "a file RustView made itself needs no backup"
        );
    }

    #[test]
    fn a_desktop_list_of_the_user_that_wins_is_changed_too() {
        let dir = tempfile::tempdir().expect("dir");
        let env = env(dir.path());
        std::fs::create_dir_all(dir.path().join("config")).expect("mkdir");
        let kde = dir.path().join("config/kde-mimeapps.list");
        std::fs::write(&kde, "[Default Applications]\nimage/png=gimp.desktop;\n").expect("kde list");
        std::fs::create_dir_all(dir.path().join("data/applications")).expect("mkdir");
        std::fs::write(dir.path().join("data/applications/gimp.desktop"), ENTRY).expect("entry");
        let png = MediaFormat::from_path(Path::new("a.png"));

        write(&env, &[png], &[]).expect("on");
        assert_eq!(defaults_among(&env, &[png]), HashSet::from([png]));
        assert!(
            kde.with_extension("list.rustview-backup").exists(),
            "the user's file is kept once"
        );
        write(&env, &[], &[png]).expect("off");
        assert!(defaults_among(&env, &[png]).is_empty());
        assert!(
            std::fs::read_to_string(&kde)
                .expect("read")
                .contains("image/png=gimp.desktop;")
        );
    }

    #[test]
    fn nothing_is_associated_while_the_own_entry_is_hidden() {
        let dir = tempfile::tempdir().expect("dir");
        let env = env(dir.path());
        let png = MediaFormat::from_path(Path::new("a.png"));
        write(&env, &[png], &[]).expect("on");
        assert_eq!(defaults_among(&env, &[png]), HashSet::from([png]));
        assert!(env.own_entry().is_ok());

        let own = dir.path().join("usr/applications").join(desktop_id());
        std::fs::write(
            &own,
            "[Desktop Entry]\nType=Application\nExec=rustview %F\nTryExec=rustview %F\n",
        )
        .expect("broken");
        assert!(
            defaults_among(&env, &[png]).is_empty(),
            "the desktop skips a hidden entry"
        );
        assert!(matches!(env.own_entry(), Err((Some(_), EntryProblem::TryExec(_)))));

        std::fs::remove_file(&own).expect("remove");
        assert!(matches!(env.own_entry(), Err((None, EntryProblem::Missing))));
    }
}
