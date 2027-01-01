//! Une mise à jour d'Oxyde arrête de force tous les programmes des modules (un exe en cours ne peut pas être remplacé, et un
//! processus resté sur l'ancienne version fausserait la mise à jour), puis relance ceux qui tournaient.
use crate::*;
use std::path::Path;

/// Un programme de module qui tournait au moment de l'arrêt.
pub(crate) struct Running {
    pub(crate) exe: PathBuf,
    pub(crate) cmdline: String,
}

/// Les dossiers d'installation des modules (sous Program Files).
fn module_dirs() -> Vec<PathBuf> {
    vec![rx_dir(), search_dir(), tm_dir(), boost_dir(), db_dir(), cap_dir(), pj_dir(), documents_dir(), diagrammes_dir(), cl_dir(), files_dir(), photos_dir()]
}

/// `image` est-elle un fichier d'un de ces dossiers ? (comparaison sans casse, sur des composants entiers)
pub(crate) fn is_under(dirs: &[PathBuf], image: &Path) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let image = low(image);
    dirs.iter().any(|d| image.starts_with(low(d)))
}

/// Programmes à rouvrir après la mise à jour : ceux qu'un utilisateur attend (zone de notification, fenêtres). Les outils lancés
/// pour une opération (debloat, cleanup : relancé, il supprimerait encore) ne sont pas relancés.
const RESTART: [&str; 5] = [oxyde_common::contract::CAPTURE_EXE, oxyde_common::contract::PROJECTS_EXE, oxyde_common::contract::DOCUMENTS_EXE, oxyde_common::contract::DIAGRAMS_EXE, "oxyde-photos.exe"];

fn wanted_again(exe: &Path) -> bool {
    exe.file_name().is_some_and(|n| RESTART.iter().any(|r| n.eq_ignore_ascii_case(r)))
}

/// Les applications qui ont un document ouvert : fermeture normale d'abord (elles enregistrent), 8 s au plus chacune.
pub(crate) fn ask_to_close(exe: &str) {
    if ![oxyde_common::contract::DOCUMENTS_EXE, oxyde_common::contract::DIAGRAMS_EXE].iter().any(|a| exe.eq_ignore_ascii_case(a)) || !is_running(exe) {
        return;
    }
    let _ = run("taskkill", &["/im", exe]);
    for _ in 0..80 {
        if !is_running(exe) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

/// Tue tous les programmes des modules et attend qu'ils aient disparu (5 s au plus). Renvoie ceux qui tournaient.
pub(crate) fn stop_modules() -> Vec<Running> {
    let dirs = module_dirs();
    let me = std::process::id();
    let mine = |pid: u32| oxyde_common::proc::image_path(pid).map(PathBuf::from).filter(|p| pid != me && is_under(&dirs, p));
    let found: Vec<(u32, PathBuf)> = oxyde_common::proc::list().into_iter().filter_map(|(pid, _)| mine(pid).map(|p| (pid, p))).collect();
    let list = found.iter().map(|(pid, exe)| Running { exe: exe.clone(), cmdline: oxyde_common::proc::cmdline(*pid).unwrap_or_default() }).collect();
    for (_, exe) in &found {
        if let Some(name) = exe.file_name() {
            ask_to_close(&name.to_string_lossy());
        }
    }
    for (pid, _) in &found {
        oxyde_common::proc::kill(*pid);
    }
    for _ in 0..50 {
        if found.iter().all(|(pid, exe)| oxyde_common::proc::image_path(*pid).map(PathBuf::from).is_none_or(|p| p != *exe)) {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    log(&format!("mise à jour : {} programme(s) de modules arrêté(s)", found.len()));
    list
}

/// Relance ce qui a été arrêté et ne tourne pas déjà (l'installation d'un module peut l'avoir redémarré), avec le jeton normal de
/// l'utilisateur.
pub(crate) fn restart_modules(list: &[Running]) {
    let mut done: Vec<String> = Vec::new();
    for r in list.iter().filter(|r| wanted_again(&r.exe) && r.exe.is_file()) {
        let name = r.exe.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
        if done.contains(&name) || is_running(&name) {
            continue;
        }
        done.push(name.clone());
        if !oxyde_common::launch::command_line(&restart_cmdline(&r.exe, &r.cmdline)) {
            soft(&format!("{name} n'a pas été relancé"), Err("démarrage impossible".into()));
        }
    }
}

/// Lancement sans fenêtre d'un programme résident.
pub(crate) fn background_line(exe: &Path) -> String {
    format!("\"{}\" {}", exe.display(), oxyde_common::contract::BACKGROUND)
}

/// La ligne de commande d'origine, ou l'exe seul quand elle n'a pas pu être lue.
fn restart_cmdline(exe: &Path, cmdline: &str) -> String {
    // personne ne les a demandés : ni fenêtre, ni sélection de zone
    let resident = [oxyde_common::contract::CAPTURE_EXE, oxyde_common::contract::PROJECTS_EXE];
    if exe.file_name().is_some_and(|n| resident.iter().any(|r| n.eq_ignore_ascii_case(r))) {
        return background_line(exe);
    }
    if cmdline.trim().is_empty() { format!("\"{}\"", exe.display()) } else { cmdline.trim().to_string() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_files_inside_a_module_folder_are_stopped() {
        let dirs = vec![PathBuf::from(r"C:\Program Files\rtaskmgr"), PathBuf::from(r"C:\Program Files\capture")];
        assert!(is_under(&dirs, Path::new(r"C:\Program Files\rtaskmgr\rtaskmgr-win32.exe")));
        assert!(is_under(&dirs, Path::new(r"c:\program files\CAPTURE\capture.exe")));
        assert!(!is_under(&dirs, Path::new(r"C:\Program Files\captured\x.exe")), "un autre dossier au nom proche");
        assert!(!is_under(&dirs, Path::new(r"C:\Program Files\Oxyde\Oxyde.exe")), "Oxyde lui-même reste");
    }

    #[test]
    fn tools_run_for_an_operation_are_not_restarted() {
        assert!(wanted_again(Path::new(r"C:\Program Files\capture\capture.exe")));
        assert!(wanted_again(Path::new(r"C:\Program Files\capture\CAPTURE.EXE")));
        assert!(!wanted_again(Path::new(r"C:\Program Files\debloat\debloat.exe")));
        assert!(!wanted_again(Path::new(r"C:\Program Files\cleanup\cleanup.exe")), "un nettoyage interrompu ne repart pas");
        assert!(wanted_again(Path::new(r"C:\Program Files\diagrammes\diagrammes.exe")));
    }

    #[test]
    fn resident_programs_come_back_without_opening_anything() {
        for n in ["capture.exe", "projets.exe"] {
            let exe = PathBuf::from(format!(r"C:\x\{n}"));
            for old in ["", &format!("\"{}\"", exe.display()), &format!("\"{}\" --region", exe.display())] {
                assert_eq!(restart_cmdline(&exe, old), format!("\"{}\" --background", exe.display()));
            }
        }
    }

    #[test]
    fn the_original_command_line_is_kept() {
        let exe = Path::new(r"C:\x\a.exe");
        assert_eq!(restart_cmdline(exe, r#""C:\x\a.exe" --tray "#), r#""C:\x\a.exe" --tray"#);
        assert_eq!(restart_cmdline(exe, ""), r#""C:\x\a.exe""#);
    }
}
