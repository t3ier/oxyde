//! rust-explorer: the file manager that replaces Explorer as the folder handler (Win+E, folders, drives). The taskbar, the Start menu
//! and the desktop stay Windows'.
use oxyde_common::guard::LockExt;
use crate::*;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD,
    RegCloseKey, RegFlushKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

mod dword_snapshot;
mod service_control;
mod service_state;
use dword_snapshot::{Dword, backup_and_set, restore};
use service_control::{change_start, current_state, ensure_state, is_stopped};
use service_state::{ServiceState, restore_start_and_state};

pub(crate) fn rx_dir() -> PathBuf {
    program_files().join("rust-explorer")
}

// Install: our files in Program Files, folders / drives opened from any program go to rust-explorer (HKCU class verbs of the
// installing user), a few services are trimmed (originals saved first). Uninstall puts everything back.
pub(crate) const RX_STATE: &str = r"HKLM\SOFTWARE\oxyde\rust-explorer";
pub(crate) const GUARD_TASK: &str = "oxyde-explorer-guard";
pub(crate) const RX_FOLDERS: [&str; 4] = oxyde_common::contract::EXPLORER_VERBS;

// The original DWORDs are saved in the installer's HKLM state key before changing them.
const RX_SVCS: [(&str, u32); 5] = [("PcaSvc", 4), ("InventorySvc", 4), ("lfsvc", 4), ("cbdhsvc", 4), ("DoSvc", 3)];
const SPLIT_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control";
const SPLIT_VALUE: &str = "SvcHostSplitThresholdInKB";

fn svc_key(name: &str) -> String {
    format!(r"HKLM\SYSTEM\CurrentControlSet\Services\{name}")
}

fn trim_subkey(key: &str) -> Vec<u16> {
    wide(key.strip_prefix(r"HKLM\").expect("service settings live under HKLM"))
}

fn trim_registry_error(key: &str, name: &str, code: u32) -> String {
    format!(r"{key}\{name}: {}", std::io::Error::from_raw_os_error(code as i32))
}

fn trim_read((key, name): Dword<'_>) -> Result<Option<u32>, String> {
    let subkey = trim_subkey(key);
    let value_name = wide(name);
    let mut value = 0u32;
    let mut len = size_of::<u32>() as u32;
    let code = unsafe {
        RegGetValueW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), value_name.as_ptr(), RRF_RT_REG_DWORD,
            null_mut(), (&mut value as *mut u32).cast(), &mut len)
    };
    match code {
        ERROR_SUCCESS if len == size_of::<u32>() as u32 => Ok(Some(value)),
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(None),
        ERROR_SUCCESS => Err(trim_registry_error(key, name, ERROR_INVALID_DATA)),
        _ => Err(trim_registry_error(key, name, code)),
    }
}

fn trim_write((key, name): Dword<'_>, value: u32) -> Result<(), String> {
    let subkey = trim_subkey(key);
    let value_name = wide(name);
    let mut handle = null_mut();
    // Open an existing key so a removed service is not recreated during uninstall.
    let code = unsafe {
        RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_QUERY_VALUE | KEY_SET_VALUE, &mut handle)
    };
    if code != ERROR_SUCCESS {
        return Err(trim_registry_error(key, name, code));
    }
    let bytes = value.to_le_bytes();
    let mut code = unsafe { RegSetValueExW(handle, value_name.as_ptr(), 0, REG_DWORD, bytes.as_ptr(), bytes.len() as u32) };
    if code == ERROR_SUCCESS && key == RX_STATE {
        // The backup and the service setting are in different hives. Persist the backup first.
        code = unsafe { RegFlushKey(handle) };
    }
    unsafe { RegCloseKey(handle) };
    if code != ERROR_SUCCESS {
        return Err(trim_registry_error(key, name, code));
    }
    if trim_read((key, name))? != Some(value) {
        return Err(format!("{key} : impossible de vérifier l'écriture de {name}"));
    }
    Ok(())
}

fn saved_service_state(name: &str) -> Result<Option<ServiceState>, String> {
    let Some(value) = trim_read((RX_STATE, &format!("{name}State")))? else { return Ok(None) };
    ServiceState::from_status(value).map(Some).ok_or_else(|| format!("{name} : état de service enregistré non valide {value}"))
}

fn write_service_start(name: &str, start: u32) -> Result<(), String> {
    change_start(name, start)?;
    if trim_read((&svc_key(name), "Start"))? != Some(start) {
        return Err(format!("{name} : impossible de vérifier le mode de démarrage"));
    }
    Ok(())
}

fn apply_service_setting(name: &str, start: u32) -> Result<(), String> {
    let key = svc_key(name);
    let changed = backup_and_set((&key, "Start"), (RX_STATE, name), start, trim_read, |address, value| {
        if address.0 == RX_STATE {
            return trim_write(address, value);
        }
        if saved_service_state(name)?.is_none() {
            let original = current_state(name)?;
            trim_write((RX_STATE, &format!("{name}State")), original as u32)?;
        }
        write_service_start(name, value)
    })?;
    if changed && start == 4 {
        ensure_state(name, ServiceState::Stopped)?;
    }
    Ok(())
}

fn restore_service_setting(name: &str) -> Result<bool, String> {
    let Some(start) = trim_read((RX_STATE, name))? else { return Ok(false) };
    let key = svc_key(name);
    let Some(state) = saved_service_state(name)? else {
        return restore((&key, "Start"), (RX_STATE, name), trim_read, trim_write);
    };
    let needs_temporary_enable = || {
        if trim_read((&key, "Start"))? == Some(4) {
            return is_stopped(name);
        }
        Ok(false)
    };
    restore_start_and_state(start, state, needs_temporary_enable, |start| {
        if trim_read((&key, "Start"))? != Some(start) {
            write_service_start(name, start)?;
        }
        Ok(())
    }, |state| ensure_state(name, state))?;
    Ok(true)
}

/// Still restored on uninstall (older versions turned them off), never turned off any more: cbdhsvc is the clipboard history
/// (Win+V), PcaSvc the compatibility assistant older games lean on (#102), lfsvc the location Windows 11 24H2 needs to list
/// Wi-Fi networks (#279).
const NO_LONGER_TRIMMED: [&str; 3] = ["cbdhsvc", "PcaSvc", "lfsvc"];

fn apply_service_trim() {
    // an update gives back what an older version turned off
    for name in NO_LONGER_TRIMMED {
        soft(name, restore_service_setting(name).map(|_| ()));
    }
    for (name, start) in RX_SVCS.into_iter().filter(|(name, _)| !NO_LONGER_TRIMMED.contains(name)) {
        soft(name, apply_service_setting(name, start));
    }
    soft(SPLIT_VALUE, backup_and_set((SPLIT_KEY, SPLIT_VALUE), (RX_STATE, SPLIT_VALUE),
        0x4000000, trim_read, trim_write).map(|_| ()));
}

fn restore_service_trim() -> Result<(), String> {
    let mut restored = false;
    let mut errors = Vec::new();
    for result in RX_SVCS.into_iter().map(|(name, _)| restore_service_setting(name))
        .chain(std::iter::once_with(|| restore((SPLIT_KEY, SPLIT_VALUE), (RX_STATE, SPLIT_VALUE), trim_read, trim_write)))
    {
        match result {
            Ok(saved) => restored |= saved,
            Err(e) => errors.push(e),
        }
    }
    if !errors.is_empty() {
        return Err(errors.join("; "));
    }
    if !restored && rx_dir().join(oxyde_common::contract::EXPLORER_EXE).is_file() {
        WARN.lock_safe().push("aucun réglage de service n'a été sauvegardé ; les valeurs actuelles ont été conservées".into());
    }
    Ok(())
}

mod folder_backup;

/// In our Program Files folder (admin-only): a .reg a user could plant would be imported by the elevated uninstall.
pub(crate) fn rx_folders_bak(i: usize) -> PathBuf {
    rx_dir().join(format!("folders-{i}.reg"))
}

fn folder_subkey(sid: &str, verb: &str) -> String {
    format!(r"{sid}\{}", verb.strip_prefix("HKCU\\").expect("per-user folder binding"))
}

fn folder_verb_exists(sid: &str, verb: &str) -> Result<bool, String> {
    use windows_sys::Win32::System::Registry::HKEY_USERS;
    let subkey = folder_subkey(sid, verb);
    let mut handle = null_mut();
    let code = unsafe { RegOpenKeyExW(HKEY_USERS, wide(&subkey).as_ptr(), 0, KEY_QUERY_VALUE, &mut handle) };
    match code {
        ERROR_SUCCESS => {
            unsafe { RegCloseKey(handle) };
            Ok(true)
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(false),
        _ => Err(format!(r"HKU\{subkey}: {}", std::io::Error::from_raw_os_error(code as i32))),
    }
}

fn folder_string(subkey: &str, name: &str) -> Result<folder_backup::RegistryString, String> {
    use folder_backup::RegistryString;
    use windows_sys::Win32::System::Registry::{HKEY_USERS, RRF_RT_REG_SZ};

    let value_name = wide(name);
    // Read the whole value, up to the Windows process command-line limit (including NUL).
    let mut data = vec![0u16; 32_767];
    let mut bytes = (data.len() * size_of::<u16>()) as u32;
    let code = unsafe {
        RegGetValueW(HKEY_USERS, wide(subkey).as_ptr(), value_name.as_ptr(), RRF_RT_REG_SZ, null_mut(),
            data.as_mut_ptr().cast(), &mut bytes)
    };
    let key = format!(r"HKU\{subkey}");
    let label = if name.is_empty() { "(Default)" } else { name };
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(RegistryString::Absent),
        ERROR_UNSUPPORTED_TYPE => return Ok(RegistryString::OtherType),
        ERROR_SUCCESS => {}
        _ => return Err(trim_registry_error(&key, label, code)),
    }
    let count = bytes as usize / size_of::<u16>();
    if !bytes.is_multiple_of(size_of::<u16>() as u32) || count == 0 || count > data.len() || data[count - 1] != 0 {
        return Err(trim_registry_error(&key, label, ERROR_INVALID_DATA));
    }
    String::from_utf16(&data[..count - 1]).map(RegistryString::Text).map_err(|e| format!(r"{key}\{label}: {e}"))
}

fn our_folder_binding(sid: &str, verb: &str) -> Result<bool, String> {
    use folder_backup::RegistryString;
    let subkey = format!(r"{}\command", folder_subkey(sid, verb));
    let RegistryString::Text(command) = folder_string(&subkey, "")? else { return Ok(false) };
    let executable = rx_dir().join(oxyde_common::contract::EXPLORER_EXE);
    if !folder_backup::uses_executable(&command, &executable.to_string_lossy()) {
        return Ok(false);
    }
    Ok(folder_string(&subkey, "DelegateExecute")?.allows_direct_command())
}

fn clear_folder_binding(sid: &str, verb: &str) -> Result<(), String> {
    if !folder_verb_exists(sid, verb)? {
        return Ok(());
    }
    let key = i18n::reg::for_user(verb, sid);
    run("reg", &["delete", &key, "/f"])?;
    if folder_verb_exists(sid, verb)? {
        return Err(format!("{key} : impossible de supprimer l'association actuelle"));
    }
    Ok(())
}

fn staged_folder_backup(backup: &Path) -> Result<PathBuf, String> {
    let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    Ok(backup.with_extension(format!("stage-{}-{timestamp}.reg", std::process::id())))
}

fn export_folder_binding(verb: &str, backup: &Path) -> Result<(), String> {
    let staging = staged_folder_backup(backup)?;
    let result = (|| {
        run("reg", &["export", verb, &staging.display().to_string(), "/y"])?;
        fs::OpenOptions::new().write(true).open(&staging)
            .and_then(|file| file.sync_all()).map_err(|e| e.to_string())?;
        // Publish a complete export and never overwrite the first copy.
        match fs::hard_link(&staging, backup) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    })();
    let _ = fs::remove_file(&staging);
    result.map_err(|e| format!("{}: {e}", backup.display()))
}

fn restore_folder_binding(sid: &str, verb: &str, backup: &Path) -> Result<(), String> {
    let source = match fs::read(backup) {
        Ok(source) => source,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Older installs had no export when the verb originally did not exist.
            // With no snapshot, only remove a binding that still points to our executable.
            return if our_folder_binding(sid, verb)? { clear_folder_binding(sid, verb) } else { Ok(()) };
        }
        Err(e) => return Err(format!("{}: {e}", backup.display())),
    };
    let staging = staged_folder_backup(backup)?;
    let result = folder_backup::restore_export(
        &source,
        sid,
        verb.strip_prefix("HKCU\\").expect("per-user folder binding"),
        |data| {
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&staging).map_err(|e| e.to_string())?;
            f.write_all(&data).map_err(|e| e.to_string())
        },
        || clear_folder_binding(sid, verb),
        |()| {
            run("reg", &["import", &staging.display().to_string()])?;
            if !folder_verb_exists(sid, verb)? {
                return Err(format!("{verb} : association absente après l'importation"));
            }
            Ok(())
        },
    );
    let _ = fs::remove_file(&staging);
    result.map_err(|e| format!("{}: {e}", backup.display()))
}

fn restore_folder_bindings() -> Result<(), String> {
    let sid = &init()?.sid;
    let errors: Vec<_> = RX_FOLDERS.iter().enumerate()
        .filter_map(|(i, verb)| restore_folder_binding(sid, verb, &rx_folders_bak(i)).err()).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

/// The module is there but does not do its job: the folder verbs no longer start rust-explorer (a Windows update, another file
/// manager, an older Oxyde). Read natively and cheaply; None = all good, or the module is not installed.
pub(crate) fn rx_problem() -> Option<String> {
    if !rx_dir().join(oxyde_common::contract::EXPLORER_EXE).is_file() {
        return None;
    }
    let sid = init().ok()?.sid.clone();
    let bad: Vec<&str> = RX_FOLDERS.iter().filter(|k| {
        let key = format!(r"{}\command", i18n::reg::for_user(k, &sid));
        !oxyde_common::reg::get_text(&key, "").is_some_and(|c| c.to_lowercase().contains("rust-explorer"))
    }).map(|k| k.rsplit('\\').nth(2).unwrap_or("")).collect();
    (!bad.is_empty()).then(|| format!("Les associations ne pointent plus vers l'explorateur Oxyde ({}).", bad.join(", ")))
}

const APP_PATH_EXPLORER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\explorer.exe";

pub(crate) fn rx_installed() -> bool {
    rx_dir().join(oxyde_common::contract::EXPLORER_EXE).is_file()
}

pub(crate) fn rx_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie de l'Explorateur", "Sauvegarde des associations de dossiers", "Association des dossiers et des lecteurs", "Réglage des services (InventorySvc, DoSvc, svchost)", "Garde des associations et Win+E", "Création du raccourci du menu Démarrer"]);
    with_payload(&[oxyde_common::contract::EXPLORER_EXE], |d| {
        progress::step("Copie de l'Explorateur");
        let _ = run("taskkill", &["/f", "/im", oxyde_common::contract::EXPLORER_EXE]); // an update: a running exe cannot be overwritten
        fs::create_dir_all(rx_dir()).map_err(|e| e.to_string())?;
        let fm = rx_dir().join(oxyde_common::contract::EXPLORER_EXE);
        put(&d.join(oxyde_common::contract::EXPLORER_EXE), &fm)?;
        // folders and drives opened by other programs, Win+R: rust-explorer. DelegateExecute is emptied on purpose:
        // while it is set, Windows ignores the command and uses Explorer's built-in handler.
        // Another file manager's verbs (Directory Opus, Total Commander) are exported first, once, and imported back on uninstall.
        progress::step("Sauvegarde des associations de dossiers");
        let sid = &init()?.sid;
        for (i, k) in RX_FOLDERS.iter().enumerate() {
            let bak = rx_folders_bak(i);
            let exists = bak.try_exists().map_err(|e| format!("{}: {e}", bak.display()))?;
            if exists || (folder_verb_exists(sid, k)? && !our_folder_binding(sid, k)?) {
                if !exists {
                    export_folder_binding(&i18n::reg::for_user(k, sid), &bak)?;
                }
                // Check the same format and scope that uninstall requires before replacing a binding.
                let bytes = fs::read(&bak).map_err(|e| format!("{}: {e}", bak.display()))?;
                let verb = k.strip_prefix("HKCU\\").expect("per-user folder binding");
                folder_backup::retarget(&bytes, sid, verb).map_err(|e| format!("{}: {e}", bak.display()))?;
            }
        }
        progress::step("Association des dossiers et des lecteurs");
        for k in RX_FOLDERS {
            let key = i18n::reg::for_user(k, sid);
            let c = format!(r"{key}\command");
            run("reg", &["add", &c, "/ve", "/t", "REG_SZ", "/d", &oxyde_common::contract::explorer_verb_command(&fm.to_string_lossy(), k), "/f"])?;
            run("reg", &["add", &c, "/v", "DelegateExecute", "/t", "REG_SZ", "/d", "", "/f"])?;
        }
        // « explorer » / « explorer.exe » typed in Win+R, Démarrer or a shortcut (a bare name, no path): the shell looks in App Paths first
        soft("« explorer.exe » tapé sans chemin ouvrira encore l'Explorateur Windows", run("reg", &["add", APP_PATH_EXPLORER, "/ve", "/t", "REG_SZ", "/d", &fm.display().to_string(), "/f"]));
        // the originals are saved the first time only (backup_and_set keeps the first copy), so an update changes nothing again
        progress::step("Réglage des services (InventorySvc, DoSvc, svchost)");
        apply_service_trim();
        // a Windows update can reset the folder verbs: at every sign-in rust-explorer checks them and puts them back (no admin needed, HKCU)
        progress::step("Garde des associations et Win+E");
        soft("la tâche de garde des associations n'a pas été créée : après une mise à jour de Windows, réactivez le module", if logon_task_args(GUARD_TASK, &fm, "--guard") { Ok(()) } else { Err("schtasks".to_string()) });
        let _ = run("schtasks", &["/run", "/tn", GUARD_TASK]);
        // the search lists Start Menu shortcuts only: without one rust-explorer has no entry there
        progress::step("Création du raccourci du menu Démarrer");
        // one entry only: « Oxyde Explorer » (the Fichiers module uses the same name)
        soft("le raccourci « Oxyde Explorer » du menu Démarrer n'a pas été créé", shortcut(&start_lnk("Oxyde Explorer"), &fm, ""));
        Ok(())
    })?;
    // sans index, la recherche de l'explorateur parcourt le dossier : plus lente, mais elle marche
    soft("l'index de recherche n'a pas été installé", crate::install::search::install());
    Ok(())
}

pub(crate) fn rx_uninstall() -> Result<(), String> {
    progress::plan(&["Rétablissement des services", "Rétablissement des associations de dossiers", "Arrêt de l'Explorateur", "Suppression des fichiers"]);
    if !rx_dir().join(oxyde_common::contract::EXPLORER_EXE).is_file() {
        return Ok(());
    }
    progress::step("Rétablissement des services");
    let service_restore = restore_service_trim();
    progress::step("Rétablissement des associations de dossiers");
    let _ = run("schtasks", &["/delete", "/tn", GUARD_TASK, "/f"]); // before the verbs go back: the guard would put ours again
    let folder_restore = restore_folder_bindings();
    progress::step("Arrêt de l'Explorateur");
    let _ = run("taskkill", &["/f", "/im", oxyde_common::contract::EXPLORER_EXE]);
    // Keep the executable and every export for a retry when the import failed.
    folder_restore?;
    // Complete the hand-off even if a service failed to return to its saved state.
    service_restore?;
    progress::step("Suppression des fichiers");
    if !crate::install::files_dir().join(crate::install::FILES_EXE).is_file() {
        let _ = fs::remove_file(start_lnk("Oxyde Explorer")); // the Fichiers module keeps its own
    }
    let _ = run("reg", &["delete", APP_PATH_EXPLORER, "/f"]);
    let _ = run("reg", &["delete", RX_STATE, "/f"]);
    let _ = fs::remove_dir_all(rx_dir());
    soft("l'index de recherche n'a pas été retiré", crate::install::search::uninstall_unless(crate::install::files_dir().join(crate::install::FILES_EXE).is_file()));
    Ok(())
}
