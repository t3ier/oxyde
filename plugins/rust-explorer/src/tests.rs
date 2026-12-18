#[test]
fn a_tab_request_names_the_folder_and_the_file() {
    assert_eq!(super::parse_tab("C:\\a\0b.txt"), Some(("C:\\a".into(), Some("b.txt".into()))));
    assert_eq!(super::parse_tab("C:\\a\0"), Some(("C:\\a".into(), None)));
    assert_eq!(super::parse_tab("\0b"), None);
    assert_eq!(super::parse_tab("junk"), None);
}

#[test]
fn typing_a_name_finds_the_row_not_the_first_one() {
    let rows = [None, Some("Apps"), Some("Documentos"), Some("docs.txt"), None, Some("Música"), Some("zip")];
    let at = |i: usize| rows[i].map(str::to_string);
    let find = |start, typed| super::find_row(rows.len(), start, typed, at);
    assert_eq!(find(0, "z"), Some(6)); // used to land on row 0
    assert_eq!(find(0, "DOC"), Some(2)); // case is ignored
    assert_eq!(find(3, "doc"), Some(3)); // the search starts at the given row ...
    assert_eq!(find(4, "doc"), Some(2)); // ... and wraps round to the top
    assert_eq!(find(0, "mú"), Some(5)); // accents are plain characters
    assert_eq!(find(0, "x"), None); // no match: the selection stays
    assert_eq!(find(0, ""), None);
    assert_eq!(find(99, "a"), Some(1)); // a stale start row is clamped
    assert_eq!(super::find_row(0, 0, "a", |_| None), None);
}

#[test]
fn the_keyboard_never_stops_on_a_date_heading() {
    let hdr = [true, false, false, true, true, false];
    let to = |i, down| super::listing::past_heading(hdr.len(), i, down, |k| hdr[k]);
    assert_eq!(to(1, true), None); // a file row: nothing to do
    assert_eq!(to(3, true), Some(5)); // two headings in a row are both skipped
    assert_eq!(to(4, false), Some(2));
    assert_eq!(to(0, false), Some(1)); // the heading at the top: back down to the first file
    assert_eq!(to(9, true), None);
    assert_eq!(super::listing::past_heading(1, 0, true, |_| true), None);
}

#[test]
fn the_quick_look_never_downloads_a_cloud_file() {
    assert!(super::quicklook::online_only(0x20 | 0x0040_0000)); // FILE_ATTRIBUTE_RECALL_ON_DATA_ACCESS: a placeholder
    assert!(super::quicklook::online_only(0x1000)); // FILE_ATTRIBUTE_OFFLINE
    assert!(!super::quicklook::online_only(0x20)); // a plain file
    assert!(!super::quicklook::online_only(0x20 | 0x0008_0000)); // pinned: kept on this PC
}

#[test]
fn window_place_parses_and_rejects_junk() {
    let (max, r) = super::parse_place("max 10 20 1010 680").unwrap();
    assert!(max);
    assert_eq!((r.left, r.top, r.right, r.bottom), (10, 20, 1010, 680));
    assert!(!super::parse_place("normal -1900 5 -900 700").unwrap().0); // a monitor left of the primary
    assert!(super::parse_place("max 0 0 50 50").is_none()); // collapsed
    assert!(super::parse_place("max 0 0 800").is_none());
    assert!(super::parse_place("big 0 0 800 600").is_none());
    assert!(super::parse_place("").is_none());
    assert_eq!(super::parse_sort("1 0\n"), Some((1, false)));
    assert_eq!(super::parse_sort("3 1"), Some((3, true)));
    assert!(super::parse_sort("9 1").is_none() && super::parse_sort("").is_none());
}

/// By hand (needs the real shell): `cargo test -p rust-explorer system_zip -- --ignored --nocapture`.
#[test]
#[ignore]
fn system_zip_is_not_in_the_menu() {
    sh::init();
    let f = std::env::temp_dir().join("rx-menu-dump.txt");
    std::fs::write(&f, "x").unwrap();
    let menu = sh::menu_dump(std::slice::from_ref(&f));
    let _ = std::fs::remove_file(f);
    println!("{}", menu.join("
"));
    assert!(menu.iter().any(|l| l.contains("Se&nd to") || l.contains("Send to") || l.contains("&Delete") || l.contains("Delete")), "the menu is there");
    if let Some(n) = sh::system_zip_name() { assert!(!menu.iter().any(|l| l.trim().starts_with(&n)), "{n} should be gone"); }
}

/// By hand: lists the shell's own entries for a file, a folder and a drive, to sort out the useless ones.
/// `cargo test -p rust-explorer menu_lists -- --ignored --nocapture`
#[test]
#[ignore]
fn menu_lists() {
    sh::init();
    let d = std::env::temp_dir().join("rx-menu-list");
    let _ = std::fs::create_dir_all(&d);
    let f = d.join("a.txt");
    std::fs::write(&f, "x").unwrap();
    for (nom, p) in [("FICHIER", f), ("DOSSIER", d.clone()), ("LECTEUR", PathBuf::from(r"C:\"))] {
        println!("=== {nom}\n{}", sh::menu_dump(&[p]).join("\n"));
    }
    let _ = std::fs::remove_dir_all(d);
}

use super::*;

fn r(name: &str, dir: bool, size: u64, time: u64) -> Row { Row { name: name.into(), dir, size, time, icon: -1, thumb: -2 , hdr: false, attr: 0 } }
fn names(v: &[Row]) -> Vec<&str> { v.iter().map(|r| r.name.as_str()).collect() }

/// A folder name full of what cmd and PowerShell treat as code: both consoles must land in it and run nothing else.
#[test]
fn admin_consoles_take_any_folder_name_literally() {
    use std::os::windows::process::CommandExt;
    assert_eq!(ps_cd("a’b'c"), "Set-Location -LiteralPath 'a’’b''c'"); // the console output below is ASCII only
    // the long form: CI's temp folder is a short name (RUNNER~1), which PowerShell prints expanded
    let tmp = fs::canonicalize(env::temp_dir()).unwrap().to_string_lossy().trim_start_matches(r"\\?\").to_string();
    let d = PathBuf::from(tmp).join(format!("rx {} a&b'c;d%PATH%e (f)^g!h$i`j", std::process::id()));
    fs::create_dir_all(&d).unwrap();
    let sys = PathBuf::from(env::var_os("SystemRoot").unwrap()).join("System32");
    let ds = d.to_string_lossy().into_owned();
    let out = std::process::Command::new(sys.join("cmd.exe")).raw_arg(format!("{} && cd", cmd_args(&ds))).stdin(std::process::Stdio::null()).output().unwrap();
    assert_eq!(String::from_utf8_lossy(&out.stdout).lines().find(|l| !l.trim().is_empty()).map(str::trim), Some(ds.as_str()));
    let out = std::process::Command::new(sys.join(r"WindowsPowerShell\v1.0\powershell.exe"))
        .raw_arg(format!("-NoProfile -Command \"{}; (Get-Location).Path\"", ps_cd(&ds)))
        .stdin(std::process::Stdio::null()).output().unwrap();
    let _ = fs::remove_dir(&d);
    assert_eq!(String::from_utf8_lossy(&out.stdout).trim(), ds);
    assert!(!console_dir(Path::new(r"Portable devices\Phone")) && !console_dir(&d.join(super::BIN)));
}

#[test]
fn favourite_rows_show_file_names_without_shortcut_extensions() {
    assert_eq!(shown_name(r"C:\Users\Public\Desktop\Steam.lnk", true), "Steam");
    assert_eq!(shown_name("Notes.txt", true), "Notes.txt");
    assert_eq!(shown_name(r"C:\x\Game.URL", true), "Game");
    assert_eq!(shown_name(r"C:\x\Steam.lnk", false), r"C:\x\Steam.lnk");
}

#[test]
fn folders_first_then_by_the_chosen_column() {
    let mut v = vec![r("b.txt", false, 5, 1), r("A", true, 0, 2), r("a.txt", false, 9, 3)];
    sort_rows(&mut v, 0, true);
    assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
    sort_rows(&mut v, 3, false); // biggest first, the folder still on top
    assert_eq!(names(&v), ["A", "a.txt", "b.txt"]);
    sort_rows(&mut v, 1, true); // oldest first: by date the folders are not kept on top
    assert_eq!(names(&v), ["b.txt", "A", "a.txt"]);
}

#[test]
fn search_hit_paths_sort_by_file_name() {
    let mut v = vec![r("C:\\z\\b.txt", false, 1, 1), r("D:\\a\\a.txt", false, 1, 1)];
    sort_rows(&mut v, 0, true);
    assert_eq!(names(&v), ["D:\\a\\a.txt", "C:\\z\\b.txt"]);
}

#[test]
fn history_goes_back_and_forward_and_a_new_visit_drops_the_forward_trail() {
    let mut h = Hist::default();
    for p in ["a", "b", "c"] { h.visit(p.into()); }
    assert_eq!(h.back(), Some("b".into()));
    assert_eq!(h.back(), Some("a".into()));
    assert_eq!(h.back(), None);
    assert_eq!(h.forward(), Some("b".into()));
    h.visit("x".into()); // from b: c is no longer ahead
    assert_eq!(h.forward(), None);
    assert_eq!(h.back(), Some("b".into()));
    h.visit("x".into()); h.visit("x".into()); // same folder twice is one step
    assert_eq!(h.v.len(), 3);
}

#[test]
fn type_and_size_read_like_explorers() {
    // the type column reads like Explorer's own, in French
    assert_eq!(type_text("x", true), "Dossier de fichiers");
    assert!(!type_text("a.txt", false).is_empty()); // the name Windows gives .txt on this PC
    assert_eq!(type_text("C:\\d\\b.tar.gz", false), type_text("z.gz", false)); // only the last extension counts
    assert_eq!(type_text("a.zzqq1", false), type_text("b.ZZQQ1", false)); // case does not matter
    assert_eq!(type_text(".gitignore", false), "Fichier"); // a dot file has no extension
    assert_eq!(type_text("Makefile", false), "Fichier");
    assert_eq!(size_text(0), "0 o");
    assert_eq!(size_text(1), "1 Ko");
    assert_eq!(size_text(2048), "2 Ko");
    assert_eq!(size_text(5 << 20), "5,0 Mo");
    assert_eq!(size_text(3 << 30), "3,0 Go");
    assert_eq!(size_text(5 << 39), "2,5 To");
}

#[test]
fn dates_are_formatted_and_zero_is_blank() {
    assert_eq!(date_text(0), "");
    let t = date_text(132_000_000_000_000_000); // some day in 2019, local time zone
    assert!(t.len() == 16 && t.starts_with("20"), "{t}");
}

/// A file that grows past this is split before it becomes the next 2 000-line main.rs (the module list in main.rs says where things live).
#[test]
fn no_source_file_is_longer_than_800_lines() {
    fn walk(dir: &std::path::Path, long: &mut Vec<String>) {
        for e in std::fs::read_dir(dir).unwrap().flatten() {
            let p = e.path();
            if p.is_dir() { walk(&p, long); continue; }
            if p.extension().is_some_and(|x| x == "rs") {
                let n = std::fs::read_to_string(&p).unwrap().lines().count();
                if n > 800 { long.push(format!("{} ({n} lines)", p.display())); }
            }
        }
    }
    let mut long = vec![];
    walk(&std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("src"), &mut long);
    assert!(long.is_empty(), "split these files: {long:?}");
}

#[test]
fn a_refresh_that_changes_nothing_is_recognised() {
    let a = vec![r("a.txt", false, 5, 1), r("D", true, 0, 2)];
    let mut b = vec![r("a.txt", false, 5, 1), r("D", true, 999, 2)]; // the size of a folder is filled in later: not a change
    assert!(same_listing(&a, &b));
    b[0].size = 6; // a file that grew is
    assert!(!same_listing(&a, &b));
    assert!(!same_listing(&a, &a[..1]));
}

/// The folder watch really posts a message when another program creates a file, and not before.
#[test]
fn the_folder_watch_reports_a_new_file() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, PeekMessageW, HWND_MESSAGE, MSG, PM_REMOVE};
    let _one = oxyde_common::guard::LockExt::lock_safe(&watch::TEST_LOCK);
    let d = std::env::temp_dir().join(format!("rx-watch-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    unsafe {
        let win = CreateWindowExW(0, w("STATIC").as_ptr(), std::ptr::null(), 0, 0, 0, 0, 0, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
        assert!(!win.is_null());
        let got = |ms: u64| {
            let t = std::time::Instant::now();
            while t.elapsed().as_millis() < ms as u128 {
                let mut m: MSG = std::mem::zeroed();
                if PeekMessageW(&mut m, win, watch::WM_WATCH, watch::WM_WATCH, PM_REMOVE) != 0 { return Some(m.wParam); }
                std::thread::sleep(std::time::Duration::from_millis(20));
            }
            None
        };
        watch::start(win, &d);
        assert!(got(1200).is_none(), "nothing changed yet");
        std::fs::write(d.join("new.txt"), "x").unwrap();
        let era = got(4000).expect("a message after the file appeared");
        assert!(watch::current(era));
        watch::start(win, &std::env::temp_dir().join("rx-no-such-folder")); // leaving the folder: the old watch is stale
        assert!(!watch::current(era));
        DestroyWindow(win);
    }
    let _ = std::fs::remove_dir_all(&d);
}

#[test]
fn only_plain_folders_are_listed_off_the_ui_thread() {
    assert!(is_plain(std::path::Path::new(r"C:\Windows")));
    assert!(is_plain(std::path::Path::new(r"\\server\share\dir")));
    assert!(!is_plain(std::path::Path::new(FAVS)));
    assert!(!is_plain(std::path::Path::new(BIN)));
    assert!(!is_plain(std::path::Path::new(&format!(r"{}\Phone", sh::PORTABLE))));
}

/// A folder of 2 000 files lists correctly through the worker path, in the order the sort promises.
#[test]
fn a_big_folder_lists_and_sorts_on_a_worker() {
    let d = std::env::temp_dir().join(format!("rx-big-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for i in 0..2000 { std::fs::write(d.join(format!("f{:05}.txt", 1999 - i)), "x").unwrap(); }
    std::fs::create_dir(d.join("sub")).unwrap();
    let dd = d.clone();
    let rows = pending::run(move || rows_of(&dd), |_| {}, std::time::Duration::MAX).unwrap().unwrap();
    let _ = std::fs::remove_dir_all(&d);
    assert_eq!(rows.len(), 2001);
    assert_eq!(rows[0].name, "sub"); // folders first
    assert_eq!(rows[1].name, "f00000.txt");
    assert_eq!(rows[2000].name, "f01999.txt");
}

#[test]
fn tree_size_counts_files_and_gives_up_over_budget() {
    let root = std::env::temp_dir().join(format!("rx-size-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&root);
    std::fs::create_dir_all(root.join("sub")).unwrap();
    std::fs::write(root.join("a.bin"), [0u8; 10]).unwrap();
    std::fs::write(root.join("sub").join("b.bin"), [0u8; 5]).unwrap();
    let until = std::time::Instant::now() + std::time::Duration::from_secs(30);
    let never = || false;
    assert_eq!(tree_size(&root, &never, &mut 100, until), Some(15));
    assert_eq!(tree_size(&root, &never, &mut 2, until), None, "trop d'entrées : pas de taille partielle");
    assert_eq!(tree_size(&root, &|| true, &mut 100, until), None, "listing périmé");
    assert_eq!(tree_size(&root, &never, &mut 100, std::time::Instant::now() - std::time::Duration::from_secs(1)), None);
    assert!(skip_sizes(Path::new(r"\\serveur\partage\dossier")));
    let _ = std::fs::remove_dir_all(&root);
}

#[test]
fn a_large_selection_binds_one_folder_and_own_icons_are_by_extension() {
    let a = |n: &str| PathBuf::from(format!(r"C:\d\{n}"));
    assert_eq!(sh::common_parent(&[a("1"), a("2"), a("3")]), Some(Path::new(r"C:\d")));
    assert_eq!(sh::common_parent(&[a("1"), PathBuf::from(r"C:\e\2")]), None, "dossiers différents : chemin complet");
    assert!(sh::is_own("exe", false) && sh::is_own("lnk", false));
    assert!(!sh::is_own("exe", true) && !sh::is_own("txt", false));
}

/// La surveillance ne relit que les fichiers touchés : un nouveau fichier entre à sa place, un supprimé sort, le reste est gardé.
#[test]
fn a_watched_change_only_rereads_the_named_files() {
    let d = std::env::temp_dir().join(format!("rx-patch-test-{}", std::process::id()));
    std::fs::create_dir_all(&d).unwrap();
    for n in ["a.txt", "c.txt"] { std::fs::write(d.join(n), "x").unwrap(); }
    let before: Vec<Row> = rows_of(&d).unwrap().into_iter().filter(|r| !r.hdr).collect();
    std::fs::write(d.join("b.txt"), "12345").unwrap();
    std::fs::remove_file(d.join("c.txt")).unwrap();
    let after = patched(&d, before, &["b.txt".to_string(), "C.TXT".to_string(), "b.txt".to_string()]);
    let names: Vec<(&str, u64)> = after.iter().filter(|r| !r.hdr).map(|r| (r.name.as_str(), r.size)).collect();
    assert!(names.contains(&("a.txt", 1)) && names.contains(&("b.txt", 5)) && names.len() == 2, "{names:?}");
    assert!(same_listing(&after, &rows_of(&d).unwrap()), "le résultat est celui d'un listing complet");
    std::fs::remove_dir_all(&d).unwrap();
}

/// Un dossier distant illisible n'est jamais sondé depuis la fenêtre : il « ne répond pas ».
#[test]
fn an_unreadable_remote_folder_is_not_probed_again() {
    assert_eq!(load_error(true, || panic!("pas de sonde sur le thread d'interface")), 3);
    assert_eq!((load_error(false, || true), load_error(false, || false)), (2, 1));
}

#[test]
fn a_refresh_keeps_the_row_the_arrows_start_from() {
    let rows = [("Aujourd'hui", true), ("a.jpg", false), ("B.JPG", false), ("Hier", true), ("c.jpg", false)];
    let keep: std::collections::HashSet<String> = ["b.jpg".to_string()].into();
    let it = || rows.iter().copied();
    assert_eq!(super::restored(it(), &keep, Some("b.jpg"), Some(2)), (vec![2], Some(2)));
    assert_eq!(super::restored(it(), &keep, None, None), (vec![2], Some(2)), "sans repère connu : la première ligne sélectionnée");
    assert_eq!(super::restored(it(), &keep, Some("c.jpg"), Some(4)), (vec![2], Some(4)), "Ctrl+flèche : le repère n'est pas la sélection");
    assert_eq!(super::restored(it(), &keep, Some("supprimé.jpg"), Some(1)), (vec![2], Some(2)));
    assert_eq!(super::restored(it(), &Default::default(), Some("hier"), Some(3)), (vec![], None), "jamais un titre de date");
    // le fichier sélectionné a été supprimé : le suivant prend sa place, le précédent s'il était le dernier
    let gone: std::collections::HashSet<String> = ["supprimé.jpg".to_string()].into();
    assert_eq!(super::restored(it(), &gone, Some("supprimé.jpg"), Some(2)), (vec![2], Some(2)));
    assert_eq!(super::restored(it(), &gone, Some("supprimé.jpg"), Some(3)), (vec![4], Some(4)), "pas sur le titre de date");
    assert_eq!(super::restored(it(), &gone, Some("supprimé.jpg"), Some(5)), (vec![4], Some(4)));
    assert_eq!(super::restored([("Hier", true)].into_iter(), &gone, None, Some(1)), (vec![], None), "dossier vidé : plus rien à sélectionner");
}
