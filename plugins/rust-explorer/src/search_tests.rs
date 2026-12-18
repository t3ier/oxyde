#[test]
fn local_search_finds_names_below_the_folder() {
    let d = std::env::temp_dir().join(format!("rx-search-test-{}", std::process::id()));
    std::fs::create_dir_all(d.join(r"sub\deep")).unwrap();
    for f in [r"Report.txt", r"sub\notes.md", r"sub\deep\REPORT-2.pdf"] { std::fs::write(d.join(f), "x").unwrap(); }
    let (rows, cut, flipped) = super::local_search(&d, "report");
    let (wrong, _, was_flipped) = super::local_search(&d, "кузщке"); // "report" typed in the Russian layout
    let mut names: Vec<String> = rows.iter().map(|r| std::path::Path::new(&r.name).file_name().unwrap().to_string_lossy().into_owned()).collect();
    names.sort();
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(names, ["REPORT-2.pdf", "Report.txt"]); // any case, any depth, absolute paths
    assert!(!cut && !flipped);
    assert!(was_flipped && wrong.len() == 2);
}

#[test]
fn layout_flip_both_ways() {
    assert_eq!(super::flip_layout("сфкпщ"), "cargo");
    assert_eq!(super::flip_layout("ljrevtyns"), "документы");
    assert_eq!(super::flip_layout("Ыфму"), "Save");
}
