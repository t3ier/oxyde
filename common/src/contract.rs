//! Ce que l'application racine et les plugins se doivent l'un à l'autre : noms de fichiers, de classes de fenêtre, de
//! messages et d'arguments. Un seul endroit, pour qu'un renommage casse la compilation plutôt que l'installateur.

pub const EXPLORER_EXE: &str = "rust-explorer.exe";
/// Les verbes par utilisateur que le module Explorateur prend : dossiers, lecteurs, et la fenêtre « Explorateur de fichiers »
/// elle-même (ce que Windows ouvre pour `explorer.exe` sans dossier, Win+E et l'icône de la barre des tâches).
pub const EXPLORER_VERBS: [&str; 4] = [
    r"HKCU\Software\Classes\Directory\shell\open",
    r"HKCU\Software\Classes\Folder\shell\open",
    r"HKCU\Software\Classes\Drive\shell\open",
    r"HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow",
];

/// La commande de `verb` pour l'explorateur `exe` : le dossier en argument, sauf pour la fenêtre sans dossier.
pub fn explorer_verb_command(exe: &str, verb: &str) -> String {
    if verb.ends_with("opennewwindow") { format!("\"{exe}\"") } else { format!("\"{exe}\" \"%1\"") }
}

/// Argument de l'explorateur : préparer les vignettes des images de l'utilisateur, sans fenêtre.
pub const EXPLORER_CACHE_THUMBS: &str = "--cache-thumbs";
pub const TASKMGR_EXE: &str = "rtaskmgr-win32.exe";
pub const DEBLOAT_EXE: &str = "debloat.exe";
pub const CAPTURE_EXE: &str = "capture.exe";

/// Fenêtre cachée du programme de capture, à qui l'appli racine envoie `WM_CAPTURE_TRIGGER` (`wParam` : 0 zone, 1 écran, 2 fenêtre, 3 dossier).
pub const CAPTURE_HOST_CLASS: &str = "OxydeCaptureHost";
pub const WM_CAPTURE_TRIGGER: u32 = 0x8000 + 2; // WM_APP + 2

/// Arguments de `debloat.exe`.
pub const DEBLOAT_APPLY: &str = "--apply";
pub const DEBLOAT_UNDO: &str = "--undo";
pub const DEBLOAT_LIST: &str = "--list";
pub const DEBLOAT_ITEMS: &str = "--items";

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn executables_are_exe_files_and_the_trigger_is_in_the_app_range() {
        for e in [EXPLORER_EXE, TASKMGR_EXE, DEBLOAT_EXE, CAPTURE_EXE] {
            assert!(e.ends_with(".exe"), "{e}");
        }
        assert!(WM_CAPTURE_TRIGGER >= 0x8000, "WM_APP + n");
    }

    #[test]
    fn the_explorer_window_itself_is_taken_and_opens_without_a_folder() {
        let window = EXPLORER_VERBS.iter().find(|v| v.contains("{52205fd8-5dfb-447d-801a-d0b52f2e83e1}")).expect("explorer.exe sans dossier");
        assert_eq!(explorer_verb_command(r"C:\x\rx.exe", window), r#""C:\x\rx.exe""#);
        assert_eq!(explorer_verb_command(r"C:\x\rx.exe", EXPLORER_VERBS[0]), r#""C:\x\rx.exe" "%1""#);
        assert!(EXPLORER_VERBS.iter().all(|v| v.starts_with("HKCU\\")), "par utilisateur : rien de Windows n'est modifié");
    }
}
