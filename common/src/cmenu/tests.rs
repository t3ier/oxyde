use super::*;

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
