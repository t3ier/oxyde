//! Install logic, shared by the window and the command line so both do exactly the same thing:
//! process/registry helpers, the embedded payload, and one file per plugin with its install/uninstall pair.
use oxyde_common::guard::LockExt;
use crate::*;
mod home;
mod photos;
mod photos_keys;
mod running;
pub(crate) mod progress;
mod retired;
mod session;
mod swap;
mod tools;
pub(crate) mod update;
pub(crate) use {running::*, retired::*, home::*, photos::*, session::*, tools::*};

pub(crate) fn out(prog: &str, args: &[&str]) -> Result<String, String> {
    out_within(prog, args, std::time::Duration::from_secs(180))
}

/// Comme `out`, pour ce qui peut durer (téléchargement, nettoyage) : l'outil est arrêté après `limit`.
pub(crate) fn out_within(prog: &str, args: &[&str], limit: std::time::Duration) -> Result<String, String> {
    // reg.exe: HKCU means the signed-in user's, not the elevated account's (see session.rs)
    let owned: Vec<String> = if prog == "reg" { i18n::reg::user_args(args) } else { args.iter().map(|a| a.to_string()).collect() };
    let refs: Vec<&str> = owned.iter().map(String::as_str).collect();
    let o = oxyde_common::exec::run_hidden_timeout(prog, &refs, limit).map_err(|e| format!("{prog}: {e}"))?;
    if o.status.success() {
        Ok(String::from_utf8_lossy(&o.stdout).into_owned())
    } else {
        Err(format!("{prog} {}: {}{}", owned.join(" "), String::from_utf8_lossy(&o.stdout).trim(), String::from_utf8_lossy(&o.stderr).trim()))
    }
}

/// Un programme de ce nom tourne-t-il ? (pour le relancer après sa mise à jour)
pub(crate) fn is_running(exe: &str) -> bool {
    !oxyde_common::proc::pids(exe).is_empty()
}

pub(crate) fn run(prog: &str, args: &[&str]) -> Result<(), String> {
    out(prog, args).map(|_| ())
}

// Non-fatal failures of one install: shown as a count in the status line, spelled out in install.log.
pub(crate) static WARN: Mutex<Vec<String>> = Mutex::new(Vec::new());

pub(crate) fn soft(what: &str, r: Result<(), String>) {
    if let Err(e) = r {
        WARN.lock_safe().push(format!("{what}: {e}"));
    }
}

pub(crate) fn program_data() -> PathBuf {
    PathBuf::from(env::var("ProgramData").unwrap_or_else(|_| r"C:\ProgramData".into()))
}

/// Le nom d'une application dans Windows : « Oxyde Snap » ; la recherche « oxyde » les trouve toutes.
pub(crate) fn windows_name(label: &str) -> String {
    if label == "Oxyde" { label.into() } else { format!("Oxyde {label}") }
}

/// Le raccourci de l'application `label`, dans le dossier « Oxyde » du menu Démarrer. La recherche de Windows ne trouve que ces raccourcis.
pub(crate) fn start_lnk(label: &str) -> PathBuf {
    flat_lnk("Oxyde").with_extension("").join(format!("{}.lnk", windows_name(label)))
}

/// Un raccourci posé directement dans le menu Démarrer, comme avant la 0.9.81.
pub(crate) fn flat_lnk(name: &str) -> PathBuf {
    program_data().join(format!(r"Microsoft\Windows\Start Menu\Programs\{name}.lnk"))
}

/// Retire le raccourci de `label`, puis le dossier « Oxyde » s'il ne contient plus rien.
pub(crate) fn remove_shortcut(label: &str) {
    let lnk = start_lnk(label);
    let _ = fs::remove_file(&lnk);
    if let Some(d) = lnk.parent() {
        let _ = fs::remove_dir(d);
    }
}

/// Les anciens raccourcis, hors du dossier « Oxyde » : (application, ancien nom). Retirés quand le nouveau est créé, et à la désinstallation.
const OLD_LNK: [(&str, &str); 12] = [
    ("Oxyde", "Oxyde"),
    ("Snap", "Snap"),
    ("Blueprint", "Blueprint"),
    ("DocForge", "DocForge"),
    ("Pilot", "Pilot"),
    ("Pixel", "Pixel"),
    ("Snap", "Capture d'écran"),
    ("Blueprint", "Diagrammes"),
    ("DocForge", "Documents techniques"),
    ("Pilot", "Gestion de projets"),
    ("Pixel", "Oxyde Photos"),
    ("Pixel", "Oxyde Pixel"),
];

/// Un `.lnk` contient le chemin de sa cible, en ANSI ou en UTF-16 : suffit pour ne pas retirer le raccourci d'un autre programme.
fn lnk_targets(lnk: &[u8], exe: &str) -> bool {
    let low: Vec<u8> = lnk.to_ascii_lowercase();
    let ansi = exe.to_ascii_lowercase().into_bytes();
    let utf16: Vec<u8> = ansi.iter().flat_map(|&b| [b, 0]).collect();
    low.windows(ansi.len()).any(|w| w == ansi) || low.windows(utf16.len()).any(|w| w == utf16)
}

/// Retire les raccourcis que `name` a portés avant, s'ils visent bien `exe`.
pub(crate) fn remove_old_shortcuts(name: &str, exe: &str) {
    for (_, old) in OLD_LNK.iter().filter(|(now, _)| *now == name) {
        let lnk = flat_lnk(old);
        if fs::read(&lnk).is_ok_and(|b| lnk_targets(&b, exe)) {
            let _ = fs::remove_file(lnk);
        }
    }
}

/// Le script PowerShell du raccourci. Dossier de travail : celui de l'utilisateur, car un programme ouvert depuis l'application en hérite
/// et empêcherait de supprimer un dossier de Program Files. Sans « Stop », une propriété refusée laisserait un raccourci faux et un code de retour 0. Une apostrophe dans un chemin (« Capture d'écran ») se double, sinon la chaîne se ferme trop tôt.
fn shortcut_script(lnk: &Path, target: &Path, description: &str) -> String {
    let q = |s: &str| s.replace('\'', "''");
    let exe = q(&target.display().to_string());
    format!("$ErrorActionPreference='Stop'; $s=(New-Object -ComObject WScript.Shell).CreateShortcut('{}'); $s.TargetPath='{exe}'; $s.Arguments=''; $s.WorkingDirectory='%USERPROFILE%'; $s.IconLocation='{exe},0'; $s.Description='{}'; $s.Save()", q(&lnk.display().to_string()), q(description))
}

/// Crée (ou refait) le raccourci « name » du menu Démarrer, vérifie qu'il existe, puis retire ses anciens noms.
pub(crate) fn shortcut(name: &str, target: &Path) -> Result<(), String> {
    let lnk = start_lnk(name);
    if let Some(d) = lnk.parent() {
        fs::create_dir_all(d).map_err(|e| format!("{} : {e}", d.display()))?;
    }
    let description = PLUGINS.iter().find(|p| p.label == name).map_or("Réglages de Windows et applications Oxyde.", |p| p.desc);
    run("powershell", &["-NoProfile", "-NonInteractive", "-Command", &shortcut_script(&lnk, target, description)])?;
    if !fs::read(&lnk).is_ok_and(|b| lnk_targets(&b, &target.file_name().unwrap_or_default().to_string_lossy())) {
        return Err(format!("{} : absent ou incorrect après sa création", lnk.display()));
    }
    remove_old_shortcuts(name, &target.file_name().unwrap_or_default().to_string_lossy());
    Ok(())
}

pub(crate) fn log(s: &str) {
    let d = program_data().join("oxyde");
    let _ = fs::create_dir_all(&d);
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(d.join("install.log")) {
        let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
        let _ = writeln!(f, "[{t}] {s}"); // shortcut: unix seconds, no date formatting; upgrade if the log gets read by humans a lot
    }
}

/// Copies over an exe that was just killed: taskkill returns before Windows (or an antivirus scan) releases the file, so retry ~6 s.
/// Par un fichier voisin puis un renommage : un disque plein ne laisse pas un exe tronqué à la place de celui qui marchait.
pub(crate) fn put(src: &Path, dst: &Path) -> Result<(), String> {
    let stage = PathBuf::from(format!("{}.new", dst.display()));
    let copy = || fs::copy(src, &stage).and_then(|_| fs::rename(&stage, dst));
    let mut r = copy();
    for _ in 0..30 {
        if !matches!(&r, Err(e) if e.raw_os_error() == Some(32) || e.raw_os_error() == Some(5)) {
            break;
        }
        thread::sleep(std::time::Duration::from_millis(200));
        r = copy();
    }
    if r.is_err() {
        let _ = fs::remove_file(&stage);
    }
    r.map_err(|e| format!("{}: {e}", dst.display()))
}

/// A REG_SZ (or any string-like) value as text.
pub(crate) fn reg_str(key: &str, name: &str) -> Option<String> {
    i18n::reg::get_text(&i18n::reg::user_path(key), name)
}

include!(concat!(env!("OUT_DIR"), "/payload.rs")); // PAYLOAD: the exes listed in payload.txt, embedded by build.rs

/// Update without rebuilding the launcher: an exe in `payload\` next to this one wins over the embedded copy, but only where
/// the folder is trusted (see `payload_dirs`).
pub(crate) fn disk_payload() -> Option<PathBuf> {
    let exe = env::current_exe().ok()?;
    payload_dirs(exe.parent()?, &program_files()).into_iter().find(|p| p.is_dir())
}

/// Unpacks the `need`ed bundled plugins, runs `f` on them, deletes them. The folder is under Program Files (admin-only writable),
/// not %TEMP%: a user-level process must not be able to swap an exe that is about to be installed as a SYSTEM task.
pub(crate) fn with_payload<T>(need: &[&str], f: impl FnOnce(&Path) -> Result<T, String>) -> Result<T, String> {
    progress::step("Extraction des fichiers");
    let d = program_files().join(format!("oxyde-tmp-{}", std::process::id()));
    fs::create_dir_all(&d).map_err(|e| format!("{}: {e}", d.display()))?;
    let disk = disk_payload();
    let unpack = |n: &&str| -> Result<(), String> {
        let bytes = PAYLOAD.iter().find(|(m, _)| m == n).ok_or(format!("{n} est absent de la compilation"))?.1;
        match disk.as_ref().map(|p| p.join(n)).filter(|p| p.is_file()) {
            Some(src) => {
                log(&format!("{n} : depuis {}", src.display()));
                fs::copy(src, d.join(n)).map(|_| ())
            }
            None => fs::write(d.join(n), bytes),
        }
        .map_err(|e| format!("décompression de {n} : {e}"))
    };
    let r = need.iter().try_for_each(unpack).and_then(|_| f(&d));
    let _ = fs::remove_dir_all(&d);
    r
}

pub(crate) fn program_files() -> PathBuf {
    PathBuf::from(env::var("ProgramFiles").unwrap_or(r"C:\Program Files".into()))
}

// shortcut: Windows makes at most one restore point per 24 h and it needs System Protection on; failures are ignored.
pub(crate) fn checkpoint() -> Result<(), String> {
    // une synchronisation de modules enchaîne plusieurs installations : un seul point par série (Windows en refuse un 2e de toute façon),
    // sans relancer PowerShell à chaque module
    static LAST: Mutex<Option<std::time::Instant>> = Mutex::new(None);
    if LAST.lock_safe().is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(1800)) {
        return Ok(());
    }
    *LAST.lock_safe() = Some(std::time::Instant::now());
    // a stuck System Restore must not hold the whole install (#331); powershell is left to finish on its own
    let (tx, rx) = std::sync::mpsc::channel();
    let _ = oxyde_common::guard::spawn("oxyde", "mod#1", move || tx.send(run("powershell", &["-NoProfile", "-Command", "Checkpoint-Computer -Description 'Plugin Launcher' -RestorePointType MODIFY_SETTINGS"])));
    rx.recv_timeout(std::time::Duration::from_secs(120)).unwrap_or_else(|_| Err("Checkpoint-Computer : plus de 120 s".into()))
}

/// Avant un réglage de Windows seulement (pas à l'installation ou au retrait d'une application) ; un échec n'arrête rien.
pub(crate) fn restore_point() {
    soft("le point de restauration n'a pas été créé", checkpoint());
}

// Shared by the window and the command line, so both do exactly the same thing.
pub(crate) fn install_plugin(i: usize) -> Result<String, String> {
    let p = &PLUGINS[i];
    let (inst, uninst) = p.actions.ok_or("l'installation n'est pas disponible")?;
    let was = (p.installed)(); // already installed = an update: a failure must not remove the working copy
    progress::begin(i, true);
    progress::plan(&["Identification du compte de l'utilisateur"]);
    progress::step("Identification du compte de l'utilisateur");
    if let Err(e) = init() {
        log(&format!("{} : ERREUR {e}", p.name)); // before anything is written: no user, no install
        progress::end(Err(&e));
        return Err(e);
    }
    WARN.lock_safe().clear();
    let r = inst();
    if let Err(e) = r {
        log(&format!("{} : ERREUR {e}", p.name));
        if was {
            progress::end(Err(&e));
            return Err(e);
        }
        progress::step("Retour arrière automatique");
        let rollback = match uninst() {
            Ok(()) => "retour arrière automatique terminé".to_string(),
            Err(u) => format!("échec du retour arrière automatique : {u}"),
        };
        log(&format!("{}: {rollback}", p.name));
        let e = format!("{e} ({rollback})");
        progress::end(Err(&e));
        return Err(e);
    }
    progress::end(Ok(()));
    let w = WARN.lock_safe().clone();
    log(&format!("{}: {} {}", p.name, if was { "mis à jour" } else { "installé" }, w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { format!(" Avertissements : {} (voir %ProgramData%\\oxyde\\install.log).", w.len()) };
    Ok(format!("{} {}.{note}", p.name, if was { "mis à jour" } else { "installé" }))
}

pub(crate) fn uninstall_plugin(i: usize) -> Result<String, String> {
    let p = &PLUGINS[i];
    let (_, uninst) = p.actions.ok_or("la désinstallation n'est pas disponible")?;
    WARN.lock_safe().clear();
    progress::begin(i, false);
    progress::plan(&["Identification du compte de l'utilisateur"]);
    progress::step("Identification du compte de l'utilisateur");
    init_soft();
    if let Err(e) = uninst() {
        log(&format!("{} : ERREUR de désinstallation {e}", p.name));
        progress::end(Err(&e));
        return Err(e);
    }
    progress::end(Ok(()));
    let w = WARN.lock_safe().clone(); // Oxyde itself stays installed even with every module off
    log(&format!("{}: {} {}", p.name, "supprimé", w.join(" | ")));
    let note = if w.is_empty() { String::new() } else { format!(" Avertissements : {} (voir %ProgramData%\\oxyde\\install.log).", w.len()) };
    Ok(format!("{} supprimé.{note}", p.name))
}

pub(crate) fn rollback() -> Result<String, String> {
    WARN.lock_safe().clear();
    init_soft();
    // reverse install order
    let todo: Vec<usize> = (0..PLUGINS.len()).rev().filter(|&i| (PLUGINS[i].installed)() && PLUGINS[i].actions.is_some()).collect();
    let mut rows: Vec<(usize, bool)> = todo.iter().map(|&i| (i, false)).collect();
    rows.push((SELF_ROW, false));
    progress::queue(&rows);
    let mut errs = Vec::new();
    if let Err(e) = retire_modules() {
        errs.push(format!("modules abandonnés : {e}"));
    }
    for i in todo {
        progress::begin(i, false);
        progress::plan(&["Identification du compte de l'utilisateur"]);
        progress::step("Identification du compte de l'utilisateur");
        let r = PLUGINS[i].actions.map_or(Ok(()), |a| a.1());
        progress::end(r.as_ref().map(|_| ()).map_err(|e| e.as_str()));
        if let Err(e) = r {
            errs.push(format!("{}: {e}", PLUGINS[i].name));
        }
    }
    if remove_self_allowed(&errs) {
        remove_self(); // nothing left: the uninstall entry, the Start Menu shortcut and the installed copy go too
    }
    let warnings = WARN.lock_safe().join(" | ");
    let note = if warnings.is_empty() { "" } else {
        log(&format!("rollback: {warnings}"));
        " Voir les avertissements dans %ProgramData%\\oxyde\\install.log."
    };
    if errs.is_empty() {
        Ok(format!("Tous les plugins ont été supprimés.{note}"))
    } else {
        Err(format!("{} Oxyde et ses journaux sont conservés : corrigez, puis relancez.{note}", errs.join("; ")))
    }
}

#[cfg(test)]
mod shortcut_tests {
    use super::*;

    #[test]
    fn an_apostrophe_in_the_name_does_not_close_the_string() {
        let s = shortcut_script(Path::new(r"C:\Menu\Capture d'écran.lnk"), Path::new(r"C:\Program Files\capture\capture.exe"), "");
        assert!(s.contains("Capture d''écran.lnk'"), "{s}");
    }

    #[test]
    fn a_shortcut_has_its_folder_its_icon_and_stops_at_the_first_error() {
        let s = shortcut_script(Path::new(r"C:\Menu\Snap.lnk"), Path::new(r"C:\Program Files\capture\capture.exe"), "Capture d'écran.");
        for part in ["$ErrorActionPreference='Stop'", r"$s.WorkingDirectory='%USERPROFILE%'", r"$s.IconLocation='C:\Program Files\capture\capture.exe,0'", "$s.Description='Capture d''écran.'", "$s.Arguments=''"] {
            assert!(s.contains(part), "{part} : {s}");
        }
    }

    #[test]
    fn old_names_are_removed_only_when_they_point_to_our_program() {
        let utf16: Vec<u8> = r"C:\Program Files\oxyde-photos\Oxyde-Photos.exe".encode_utf16().flat_map(u16::to_le_bytes).collect();
        assert!(lnk_targets(&utf16, "oxyde-photos.exe"));
        assert!(lnk_targets(br"xxC:\Program Files\oxyde-photos\oxyde-photos.exe", "oxyde-photos.exe"));
        assert!(!lnk_targets(br"C:\Autre\diagrammes-pro.exe", "diagrammes.exe"));
        assert!(!lnk_targets(b"", "diagrammes.exe"));
        for (now, old) in OLD_LNK {
            assert!(now == "Oxyde" || PLUGINS.iter().any(|p| !p.module && p.label == now), "{now}");
            assert!(PLUGINS.iter().all(|p| start_lnk(p.label) != flat_lnk(old)) && start_lnk("Oxyde") != flat_lnk(old), "{old} est encore un raccourci en service");
        }
    }

    #[test]
    fn every_application_is_named_after_oxyde_in_one_start_menu_folder() {
        assert!(start_lnk("Snap").ends_with(r"Programs\Oxyde\Oxyde Snap.lnk"));
        assert!(start_lnk("Oxyde").ends_with(r"Programs\Oxyde\Oxyde.lnk"));
        for p in PLUGINS.iter().filter(|p| !p.module) {
            assert!(OLD_LNK.contains(&(p.label, p.label)), "l'ancien raccourci « {} » resterait à côté du nouveau", p.label);
        }
    }

    #[test]
    fn a_failed_copy_keeps_the_working_program() {
        let d = env::temp_dir().join(format!("oxyde-put-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (new, dst) = (d.join("nouveau"), d.join("a.exe"));
        fs::write(&dst, "ancien").unwrap();
        assert!(put(&new, &dst).is_err(), "source absente");
        assert_eq!(fs::read_to_string(&dst).unwrap(), "ancien");
        fs::write(&new, "neuf").unwrap();
        put(&new, &dst).unwrap();
        assert_eq!(fs::read_to_string(&dst).unwrap(), "neuf");
        assert!(!d.join("a.exe.new").exists());
        fs::remove_dir_all(&d).unwrap();
    }
}
