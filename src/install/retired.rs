//! Retrait des modules abandonnés (Explorateur, Fichiers et leur index de recherche) : sur un PC où ils étaient activés, la
//! mise à jour rend à Windows ce qu'ils avaient changé. Tout vient des sauvegardes faites à leur installation.
use oxyde_common::guard::LockExt;
use crate::*;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD,
    RegCloseKey, RegFlushKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

mod dword_snapshot;
mod folder_backup;
mod taskmgr;
pub(crate) use taskmgr::tm_dir;
mod service_control;
mod service_state;
use dword_snapshot::{Dword, restore};
use service_control::{change_start, ensure_state, is_stopped};
use service_state::{ServiceState, restore_start_and_state};

const RX_EXE: &str = "rust-explorer.exe";
const FILES_EXE: &str = "rs-files.exe";
const RX_STATE: &str = r"HKLM\SOFTWARE\oxyde\rust-explorer";
const GUARD_TASK: &str = "oxyde-explorer-guard";
const APP_PATH_EXPLORER: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\App Paths\explorer.exe";
/// Les verbes par utilisateur pris par le module : l'ordre numérote les sauvegardes `folders-<i>.reg`.
const RX_FOLDERS: [&str; 4] = [
    r"HKCU\Software\Classes\Directory\shell\open",
    r"HKCU\Software\Classes\Folder\shell\open",
    r"HKCU\Software\Classes\Drive\shell\open",
    r"HKCU\Software\Classes\CLSID\{52205fd8-5dfb-447d-801a-d0b52f2e83e1}\shell\opennewwindow",
];
const RX_SVCS: [&str; 5] = ["PcaSvc", "InventorySvc", "lfsvc", "cbdhsvc", "DoSvc"];
const SPLIT_KEY: &str = r"HKLM\SYSTEM\CurrentControlSet\Control";
const SPLIT_VALUE: &str = "SvcHostSplitThresholdInKB";

pub(crate) fn rx_dir() -> PathBuf {
    program_files().join("rust-explorer")
}

pub(crate) fn files_dir() -> PathBuf {
    program_files().join("oxyde-files")
}

pub(crate) fn search_dir() -> PathBuf {
    program_files().join("rs-search")
}

fn rx_present() -> bool {
    rx_dir().join(RX_EXE).is_file()
}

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

fn restore_service_trim() -> Result<(), String> {
    let mut restored = false;
    let mut errors = Vec::new();
    for result in RX_SVCS.into_iter().map(restore_service_setting)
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
    if !restored {
        WARN.lock_safe().push("aucun réglage de service n'a été sauvegardé ; les valeurs actuelles ont été conservées".into());
    }
    Ok(())
}

/// In our Program Files folder (admin-only): a .reg a user could plant would be imported by the elevated uninstall.
fn rx_folders_bak(i: usize) -> PathBuf {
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

/// Qui tient un verbe de dossier aujourd'hui.
#[derive(Debug, PartialEq)]
enum Owner {
    Nobody,
    Ours,
    /// Un autre programme l'a pris depuis (autre gestionnaire de fichiers) : on n'y touche pas.
    Other,
}

fn owner(command: &folder_backup::RegistryString, delegate: &folder_backup::RegistryString, exe: &str) -> Owner {
    use folder_backup::RegistryString;
    if !delegate.allows_direct_command() {
        return Owner::Other;
    }
    match command {
        RegistryString::Absent => Owner::Nobody,
        RegistryString::Text(c) if c.is_empty() => Owner::Nobody,
        RegistryString::Text(c) if folder_backup::uses_executable(c, exe) => Owner::Ours,
        _ => Owner::Other,
    }
}

fn folder_owner(sid: &str, verb: &str) -> Result<Owner, String> {
    let subkey = format!(r"{}\command", folder_subkey(sid, verb));
    let exe = rx_dir().join(RX_EXE);
    Ok(owner(&folder_string(&subkey, "")?, &folder_string(&subkey, "DelegateExecute")?, &exe.to_string_lossy()))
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

fn restore_folder_binding(sid: &str, verb: &str, backup: &Path) -> Result<(), String> {
    let owner = folder_owner(sid, verb)?;
    if owner == Owner::Other {
        return Ok(());
    }
    let source = match fs::read(backup) {
        Ok(source) => source,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Older installs had no export when the verb originally did not exist.
            // With no snapshot, only remove a binding that still points to our executable.
            return if owner == Owner::Ours { clear_folder_binding(sid, verb) } else { Ok(()) };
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

/// taskkill rend la main avant que Windows (ou un antivirus) ait libéré l'exécutable : quelques essais, comme `put`.
pub(crate) fn remove_dir(dir: &Path) -> Result<(), String> {
    let mut r = fs::remove_dir_all(dir);
    for _ in 0..30 {
        if r.is_ok() || !dir.exists() {
            return Ok(());
        }
        thread::sleep(std::time::Duration::from_millis(200));
        r = fs::remove_dir_all(dir);
    }
    r.map_err(|e| format!("{}: {e}", dir.display()))
}

fn retire_explorer() -> Result<(), String> {
    if !rx_present() {
        return Ok(());
    }
    // avant tout : la gardienne remettrait les verbes et reprendrait les fenêtres de l'Explorateur
    let _ = run("schtasks", &["/delete", "/tn", GUARD_TASK, "/f"]);
    let _ = run("taskkill", &["/f", "/im", RX_EXE]);
    let services = restore_service_trim();
    let folders = restore_folder_bindings();
    // l'exécutable et les sauvegardes restent pour un nouvel essai si l'importation a échoué
    folders?;
    services?;
    let ours = reg_str(APP_PATH_EXPLORER, "").is_some_and(|c| c.eq_ignore_ascii_case(&rx_dir().join(RX_EXE).to_string_lossy()));
    if ours {
        soft("« explorer.exe » tapé sans chemin pointe encore vers l'ancien explorateur", run("reg", &["delete", APP_PATH_EXPLORER, "/f"]));
    }
    let _ = run("reg", &["delete", RX_STATE, "/f"]);
    remove_dir(&rx_dir())
}

fn retire_files() -> Result<(), String> {
    if !files_dir().is_dir() {
        return Ok(());
    }
    let _ = run("taskkill", &["/f", "/im", FILES_EXE]);
    remove_dir(&files_dir())
}

/// Les tâches `rs-search*` (une par disque), le programme et les index gardés dans le profil SYSTEM.
fn retire_search() -> Result<(), String> {
    if !search_dir().is_dir() {
        return Ok(());
    }
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", "$ErrorActionPreference='Stop'; Get-ScheduledTask | Where-Object TaskName -like 'rs-search*' | ForEach-Object { Stop-ScheduledTask -InputObject $_; Unregister-ScheduledTask -InputObject $_ -Confirm:$false }; Start-Sleep 1"])?;
    let root = env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    let _ = fs::remove_dir_all(Path::new(&root).join(r"System32\config\systemprofile\AppData\Local\rs-search"));
    remove_dir(&search_dir())
}

/// Y a-t-il encore un module abandonné sur ce PC ?
pub(crate) fn retired_present() -> bool {
    rx_present() || files_dir().is_dir() || search_dir().is_dir() || taskmgr::present()
}

/// Ne fait rien quand rien n'est là ; après un échec, ce qui reste est retenté à l'appel suivant.
pub(crate) fn retire_modules() -> Result<(), String> {
    if !retired_present() {
        return Ok(());
    }
    init()?;
    let errors: Vec<String> = [taskmgr::retire(), retire_explorer(), retire_files(), retire_search()].into_iter().filter_map(Result::err).collect();
    if !rx_present() && !files_dir().is_dir() {
        let _ = fs::remove_file(start_lnk("Oxyde Explorer"));
        if let Some(d) = oxyde_common::paths::local_appdata(r"Oxyde\vignettes") {
            let _ = fs::remove_dir_all(d);
        }
    }
    log(&format!("retrait des modules abandonnés : {}", if errors.is_empty() { "ok".into() } else { errors.join(" ; ") }));
    if errors.is_empty() { Ok(()) } else { Err(errors.join(" ; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use folder_backup::RegistryString::{Absent, OtherType, Text};

    #[test]
    fn folder_backups_keep_the_numbers_they_were_saved_under() {
        let keys: Vec<&str> = RX_FOLDERS.iter().map(|v| v.rsplit('\\').nth(2).unwrap()).collect();
        assert_eq!(keys, ["Directory", "Folder", "Drive", "{52205fd8-5dfb-447d-801a-d0b52f2e83e1}"]);
    }

    #[test]
    fn a_folder_verb_taken_by_another_program_is_left_alone() {
        let exe = r"C:\Program Files\rust-explorer\rust-explorer.exe";
        let ours = Text(format!("\"{exe}\" \"%1\""));
        assert_eq!(owner(&ours, &Absent, exe), Owner::Ours);
        assert_eq!(owner(&ours, &Text(String::new()), exe), Owner::Ours);
        assert_eq!(owner(&Absent, &Absent, exe), Owner::Nobody);
        assert_eq!(owner(&Text(r#""C:\x\rustyfiles.exe" "%1""#.into()), &Absent, exe), Owner::Other);
        assert_eq!(owner(&ours, &Text("{3a1dc30d-1e33-4c77-8118-b6c6e6b71e2b}".into()), exe), Owner::Other);
        assert_eq!(owner(&OtherType, &Absent, exe), Owner::Other);
    }
}
