use super::*;

fn menu_of(labels: &[&str]) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        for (i, l) in labels.iter().enumerate() {
            AppendMenuW(m, MF_STRING, i + 1, w(l).as_ptr());
        }
        m
    }
}

fn top_labels(labels: &[&str]) -> (Vec<String>, Vec<usize>) {
    unsafe {
        let m = menu_of(labels);
        let items = organize(read(m, &|_, _, _| {}, false));
        let subs = items.iter().map(|i| if i.sub.is_null() { 0 } else { GetMenuItemCount(i.sub).max(0) as usize }).collect();
        let names = items.iter().filter(|i| !i.sep).map(|i| i.label.clone()).collect();
        DestroyMenu(m);
        (names, subs)
    }
}

#[test]
fn the_two_git_entries_share_one_git_submenu() {
    let (names, subs) = top_labels(&["Propriétés", "Open Git GUI here", "Open Git Bash here"]);
    assert!(names.contains(&"Git".to_string()), "{names:?}");
    assert!(!names.iter().any(|n| n.starts_with("Open Git")), "{names:?}");
    assert_eq!(subs.iter().copied().max(), Some(2));
    assert_eq!(names.last().map(String::as_str), Some("Propriétés"));
}

#[test]
fn a_single_git_entry_stays_where_it_is() {
    let (names, _) = top_labels(&["Open Git Bash here", "Propriétés"]);
    assert!(names.contains(&"Open Git Bash here".to_string()) && !names.contains(&"Git".to_string()), "{names:?}");
}

#[test]
fn visual_studio_entries_go_when_it_is_not_installed() {
    for l in ["Ouvrir avec Visual Studio", "Ouvrir dans Visual Studio", "Open with Visual Studio", "Ouvrir le dossier dans Visual Studio"] {
        assert!(dropped_with(l, || false), "{l}");
        assert!(!dropped_with(l, || true), "{l}");
    }
    // Visual Studio Code is another program: its entry stays either way
    assert!(!dropped_with("Open with Code", || false));
    assert!(!dropped_with("Ouvrir avec Visual Studio Code", || false));
}

#[test]
fn visual_studio_is_only_looked_for_when_an_entry_names_it() {
    assert!(!dropped_with("Renommer", || panic!("the disk must not be read for this entry")));
}

#[test]
fn edit_with_an_old_windows_app_is_dropped() {
    for l in ["Modifier avec Paint", "Modifier avec Paint 3D", "Modifier avec Visionneuse d'images", "Modifier avec Visionneuse de photos Windows", "Edit with Paint"] {
        assert!(dropped_with(l, || true), "{l}");
    }
    assert!(!dropped_with("Modifier avec Notepad++", || true));
    assert!(!dropped_with("Modifier dans le Bloc-notes", || true));
    assert!(!dropped_with("Modifier", || true));
}
