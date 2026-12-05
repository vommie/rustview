use super::*;

fn finder() -> Finder {
    Finder::new(&[
        Entry {
            target: Target::Hotkey("rate_3".to_owned()),
            page: Page::Hotkeys,
            group: "Browse".to_owned(),
            label: "Rate 3 stars".to_owned(),
            help: String::new(),
            choices: Vec::new(),
            keywords: "Ctrl+3".to_owned(),
        },
        Entry {
            target: Target::Format("jpeg".to_owned()),
            page: Page::Formats,
            group: "Images".to_owned(),
            label: "JPEG".to_owned(),
            help: "Joint Photographic Experts Group".to_owned(),
            choices: Vec::new(),
            keywords: "jpg jpeg jpe".to_owned(),
        },
    ])
}

fn labels(found: &Found, finder: &Finder) -> Vec<String> {
    found
        .order
        .iter()
        .filter_map(|i| finder.entry(*i))
        .map(|e| e.label.clone())
        .collect()
}

#[test]
fn every_option_is_found_by_its_label() {
    let finder = finder();
    for spec in catalog::all() {
        let found = finder.find(spec.label);
        let first = found
            .order
            .iter()
            .filter_map(|i| finder.entry(*i))
            .position(|e| e.target == Target::Option(spec.key));
        assert!(first.is_some(), "{} is not found by its label", spec.key);
        // Typed whole, the key finds the option first.
        let by_key = finder.find(spec.key);
        assert_eq!(
            by_key
                .order
                .first()
                .and_then(|i| finder.entry(*i))
                .map(|e| e.target.clone()),
            Some(Target::Option(spec.key))
        );
    }
}

#[test]
fn every_page_is_found_by_its_title() {
    let finder = finder();
    for page in Page::ALL {
        let found = finder.find(page.title());
        assert!(
            found
                .order
                .iter()
                .filter_map(|i| finder.entry(*i))
                .any(|e| e.target == Target::Page && e.page == page),
            "{page:?}"
        );
    }
}

#[test]
fn hits_are_grouped_by_page_and_card_and_counted_per_page() {
    let finder = finder();
    let found = finder.find("tooltip");
    assert!(!found.is_empty());
    let appearance = Page::Appearance.index();
    assert!(found.per_page.get(appearance).copied().unwrap_or(0) >= 2);
    assert_eq!(found.per_page.iter().sum::<usize>(), found.total());
    let first = found.groups.first().expect("a group");
    assert_eq!(first.title, "Appearance & Grid \u{203a} Tooltips");
    assert!(
        first
            .rows
            .iter()
            .all(|r| finder.entry(r.entry).is_some_and(|e| e.group == "Tooltips"))
    );
    // Each card is listed once.
    let mut titles: Vec<&str> = found.groups.iter().map(|g| g.title.as_str()).collect();
    titles.dedup();
    assert_eq!(titles.len(), found.groups.len());
}

#[test]
fn synonyms_typos_accents_and_extra_entries_are_found() {
    let finder = finder();
    assert!(
        labels(&finder.find("shortcut"), &finder).contains(&"Hotkeys".to_owned()),
        "a synonym"
    );
    assert!(
        labels(&finder.find("tooltp delay"), &finder).contains(&"Tooltip Display Delay".to_owned()),
        "a typo"
    );
    assert!(
        labels(&finder.find("Thümbnail wídth"), &finder).contains(&"Default Thumbnail Width".to_owned()),
        "accents"
    );
    assert!(
        labels(&finder.find("jpg"), &finder).contains(&"JPEG".to_owned()),
        "a format by its extension"
    );
    assert!(
        labels(&finder.find("rate 3"), &finder).contains(&"Rate 3 stars".to_owned()),
        "a hotkey action"
    );
    assert!(
        labels(&finder.find("lanczos"), &finder)
            .iter()
            .any(|l| l == "Resampling quality"),
        "a choice"
    );
    assert!(finder.find("").is_empty());
    assert!(finder.find("zzqqxx").is_empty());
}

#[test]
fn matched_parts_of_the_label_are_marked() {
    let finder = finder();
    let found = finder.find("hover tooltips");
    let row = found.groups.first().and_then(|g| g.rows.first()).expect("a hit");
    let marked: Vec<&str> = row.label.iter().filter(|(_, m)| *m).map(|(t, _)| t.as_str()).collect();
    assert!(marked.contains(&"hover") && marked.contains(&"tooltips"), "{marked:?}");
    let whole: String = row.label.iter().map(|(t, _)| t.as_str()).collect();
    assert_eq!(Some(whole.as_str()), finder.entry(row.entry).map(|e| e.label.as_str()));
}

#[test]
fn the_arrow_keys_walk_the_hits_around() {
    let finder = finder();
    let found = finder.find("tooltip");
    let last = found.total() - 1;
    assert_eq!(found.step(None, 1), Some(0));
    assert_eq!(found.step(None, -1), Some(last));
    assert_eq!(found.step(Some(last), 1), Some(0));
    assert_eq!(found.step(Some(0), -1), Some(last));
    assert_eq!(Found::default().step(None, 1), None);
}

#[test]
fn a_keystroke_is_quick() {
    let finder = finder();
    let start = std::time::Instant::now();
    for query in ["t", "th", "thu", "thum", "thumb", "thumbn", "thumbnail w"] {
        let _ = finder.find(query);
    }
    assert!(
        start.elapsed() < std::time::Duration::from_millis(250),
        "{:?}",
        start.elapsed()
    );
}
