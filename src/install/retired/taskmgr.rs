//! Retrait du gestionnaire des tâches d'Oxyde : ce qu'il avait appliqué est annulé, puis Windows retrouve le sien.
use crate::*;

const TM_EXE: &str = "rtaskmgr-win32.exe";
const TM_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";
/// Le remplaçant qu'un autre programme avait posé avant nous (Process Explorer) : remis en place au retrait.
const TM_STATE: &str = r"HKLM\SOFTWARE\oxyde\rtaskmgr-win32";
const IFEO: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";
/// Visés par une ancienne option qui les bloquait (Debugger = systray.exe).
const SHELL_EXES: [&str; 4] = ["StartMenuExperienceHost.exe", "Widgets.exe", "WidgetService.exe", "PhoneExperienceHost.exe"];

pub(crate) fn tm_dir() -> PathBuf {
    program_files().join("rtaskmgr")
}

/// Seulement la nôtre : la valeur posée par un autre programme n'est pas touchée.
fn ours() -> bool {
    reg_str(TM_KEY, "Debugger").is_some_and(|d| d.to_lowercase().contains("rtaskmgr"))
}

pub(super) fn present() -> bool {
    tm_dir().is_dir() || ours()
}

fn unblock_shell() -> Result<(), String> {
    for exe in SHELL_EXES {
        let key = format!(r"{IFEO}\{exe}");
        if reg_str(&key, "Debugger").is_some_and(|d| d.to_lowercase().ends_with(r"\system32\systray.exe")) {
            run("reg", &["delete", &key, "/v", "Debugger", "/f"])?;
        }
    }
    Ok(())
}

pub(super) fn retire() -> Result<(), String> {
    if !present() {
        return Ok(());
    }
    let _ = run("taskkill", &["/f", "/im", TM_EXE]);
    // le registre d'abord : sans l'exe, le Gestionnaire des tâches ne s'ouvrirait plus
    match reg_str(TM_STATE, "Debugger") {
        Some(old) => run("reg", &["add", TM_KEY, "/v", "Debugger", "/t", "REG_SZ", "/d", &old, "/f"])?,
        None if ours() => run("reg", &["delete", TM_KEY, "/v", "Debugger", "/f"])?,
        None => {}
    }
    // en cas d'échec, les fichiers restent en place et le retrait sera retenté
    boost::profile_off()?;
    unblock_shell()?;
    // avec le Débloat installé, ses groupes sont les siens : on n'y touche pas
    if !db_dir().join(oxyde_common::contract::DEBLOAT_EXE).is_file() {
        for id in boost::ALL.into_iter().filter(|&id| !matches!(id, boost::Id::Game | boost::Id::Work) && boost::applied(id)) {
            boost::run(id, false)?;
        }
    }
    let _ = run("reg", &["delete", TM_STATE, "/f"]);
    let _ = run("schtasks", &["/delete", "/tn", "rtaskmgr", "/f"]);
    let _ = run("schtasks", &["/delete", "/tn", "rtaskmgr-boot", "/f"]);
    let _ = fs::remove_file(start_lnk("Task manager"));
    super::remove_dir(&tm_dir())
}
