//! rtaskmgr-win32: replaces Task Manager through an IFEO Debugger; ships debloat next to it.
use crate::*;

pub(crate) const TM_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\taskmgr.exe";

/// Another replacement's Debugger (Process Explorer's "Replace Task Manager" writes the same value), saved once, put back on uninstall.
pub(crate) const TM_STATE: &str = r"HKLM\SOFTWARE\oxyde\rtaskmgr-win32";

/// Ours only: a Debugger set by another program is not this plugin.
pub(crate) fn tm_installed() -> bool {
    reg_str(TM_KEY, "Debugger").is_some_and(|d| d.to_lowercase().contains("rtaskmgr"))
}

pub(crate) fn tm_dir() -> PathBuf {
    program_files().join("rtaskmgr")
}

// Image File Execution Options "Debugger": Windows starts our exe instead of taskmgr.exe (the system file stays untouched, so this is fully reversible).
pub(crate) fn tm_install() -> Result<(), String> {
    progress::plan(&["Sauvegarde du remplaçant existant (registre)", "Extraction des fichiers", "Copie du gestionnaire des tâches", "Création du raccourci du menu Démarrer", "Création de la tâche planifiée rtaskmgr", "Remplacement de taskmgr.exe (registre)"]);
    if let Some(old) = reg_str(TM_KEY, "Debugger").filter(|_| !tm_installed() && reg_str(TM_STATE, "Debugger").is_none()) {
        progress::step("Sauvegarde du remplaçant existant (registre)");
        run("reg", &["add", TM_STATE, "/v", "Debugger", "/t", "REG_SZ", "/d", &old, "/f"])?;
    }
    with_payload(&["Task manager.exe", oxyde_common::contract::DEBLOAT_EXE], |d| {
        let dst = tm_dir().join(oxyde_common::contract::TASKMGR_EXE);
        progress::step("Copie du gestionnaire des tâches");
        let was_running = is_running(oxyde_common::contract::TASKMGR_EXE);
        let _ = run("taskkill", &["/f", "/im", oxyde_common::contract::TASKMGR_EXE]); // an update: a running exe cannot be overwritten
        fs::create_dir_all(tm_dir()).map_err(|e| e.to_string())?;
        put(&d.join("Task manager.exe"), &dst)?;
        put(&d.join(oxyde_common::contract::DEBLOAT_EXE), &tm_dir().join(oxyde_common::contract::DEBLOAT_EXE))?; // the Speed page's optional groups (updaters, Defender, NTFS, hosts)
        progress::step("Création du raccourci du menu Démarrer");
        // the search (and the bar's Start panel) lists Start Menu shortcuts only, so without one the task manager is invisible to them
        soft("le raccourci du menu Démarrer n'a pas été créé : la recherche ne trouvera pas le gestionnaire des tâches", shortcut(&start_lnk("Task manager"), &dst, ""));
        // elevated start without a UAC prompt (the exe re-launches itself through this task), so it can end protected processes
        progress::step("Création de la tâche planifiée rtaskmgr");
        let task = format!("{} Register-ScheduledTask -TaskName rtaskmgr -Force -Action (New-ScheduledTaskAction -Execute '{}') -Principal (New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive -RunLevel Highest) -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances Parallel) | Out-Null", task_user(), dst.display());
        soft("la tâche rtaskmgr n'a pas été créée : le lancement en administrateur passera par l'UAC", run("powershell", &["-NoProfile", "-Command", &task]));
        // at sign-in, hidden in the tray: it collects CPU, memory, disk and network history from the start (a light 5 s tick while hidden)
        let boot = format!("{} Register-ScheduledTask -TaskName rtaskmgr-boot -Force -Action (New-ScheduledTaskAction -Execute '{}' -Argument '--tray') -Trigger (New-ScheduledTaskTrigger -AtLogOn -User $u) -Principal (New-ScheduledTaskPrincipal -UserId $u -LogonType Interactive -RunLevel Highest) -Settings (New-ScheduledTaskSettingsSet -AllowStartIfOnBatteries -DontStopIfGoingOnBatteries -ExecutionTimeLimit ([TimeSpan]::Zero) -MultipleInstances IgnoreNew) | Out-Null", task_user(), dst.display());
        soft("le démarrage avec Windows n'a pas été programmé : l'historique ne sera collecté que fenêtre ouverte", run("powershell", &["-NoProfile", "-Command", &boot]));
        progress::step("Remplacement de taskmgr.exe (registre)");
        run("reg", &["add", TM_KEY, "/v", "Debugger", "/t", "REG_SZ", "/d", &format!("\"{}\"", dst.display()), "/f"])?;
        if was_running {
            let _ = run("schtasks", &["/run", "/tn", "rtaskmgr-boot"]); // la mise à jour l'a arrêté : il revient dans la zone de notification
        }
        Ok(())
    })
}

pub(crate) fn tm_uninstall() -> Result<(), String> {
    // first what the Speed page switched on (profile, shell blocks, debloat groups): it needs the exe and debloat.exe next to it.
    // On failure everything stays, so uninstalling again retries.
    progress::plan(&["Annulation des réglages de la page Vitesse", "Suppression du raccourci et de la tâche planifiée", "Rétablissement du Gestionnaire d'origine (registre)", "Suppression des fichiers"]);
    let exe = tm_dir().join(oxyde_common::contract::TASKMGR_EXE);
    progress::step("Annulation des réglages de la page Vitesse");
    if exe.is_file() {
        let _ = run("taskkill", &["/f", "/im", oxyde_common::contract::TASKMGR_EXE]);
        out(&exe.display().to_string(), &["--undo-speed"])?;
    }
    progress::step("Suppression du raccourci et de la tâche planifiée");
    let _ = fs::remove_file(tm_dir().join(oxyde_common::contract::DEBLOAT_EXE));
    let _ = fs::remove_file(start_lnk("Task manager"));
    let _ = run("schtasks", &["/delete", "/tn", "rtaskmgr", "/f"]);
    let _ = run("schtasks", &["/delete", "/tn", "rtaskmgr-boot", "/f"]);
    // registry first: with the exe gone, taskmgr.exe would not start at all. Only our value: the key may hold
    // other IFEO settings (e.g. mitigation policies) that are not ours to remove. The replacement found at install comes back.
    progress::step("Rétablissement du Gestionnaire d'origine (registre)");
    match reg_str(TM_STATE, "Debugger") {
        Some(old) => run("reg", &["add", TM_KEY, "/v", "Debugger", "/t", "REG_SZ", "/d", &old, "/f"])?,
        None if tm_installed() => run("reg", &["delete", TM_KEY, "/v", "Debugger", "/f"])?,
        None => {}
    }
    progress::step("Suppression des fichiers");
    let _ = run("reg", &["delete", TM_STATE, "/f"]);
    let _ = run("taskkill", &["/f", "/im", oxyde_common::contract::TASKMGR_EXE]);
    let _ = fs::remove_file(tm_dir().join(oxyde_common::contract::TASKMGR_EXE));
    let _ = fs::remove_dir(tm_dir()); // only succeeds when empty
    Ok(())
}
