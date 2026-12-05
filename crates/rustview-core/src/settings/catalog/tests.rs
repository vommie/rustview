use std::collections::HashSet;

use super::*;

#[test]
fn keys_are_unique_and_every_option_is_unchanged_at_first() {
    let defaults = AppSettings::default();
    let mut seen = HashSet::new();
    for spec in all() {
        assert!(seen.insert(spec.key), "duplicate key {}", spec.key);
        assert!(!spec.label.is_empty(), "{} has no label", spec.key);
        assert!(!spec.group.is_empty(), "{} has no card", spec.key);
        assert!(!spec.changed(&defaults, &defaults), "{} differs from itself", spec.key);
    }
    assert_eq!(changed_keys(&defaults, &defaults), Vec::<&str>::new());
    assert!(all().len() > 100, "the catalog lists every option");
}

#[test]
fn every_default_names_its_choice() {
    let defaults = AppSettings::default();
    for spec in all() {
        let values = spec.show.choice_values();
        if values.is_empty() {
            continue;
        }
        let stored = (spec.value)(&defaults);
        let stored = stored.as_str().unwrap_or_default();
        assert!(
            values.iter().any(|v| v.eq_ignore_ascii_case(stored)),
            "{}: default {stored:?} is none of {values:?}",
            spec.key
        );
        assert!(
            spec.choices().contains(&spec.default_text(&defaults).as_str()),
            "{}",
            spec.key
        );
    }
}

#[test]
fn defaults_read_in_words() {
    let d = AppSettings::default();
    let text = |key: &str| find(key).map(|s| s.default_text(&d)).unwrap_or_default();
    assert_eq!(text("appearance.show_filenames"), "On");
    assert_eq!(text("folders.show_hidden_folders"), "Off");
    assert_eq!(
        text("appearance.default_thumbnail_size"),
        format!("{} px", d.appearance.default_thumbnail_size)
    );
    assert_eq!(text("appearance.theme"), "System");
    assert_eq!(text("performance.memory_budget_mb"), "Automatic");
    assert_eq!(text("fullscreen.primary_bar.idle_cursor_ms"), "3 s");
    assert_eq!(text("fullscreen.specific_monitor"), "None chosen");
    assert!(find("general.root_folder").is_some_and(|s| !s.resettable));
}

/// Changes every field an option covers to something else (a flipped switch, another number, another text).
fn change(value: &serde_json::Value) -> serde_json::Value {
    use serde_json::Value;
    match value {
        Value::Bool(b) => Value::Bool(!b),
        Value::Number(n) => serde_json::json!(n.as_u64().map_or(1, |n| if n == 7 { 8 } else { 7 })),
        Value::String(s) => Value::String(format!("{s}x")),
        Value::Array(_) => serde_json::json!(["1:1"]),
        other => other.clone(),
    }
}

#[test]
fn a_changed_option_shows_as_changed_until_it_is_reset() {
    let defaults = AppSettings::default();
    for spec in all().iter().filter(|s| s.resettable) {
        // Change the option's field through its JSON path, the same path as its key.
        let mut json = serde_json::to_value(&defaults).unwrap_or_default();
        let path = format!("/{}", spec.key.replace('.', "/"));
        let Some(field) = json.pointer_mut(&path) else {
            panic!("{}: key is no settings.json path", spec.key);
        };
        *field = change(field);
        let mut current: AppSettings = serde_json::from_value(json).unwrap_or_default();
        assert!(
            spec.changed(&current, &defaults),
            "{} does not see its change",
            spec.key
        );
        assert_eq!(changed_keys(&current, &defaults), vec![spec.key], "{} only", spec.key);
        assert!(spec.reset(&mut current, &defaults), "{}", spec.key);
        assert!(
            !spec.changed(&current, &defaults),
            "{} still differs after the reset",
            spec.key
        );
        assert_eq!(current, defaults, "{}: the reset touched nothing else", spec.key);
        assert!(
            !spec.reset(&mut current, &defaults),
            "{}: a second reset does nothing",
            spec.key
        );
    }
}

#[test]
fn a_composite_option_covers_all_its_fields() {
    let defaults = AppSettings::default();
    let spec = find("viewer.videos.ab_repeat.menu").expect("menu of saved repeats");
    let mut current = defaults.clone();
    current.viewer.videos.ab_repeat.page_size += 5;
    assert!(spec.changed(&current, &defaults));
    spec.reset(&mut current, &defaults);
    assert_eq!(current, defaults);
}

#[test]
fn pages_go_round_their_indexes() {
    for (i, page) in Page::ALL.iter().enumerate() {
        assert_eq!(page.index(), i);
        assert_eq!(Page::from_index(i), Some(*page));
        assert_eq!(Page::from_id(page.id()), *page);
    }
    assert_eq!(Page::from_id("no such page"), Page::General);
    assert_eq!(Page::from_index(Page::ALL.len()), None);
    assert!(
        all().iter().all(|s| s.page != Page::Hotkeys),
        "the Hotkeys page has its own resets"
    );
}
