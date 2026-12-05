//! The options of the Settings window and their catalog (`rustview_core::settings::catalog`) stay in step.
//!
//! The catalog is the one list the search and the reset arrows work from; the rows of the window name their option with
//! `SettingItem { key: "..."; }` (`ui/settings_item.slint`). So every option of the catalog has exactly one row, every row
//! names an option of the catalog, and the label the search shows is the label the page shows.

use rustview_core::settings::catalog;
use std::collections::BTreeMap;
use std::fs;
use std::path::PathBuf;

/// Every `ui/settings_*.slint` file with its text.
fn settings_ui() -> Vec<(String, String)> {
    let dir = PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("ui");
    let mut files: Vec<(String, String)> = fs::read_dir(dir)
        .expect("ui folder")
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .is_some_and(|n| n.to_string_lossy().starts_with("settings_"))
                && p.extension().is_some_and(|e| e == "slint")
        })
        .map(|p| {
            let name = p
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_default();
            (name, fs::read_to_string(&p).unwrap_or_default())
        })
        .collect();
    files.sort();
    files
}

/// The keys the rows name (`key: "a.b";`), with the files they are in.
fn row_keys() -> BTreeMap<String, Vec<String>> {
    let mut keys: BTreeMap<String, Vec<String>> = BTreeMap::new();
    for (file, text) in settings_ui() {
        for line in text.lines() {
            let line = line.trim();
            let Some(rest) = line.strip_prefix("key: \"") else {
                continue;
            };
            let Some(end) = rest.find('"') else { continue };
            let key = &rest[..end];
            if !key.is_empty() {
                keys.entry(key.to_owned()).or_default().push(file.clone());
            }
        }
    }
    keys
}

#[test]
fn every_option_has_one_row_and_every_row_an_option() {
    let rows = row_keys();
    let mut problems = Vec::new();
    for spec in catalog::all() {
        match rows.get(spec.key).map(Vec::len) {
            None => problems.push(format!(
                "{}: no `SettingItem {{ key: \"{}\"; }}` in ui/settings_*.slint",
                spec.key, spec.key
            )),
            Some(1) => {}
            Some(n) => problems.push(format!("{}: {n} rows ({:?})", spec.key, rows[spec.key])),
        }
    }
    for (key, files) in &rows {
        if catalog::find(key).is_none() {
            problems.push(format!("{key}: a row in {files:?} names no option of the catalog"));
        }
    }
    assert!(problems.is_empty(), "catalog and rows differ:\n{}", problems.join("\n"));
}

#[test]
fn the_search_shows_the_labels_of_the_pages() {
    let ui: String = settings_ui().into_iter().map(|(_, text)| text).collect();
    let missing: Vec<&str> = catalog::all()
        .iter()
        .map(|spec| spec.label)
        // Slint writes a quote inside a string as \".
        .filter(|label| !ui.contains(&format!("\"{}\"", label.replace('"', "\\\""))))
        .collect();
    assert!(
        missing.is_empty(),
        "labels of the catalog that no settings page shows: {missing:?}"
    );
}
