//! Oxyde itself: the copy in Program Files, the "Installed apps" entry, the Start Menu shortcut, the manual update (a newer
//! oxyde.exe shared by hand, run from any folder) and "Supprimer Oxyde". Nothing here touches the network (see update.rs).
use oxyde_common::guard::LockExt;
use super::swap::swap_all;
use crate::*;

/// The "Installed apps" entry: Oxyde can be removed from Windows Settings even when the shared exe is gone (#178).
const ARP: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall\Oxyde";

fn home() -> PathBuf {
    home_dir(&program_files())
}

fn self_exe() -> PathBuf {
    home_exe(&program_files())
}

/// This build's version.
pub(crate) fn current() -> &'static str {
    concat!("v", env!("CARGO_PKG_VERSION"))
}

/// What the welcome screen offers: install, or update the copy that is already in Program Files, with the version it has.
pub(crate) fn offer_now() -> (Offer, Option<String>) {
    if !self_exe().is_file() {
        return (Offer::Install, None);
    }
    let old = reg_str(ARP, "DisplayVersion");
    (Offer::Update(relation(old.as_deref(), env!("CARGO_PKG_VERSION"))), old)
}

/// Leftovers of earlier swaps (`Oxyde.exe.old`, `.new`) whose program has exited since.
pub(crate) fn sweep() {
    super::update::sweep_download();
    for e in fs::read_dir(home()).into_iter().flatten().flatten() {
        let n = e.file_name().to_string_lossy().to_lowercase();
        if n.contains(".exe.old") || n.ends_with(".exe.new") {
            let _ = fs::remove_file(e.path());
        }
    }
}

/// "Supprimer Oxyde": the uninstall entry, the shortcut and the installed copy go. A running copy cannot delete itself:
/// when the folder is still there, a detached PowerShell removes it once this process has exited (the result page stays open as long
/// as the user wants), unless Oxyde was installed again meanwhile.
pub(crate) fn remove_self() {
    progress::begin(SELF_ROW, false);
    progress::plan(&["Suppression de l'entrée « Applications installées »", "Suppression du raccourci du menu Démarrer", "Suppression du dossier d'Oxyde"]);
    progress::step("Suppression de l'entrée « Applications installées »");
    let _ = run("reg", &["delete", ARP, "/f"]);
    progress::step("Suppression du raccourci du menu Démarrer");
    remove_shortcut("Oxyde");
    remove_old_shortcuts("Oxyde", "oxyde.exe");
    progress::step("Suppression du dossier d'Oxyde");
    crate::ui::tray::quit_others(); // depuis « Applications installées » : la copie en veille tiendrait son exe
    let _ = fs::remove_dir_all(home());
    if home().exists() {
        let _ = oxyde_common::exec::command("powershell").args(["-NoProfile", "-NonInteractive", "-Command", &remove_later(std::process::id(), &home())]).current_dir(env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).spawn();
    }
    progress::end(Ok(()));
}

fn remove_later(pid: u32, dir: &Path) -> String {
    let arp = ARP.replacen("HKLM", "HKLM:", 1);
    let dir = dir.display().to_string().replace('\'', "''");
    format!("Wait-Process -Id {pid} -ErrorAction SilentlyContinue; Start-Sleep 1; if (-not (Test-Path '{arp}')) {{ [IO.Directory]::Delete('{dir}', $true) }}")
}

/// The button of the welcome screen (and `oxyde setup`). Not installed: puts Oxyde in Program Files and registers it. Installed:
/// the manual update (see `update_self`). Then starts the installed copy. Enables no module and never enables a disabled one.
/// `older`: the user confirmed replacing the installed copy by an older version.
pub(crate) fn setup(older: bool) -> Result<String, String> {
    WARN.lock_safe().clear();
    let (offer, old) = offer_now();
    let done = match offer {
        Offer::Install => enable().inspect_err(|e| log(&format!("installation d'Oxyde : ERREUR {e}"))).map(|_| format!("Oxyde est installé dans {}.", home().display())),
        Offer::Update(rel) => {
            if rel == Relation::Older && !older {
                return Err(format!("Cette version ({}) est plus ancienne que celle qui est installée ({}) : mise à jour refusée.", current(), old.unwrap_or_default()));
            }
            update_self().inspect_err(|e| log(&format!("mise à jour d'Oxyde : ERREUR {e}")))
        }
    }?;
    let w = WARN.lock_safe().clone();
    log(&format!("{} : terminée {}", if offer == Offer::Install { "installation d'Oxyde" } else { "mise à jour d'Oxyde" }, w.join(" | ")));
    crate::ui::tray::quit_others();
    let exe = self_exe();
    // the app needs administrator rights anyway (manifest): started from this elevated process it does not ask a second time
    // sans hériter de la sortie de cette commande : l'application reste en veille et garderait ouvert le fichier où elle est redirigée
    let quiet = std::process::Stdio::null;
    if oxyde_common::exec::gui_command(&exe).stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().is_err() {
        return Err(format!("{done} Mais Oxyde n'a pas pu démarrer ; lancez-le depuis le menu Démarrer."));
    }
    Ok(done)
}

/// Manual update: this exe (a newer oxyde.exe, run from any folder) replaces the installed copy, then every ENABLED module is
/// redeployed from the exes it carries (the same step as `update <module>`; a disabled module is left alone). Settings
/// (ProgramData\Oxyde, %APPDATA%, logs) are not touched. The installed Oxyde.exe may be running: it is renamed aside, not overwritten.
fn update_self() -> Result<String, String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    let target = self_exe();
    let stopped = stop_modules(); // avant tout : les exes des modules, et peut-être Oxyde.exe, ne doivent plus tourner
    let same = me.canonicalize().ok().zip(target.canonicalize().ok()).is_some_and(|(a, b)| a == b);
    if !same
        && let Err(e) = swap_all(&me, &[target]) {
            restart_modules(&stopped); // rien n'a changé : les modules reviennent comme avant
            return Err(format!("Oxyde.exe n'a pas pu être remplacé : {e}"));
        }
    sweep();
    register(); // DisplayVersion
    let mut errs = Vec::new();
    let todo: Vec<usize> = (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && (PLUGINS[i].installed)()).collect();
    progress::queue(&todo.iter().map(|&i| (i, true)).collect::<Vec<_>>()); // l'écran de mise à jour en montre l'avancement
    for i in todo {
        if let Err(e) = install_plugin(i) {
            errs.push(format!("{} : {e}", PLUGINS[i].name));
        }
    }
    if let Err(e) = retire_modules() {
        errs.push(format!("modules abandonnés : {e}"));
    }
    restart_modules(&stopped);
    if errs.is_empty() {
        let _ = fs::write(stamp(), env!("CARGO_PKG_VERSION"));
        Ok(format!("Oxyde est mis à jour ({}).", current()))
    } else {
        Err(format!("Oxyde.exe est remplacé mais des modules n'ont pas pu être mis à jour : {}", errs.join(" ; ")))
    }
}

fn stamp() -> PathBuf {
    home().join("modules.ver")
}

/// The installed copy has just started with a version other than the one its modules were last deployed from (an Oxyde.exe copied
/// over, an update run elsewhere, a crash half way): every enabled module is redeployed from the exes this copy carries, so no
/// module has to be switched off and on again. Quiet and in the background; the stamp is written only when nothing failed.
pub(crate) fn sync_modules() {
    if fs::read_to_string(stamp()).is_ok_and(|v| v.trim() == env!("CARGO_PKG_VERSION")) {
        return;
    }
    let _ = oxyde_common::guard::spawn("oxyde", "home#1", || {
        // pas en même temps qu'une installation lancée depuis la fenêtre (journal et avancement partagés) ; reprise au prochain démarrage
        if BUSY.swap(true, std::sync::atomic::Ordering::Relaxed) {
            return;
        }
        struct Free;
        impl Drop for Free {
            fn drop(&mut self) {
                BUSY.store(false, std::sync::atomic::Ordering::Relaxed);
            }
        }
        let _free = Free;
        let stopped = stop_modules();
        let mut errs = Vec::new();
        for i in (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some() && (PLUGINS[i].installed)()) {
            if let Err(e) = install_plugin(i) {
                errs.push(format!("{} : {e}", PLUGINS[i].name));
            }
        }
        if let Err(e) = retire_modules() {
            errs.push(format!("modules abandonnés : {e}"));
        }
        restart_modules(&stopped);
        log(&format!("modules remis à jour au démarrage ({}) : {}", current(), if errs.is_empty() { "ok".into() } else { errs.join(" ; ") }));
        if errs.is_empty() {
            let _ = fs::write(stamp(), env!("CARGO_PKG_VERSION"));
        }
    });
}

/// The uninstall entry (with this build's version) and the Start Menu shortcut; failures are warnings (install.log).
fn register() {
    let exe = self_exe().display().to_string();
    let uninstall = format!("\"{exe}\" rollback --yes");
    let vals = [("DisplayName", "REG_SZ", "Oxyde"), ("DisplayVersion", "REG_SZ", env!("CARGO_PKG_VERSION")), ("Publisher", "REG_SZ", "Oxyde"), ("DisplayIcon", "REG_SZ", &exe), ("UninstallString", "REG_SZ", &uninstall), ("NoModify", "REG_DWORD", "1"), ("NoRepair", "REG_DWORD", "1")];
    for (name, kind, data) in vals {
        soft("aucune entrée dans Applications installées", run("reg", &["add", ARP, "/v", name, "/t", kind, "/d", data, "/f"]));
    }
    soft("le raccourci « Oxyde » du menu Démarrer n'a pas été créé", shortcut("Oxyde", &self_exe()));
}

/// Copy of this exe into Program Files, the uninstall entry and the Start Menu shortcut. Only the copy is fatal.
fn enable() -> Result<(), String> {
    let me = env::current_exe().map_err(|e| e.to_string())?;
    fs::create_dir_all(home()).map_err(|e| format!("{}: {e}", home().display()))?;
    put(&me, &self_exe())?;
    register();
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_folder_goes_after_this_process_and_not_after_a_new_install() {
        let s = remove_later(42, Path::new(r"C:\Program Files\Oxyde"));
        let at = |p: &str| s.find(p).unwrap_or_else(|| panic!("{p} : {s}"));
        assert!(at("Wait-Process -Id 42 ") < at(r"Test-Path 'HKLM:\SOFTWARE\") && at("Test-Path") < at(r"Delete('C:\Program Files\Oxyde', $true)"));
    }
}
