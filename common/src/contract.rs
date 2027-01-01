//! Ce que l'application racine et les plugins se doivent l'un à l'autre : noms de fichiers, de classes de fenêtre, de
//! messages et d'arguments. Un seul endroit, pour qu'un renommage casse la compilation plutôt que l'installateur.

pub const DEBLOAT_EXE: &str = "debloat.exe";
pub const CAPTURE_EXE: &str = "capture.exe";

/// Fenêtre cachée du programme de capture, à qui l'appli racine envoie `WM_CAPTURE_TRIGGER` (`wParam` : 0 zone, 1 écran, 2 fenêtre, 3 dossier).
pub const CAPTURE_HOST_CLASS: &str = "OxydeCaptureHost";
pub const WM_CAPTURE_TRIGGER: u32 = 0x8000 + 2; // WM_APP + 2

/// Argument de Snap et de Pilot lancés sans qu'on les ait demandés (ouverture de session, mise à jour) : ils restent près de l'horloge.
/// Sans argument, Snap ouvre la sélection de zone et Pilot sa fenêtre.
pub const BACKGROUND: &str = "--background";

pub const PROJECTS_EXE: &str = "projets.exe";
pub const DOCUMENTS_EXE: &str = "documents-techniques.exe";
pub const DIAGRAMS_EXE: &str = "diagrammes.exe";
/// Fenêtre de « Gestion de projets » : l'application racine lui envoie ces messages (l'ouvrir, relire son raccourci clavier).
pub const PROJECTS_HOST_CLASS: &str = "OxydeProjetsHost";
pub const WM_PROJECTS_SHOW: u32 = 0x8000 + 2; // WM_APP + 2
pub const WM_PROJECTS_SETTINGS: u32 = 0x8000 + 3; // WM_APP + 3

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
        for e in [DEBLOAT_EXE, CAPTURE_EXE, PROJECTS_EXE] {
            assert!(e.ends_with(".exe"), "{e}");
        }
        assert!(WM_CAPTURE_TRIGGER >= 0x8000, "WM_APP + n");
    }

}
