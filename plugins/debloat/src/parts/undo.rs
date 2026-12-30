//! Rétablir : journal, ancien format, hosts.
use super::*;

/// The left-margin marker of an undo line: eight columns.
pub(super) fn restored(ok: bool) -> &'static str {
    if ok { "restauré" } else { "ÉCHEC   " }
}

/// UEFI lock of VBS / memory integrity: Windows then ignores the registry values.
pub(super) fn vbs_locked() -> bool {
    reg::get_dword(VBS_KEY, "Locked") == Some(1) || reg::get_dword(HVCI_KEY, "Locked") == Some(1)
}

pub(super) fn powershell_confirms_absence((ok, output): (bool, String)) -> bool {
    ok && output.trim() == "absent"
}

pub(super) fn task_is_missing(path: &str, powershell: impl FnOnce(&str) -> (bool, String)) -> bool {
    let Some((folder, task)) = path.rsplit_once('\\') else { return false };
    if task.is_empty() {
        return false;
    }
    let folder = psq(if folder.is_empty() { r"\" } else { folder });
    let task = psq(task);
    // Ask for the exact task. Only file/path-not-found from the lookup proves absence.
    let script = format!(
        "$s=New-Object -ComObject Schedule.Service -ErrorAction Stop; $s.Connect(); \
         try {{ $null=$s.GetFolder({folder}).GetTask({task}) }} catch {{ \
             $e=$_.Exception; while ($null -ne $e) {{ \
                 if ($e.HResult -eq -2147024894 -or $e.HResult -eq -2147024893) {{ 'absent'; return }} \
                 $e=$e.InnerException \
             }}; throw \
         }}"
    );
    powershell_confirms_absence(powershell(&script))
}

pub(super) fn restore_defender_exclusion(kind: &str, value: &str, mut powershell: impl FnMut(&str) -> (bool, String)) -> bool {
    let value = psq(value);
    if powershell(&format!("Remove-MpPreference -ErrorAction Stop -Exclusion{kind} {value}")).0 {
        return true;
    }

    // A prior attempt can have removed it. A hidden or unverifiable list cannot prove absence.
    powershell_confirms_absence(powershell(&format!(
        "$p=Get-MpPreference -ErrorAction Stop; \
         if ($null -ne $p) {{ \
             $visibility = $p.PSObject.Properties['HideExclusionsFromLocalAdmins']; \
             if ($null -ne $visibility -and $null -ne $visibility.Value -and $visibility.Value -eq 0 \
                 -and $p.Exclusion{kind} -notcontains {value}) {{ 'absent' }} \
         }}"
    )))
}

/// One journal entry put back. Registry values and services: common::journal (every write read back).
pub(super) fn restore_entry(e: &Entry) -> Result<(), String> {
    if let Entry::SvcRun { name } = e {
        // never blocks the undo: the start mode is already back; say so when the service does not start
        if !svc::start(name) && start_mode(name).is_some() {
            println!("ATTENTION : le service {name} était en cours d'exécution avant et n'a pas pu être redémarré : démarrez-le à la main ou redémarrez le PC.");
        }
        return Ok(());
    }
    if let Some(r) = restore_basic(e) {
        return r;
    }
    match e {
        Entry::TaskOff { path } => {
            let enabled = run("schtasks.exe", &["/change", "/tn", path, "/enable"]).0 && task_enabled(path) == Some(true);
            (enabled || task_is_missing(path, ps)).then_some(()).ok_or_else(|| format!("{path} : la tâche n'a pas été réactivée"))
        }
        Entry::TaskNew { path } => (run("schtasks.exe", &["/delete", "/tn", path, "/f"]).0 || task_is_missing(path, ps)).then_some(()).ok_or_else(|| format!("{path} : la tâche n'a pas été supprimée")),
        Entry::Exclusion { process, value } => restore_defender_exclusion(if *process { "Process" } else { "Path" }, value, ps).then_some(()).ok_or_else(|| {
            format!(
                "Exclusion Defender {value} non supprimée : la protection contre les falsifications ou des exclusions masquées cachent la liste. Le journal est conservé ; supprimez-la à la main dans Sécurité Windows > Protection contre les virus et menaces > Exclusions, puis relancez --undo"
            )
        }),
        _ => unreachable!(),
    }
}

/// Le retour d'un groupe entier : une valeur que Windows se réserve ne se rétablira jamais d'ici, l'échec est dit mais ne bloque
/// pas à vie l'annulation du groupe (et donc la désactivation du module).
pub(super) fn tolerate_windows_only(e: &Entry, r: Result<(), String>) -> Result<(), String> {
    match (r, e) {
        (Err(m), Entry::Reg { key, name, .. }) if windows_only(key, name) => {
            println!("ATTENTION : {m} : Windows réserve cette valeur à ses propres programmes ; réglez les widgets dans Paramètres > Personnalisation > Barre des tâches.");
            Ok(())
        }
        (r, _) => r,
    }
}

/// An item of an older journal: a regular entry, or the removed hosts block.
#[derive(Debug, PartialEq)]
pub(super) enum Legacy {
    Entry(Entry),
    HostsBlock,
}

pub(super) fn known_regs() -> Vec<(&'static str, &'static str)> {
    regs().into_iter().chain(bg_regs()).chain(vbs_regs()).map(|(k, v, _, _)| (k, v)).chain(LEGACY_REGS.iter().copied()).collect()
}

/// One line of an older `undo*.txt`, strictly: the exact shape, and only items debloat itself ever wrote.
pub(super) fn parse_legacy_line(line: &str) -> Option<Legacy> {
    if line.contains('\0') {
        return None;
    }
    let fields: Vec<_> = line.split('|').collect();
    let entry = match fields.as_slice() {
        ["svc", name, mode] if services().iter().chain(&upd_services()).map(|(s, _)| *s).chain(LEGACY_SVCS.iter().copied()).any(|s| s.eq_ignore_ascii_case(name)) => Entry::Svc { name: name.to_string(), mode: mode.to_string() },
        ["reg", key, value, previous] if known_regs().iter().any(|(k, v)| k.eq_ignore_ascii_case(key) && v.eq_ignore_ascii_case(value)) => {
            let old = if *previous == "-" { None } else { Some(("REG_DWORD".to_string(), previous.parse::<u32>().ok()?.to_string())) };
            Entry::Reg { key: key.to_string(), name: value.to_string(), old }
        }
        ["task", name] if is_updater_task(name) => Entry::TaskOff { path: name.to_string() },
        ["newtask", name] if name.eq_ignore_ascii_case(WINGET_TASK) || name.eq_ignore_ascii_case(LEGACY_WINGET_TASK) => Entry::TaskNew { path: name.to_string() },
        ["mpx", "path", value] => Entry::Exclusion { process: false, value: value.to_string() },
        ["mpx", "proc", value] => Entry::Exclusion { process: true, value: value.to_string() },
        ["hosts", "block"] => return Some(Legacy::HostsBlock),
        _ => return None,
    };
    entry.line().is_some().then_some(Legacy::Entry(entry))
}

/// Every item, oldest first; Err = the one-based number of the first invalid line (nothing must then be replayed).
pub(super) fn parse_legacy(text: &str) -> Result<Vec<Legacy>, usize> {
    let items = text.lines().enumerate().map(|(i, l)| parse_legacy_line(l).ok_or(i + 1)).collect::<Result<Vec<_>, _>>()?;
    // the writer terminated each record before its change: a torn final record can still look valid
    if !text.is_empty() && !text.ends_with('\n') {
        return Err(items.len());
    }
    Ok(items)
}

pub(super) const HOSTS_BEGIN: &str = "# >>> Oxyde DNS block >>>";
pub(super) const HOSTS_END: &str = "# <<< Oxyde DNS block <<<";

/// The hosts text without the block of the removed `dns` group (and without the empty line put before it).
pub(super) fn strip_block(text: &str) -> String {
    let (Some(a), Some(b)) = (text.find(HOSTS_BEGIN), text.find(HOSTS_END)) else { return text.to_string() };
    if b < a {
        return text.to_string();
    }
    let mut end = b + HOSTS_END.len();
    let rest = &text[end..];
    end += if rest.starts_with("\r\n") { 2 } else { rest.starts_with('\n') as usize };
    let head = text[..a].trim_end_matches(['\r', '\n']);
    let tail = &text[end..];
    if head.is_empty() { tail.to_string() } else { format!("{head}\r\n{tail}") }
}

/// Removes the old block from hosts: a temporary file next to it, then a rename (never a half-written hosts).
pub(super) fn restore_hosts() -> Result<(), String> {
    let path = hosts_path();
    let text = fs::read_to_string(&path).map_err(|e| format!("{}: {e}", path.display()))?;
    if text.contains(HOSTS_BEGIN) {
        let tmp = path.with_file_name("hosts.oxyde-tmp");
        fs::write(&tmp, strip_block(&text)).and_then(|_| fs::rename(&tmp, &path)).map_err(|e| {
            let _ = fs::remove_file(&tmp);
            format!("{}: {e}", path.display())
        })?;
        let _ = run("ipconfig.exe", &["/flushdns"]);
    }
    let after = fs::read_to_string(&path).map_err(|e| e.to_string())?;
    (!after.contains(HOSTS_BEGIN)).then_some(()).ok_or_else(|| "bloc hosts non supprimé".to_string())
}

/// Plays an older `undo*.txt` back (newest first) and deletes it when everything was restored. Ok(false) = no such file.
pub(super) fn undo_legacy(path: &Path, read: io::Result<String>, mut restore: impl FnMut(&Legacy) -> Result<(), String>) -> Result<bool, String> {
    let text = match read {
        Ok(t) => t,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(e) => return Err(format!("Impossible de lire le fichier d'annulation {} : {e}", path.display())),
    };
    let items = parse_legacy(&text).map_err(|line| format!("Ligne {line} non valide dans le fichier d'annulation {} ; le fichier a été conservé", path.display()))?;
    println!("Annulation de l'ancien journal {}", path.display());
    let mut failed = 0;
    for item in items.iter().rev() {
        let r = restore(item);
        failed += r.is_err() as u32;
        let what = match item {
            Legacy::Entry(e) => e.line().unwrap_or_default(),
            Legacy::HostsBlock => "hosts|block".into(),
        };
        println!("{}  {what}{}", restored(r.is_ok()), r.err().map(|m| format!(": {m}")).unwrap_or_default());
    }
    if failed > 0 {
        return Err(format!("{failed} élément(s) non restauré(s) ; le fichier d'annulation est conservé dans {}", path.display()));
    }
    fs::remove_file(path).map_err(|e| e.to_string())?;
    Ok(true)
}

pub(super) fn undo(g: Group) -> Result<(), String> {
    let mut did = false;
    let mut errors = vec![];
    if let Some(name) = g.journal() {
        let j = Journal::open(&name)?;
        if j.exists() {
            did = true;
            let played = j.replay(|e| {
                let r = tolerate_windows_only(e, restore_entry(e));
                println!("{}  {}{}", restored(r.is_ok()), e.line().unwrap_or_default(), r.as_ref().err().map(|m| format!(": {m}")).unwrap_or_default());
                r
            });
            match played {
                Ok(failed) if !failed.is_empty() => errors.push(format!("{} élément(s) non restauré(s) ; le journal est conservé dans {}", failed.len(), j.path().display())),
                Ok(_) => {}
                Err(e) => errors.push(e),
            }
        }
    }
    let old = g.legacy_file();
    match undo_legacy(&old, fs::read_to_string(&old), |item| match item {
        Legacy::Entry(e) => restore_entry(e),
        Legacy::HostsBlock => restore_hosts(),
    }) {
        Ok(found) => did |= found,
        Err(e) => errors.push(e),
    }
    if !errors.is_empty() {
        return Err(errors.join("\n"));
    }
    if !did {
        println!("rien à annuler (aucun journal)");
        return Ok(());
    }
    println!("\nRestauré.");
    if g == Group::Vbs && vbs_locked() {
        println!("ATTENTION : les valeurs sont rétablies, mais VBS / l'intégrité de la mémoire est verrouillé dans l'UEFI : Windows peut le garder activé quoi que dise le registre. Déverrouillez-le dans le micrologiciel.");
    }
    Ok(())
}
