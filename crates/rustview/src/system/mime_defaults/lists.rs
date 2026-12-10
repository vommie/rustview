//! The text of `mimeapps.list` files (freedesktop.org "Association between MIME types and applications" 1.0.1): which
//! application a list names as the default for a type, and `RustView`'s own entries added or removed. Pure: the caller reads
//! and writes the files.

use crate::system::kwin::rules::{parse, render};
use ini::Ini;
use std::io;

pub const DEFAULTS: &str = "Default Applications";
pub const ADDED: &str = "Added Associations";

/// The desktop entry ids of `key` in `section` (a `;`-separated list), in their order.
pub fn ids(conf: &Ini, section: &str, key: &str) -> Vec<String> {
    conf.section(Some(section))
        .and_then(|s| s.get(key))
        .map(|value| {
            value
                .split(';')
                .map(str::trim)
                .filter(|id| !id.is_empty())
                .map(str::to_owned)
                .collect()
        })
        .unwrap_or_default()
}

fn set_ids(conf: &mut Ini, section: &str, key: &str, ids: &[String]) {
    if ids.is_empty() {
        if let Some(s) = conf.section_mut(Some(section)) {
            s.remove(key);
        }
        return;
    }
    let value = ids.iter().fold(String::new(), |mut v, id| {
        v.push_str(id);
        v.push(';');
        v
    });
    conf.with_section(Some(section)).set(key, value);
}

/// Makes `own` the first default and the first added association of every type of `mimes` (`on`), or removes `own` from
/// both lists (`!on`); every other entry and line stays. Returns the new text and whether it differs.
pub fn edit(text: &str, own: &str, mimes: &[&str], on: bool) -> io::Result<(String, bool)> {
    let mut conf = parse(text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let mut changed = false;
    for mime in mimes {
        for section in [DEFAULTS, ADDED] {
            let before = ids(&conf, section, mime);
            let mut after: Vec<String> = before.iter().filter(|id| *id != own).cloned().collect();
            if on {
                after.insert(0, own.to_owned());
            }
            if after != before {
                set_ids(&mut conf, section, mime, &after);
                changed = true;
            }
        }
    }
    if !changed {
        return Ok((text.to_owned(), false));
    }
    if !on {
        // A section that held only RustView's entries goes with them.
        for section in [DEFAULTS, ADDED] {
            if conf.section(Some(section)).is_some_and(|s| s.iter().next().is_none()) {
                conf.delete(Some(section));
            }
        }
    }
    Ok((render(&conf)?, true))
}

/// Removes `own` from the lists of `mimes` only where the file names a default for the type (a desktop-specific list,
/// which wins over `mimeapps.list`): `on` puts it first there as well.
pub fn edit_where_listed(text: &str, own: &str, mimes: &[&str], on: bool) -> io::Result<(String, bool)> {
    let conf = parse(text).map_err(|e| io::Error::new(io::ErrorKind::InvalidData, e.to_string()))?;
    let listed: Vec<&str> = mimes
        .iter()
        .copied()
        .filter(|mime| !ids(&conf, DEFAULTS, mime).is_empty())
        .collect();
    if on {
        let (text, changed) = edit(text, own, &listed, true)?;
        return Ok((text, changed));
    }
    edit(text, own, mimes, false)
}

/// The default application of `mime` after the files of `lists` (in the spec's order): the first id of the first file's
/// `[Default Applications]` entry that `installed` accepts. `None` when no file names an installed default.
pub fn effective_default(lists: &[Ini], mime: &str, installed: &dyn Fn(&str) -> bool) -> Option<String> {
    lists
        .iter()
        .flat_map(|conf| ids(conf, DEFAULTS, mime))
        .find(|id| installed(id))
}

#[cfg(test)]
mod tests {
    use super::*;

    const OWN: &str = "io.github.vommie.rustview.desktop";

    #[test]
    fn switching_on_puts_rustview_first_and_off_gives_the_old_default_back() {
        let text = "[Default Applications]\nimage/png=org.kde.gwenview.desktop;\ntext/plain=kate.desktop;\n\n[Added Associations]\nimage/png=org.kde.gwenview.desktop;\n";
        let (on, changed) = edit(text, OWN, &["image/png", "image/jpeg"], true).expect("on");
        assert!(changed);
        let conf = parse(&on).expect("parse");
        assert_eq!(ids(&conf, DEFAULTS, "image/png"), [OWN, "org.kde.gwenview.desktop"]);
        assert_eq!(ids(&conf, DEFAULTS, "image/jpeg"), [OWN]);
        assert_eq!(ids(&conf, ADDED, "image/png"), [OWN, "org.kde.gwenview.desktop"]);
        assert_eq!(ids(&conf, DEFAULTS, "text/plain"), ["kate.desktop"]);
        assert!(
            !edit(&on, OWN, &["image/png"], true).expect("again").1,
            "nothing to do twice"
        );

        let (off, _) = edit(&on, OWN, &["image/png", "image/jpeg"], false).expect("off");
        let conf = parse(&off).expect("parse");
        assert_eq!(ids(&conf, DEFAULTS, "image/png"), ["org.kde.gwenview.desktop"]);
        assert!(
            ids(&conf, DEFAULTS, "image/jpeg").is_empty(),
            "an entry of RustView alone goes"
        );
        assert_eq!(ids(&conf, DEFAULTS, "text/plain"), ["kate.desktop"]);

        let (made, _) = edit("", OWN, &["image/png"], true).expect("on");
        let (gone, _) = edit(&made, OWN, &["image/png"], false).expect("off");
        assert_eq!(gone.trim(), "", "sections that held only RustView's entries go");
    }

    #[test]
    fn a_desktop_list_is_changed_only_where_it_names_a_default() {
        let text = "[Default Applications]\nimage/png=org.kde.gwenview.desktop;\n";
        let (on, _) = edit_where_listed(text, OWN, &["image/png", "image/gif"], true).expect("on");
        let conf = parse(&on).expect("parse");
        assert_eq!(ids(&conf, DEFAULTS, "image/png"), [OWN, "org.kde.gwenview.desktop"]);
        assert_eq!(ids(&conf, DEFAULTS, "image/gif"), Vec::<String>::new());
        let (off, _) = edit_where_listed(&on, OWN, &["image/png", "image/gif"], false).expect("off");
        assert_eq!(
            ids(&parse(&off).expect("parse"), DEFAULTS, "image/png"),
            ["org.kde.gwenview.desktop"]
        );
    }

    #[test]
    fn the_first_installed_default_of_the_first_file_wins() {
        let user = parse("[Default Applications]\nimage/png=gone.desktop;gimp.desktop;\n").expect("user");
        let system =
            parse("[Default Applications]\nimage/png=org.kde.gwenview.desktop;\nimage/gif=org.kde.gwenview.desktop;\n")
                .expect("system");
        let installed = |id: &str| id != "gone.desktop";
        let lists = [user, system];
        assert_eq!(
            effective_default(&lists, "image/png", &installed).as_deref(),
            Some("gimp.desktop")
        );
        assert_eq!(
            effective_default(&lists, "image/gif", &installed).as_deref(),
            Some("org.kde.gwenview.desktop")
        );
        assert_eq!(effective_default(&lists, "image/bmp", &installed), None);
    }
}
