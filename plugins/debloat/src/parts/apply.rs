//! Appliquer un groupe, avec journal.
use super::*;

pub(super) fn plan(g: Group, winget: bool) {
    println!("Simulation : rien n'est modifié. Ajoutez --apply (administrateur) pour appliquer, --undo pour annuler.\n");
    if matches!(g, Group::Defender | Group::Vbs) {
        println!("{SECURITY_WARNING}\n");
    }
    let (svcs, regs) = (g.svcs(), g.regs_of());
    for (name, why) in svcs {
        match start_mode(name) {
            None => println!("  service {name:<18} absent"),
            Some("disabled") => println!("  service {name:<18} déjà désactivé"),
            Some(m) => println!("  service {name:<18} {m} -> désactivé   ({why})"),
        }
    }
    for (key, value, data, why) in regs {
        let state = match reg_val(key, value) {
            Val::Dword(d) if d == data => "déjà défini".to_string(),
            Val::Dword(d) => format!("{d} -> {data}"),
            Val::Missing => format!("(none) -> {data}"),
            Val::Other => "pas un DWORD, laissé tel quel".to_string(),
        };
        println!("  stratégie {value:<34} {state}   ({why})");
    }
    match g {
        Group::Updaters => {
            for t in updater_tasks() {
                println!("  tâche   {t}   -> désactivée");
            }
            if !winget {
                println!("  tâche   {WINGET_TASK}   non créée (facultatif : ajoutez --with-winget)");
            } else if has_winget() {
                println!("  tâche   {WINGET_TASK}   winget upgrade --all hebdomadaire (niveau le plus élevé)");
            } else {
                println!("  tâche   {WINGET_TASK}   ignorée : winget n'est pas installé");
            }
        }
        Group::Tasks => {
            for t in telemetry_tasks() {
                println!("  tâche   {t}   -> désactivée");
            }
        }
        Group::Defender => {
            for p in defender_paths() {
                println!("  exclusion {p}");
            }
            for p in def_procs() {
                println!("  exclusion du processus {p}");
            }
        }
        Group::Vbs if vbs_locked() => println!("  remarque : VBS est verrouillé dans l'UEFI, les valeurs ci-dessous ne le désactiveraient pas"),
        _ => {}
    }
}

/// The left-margin marker of an apply line: six columns, so the text after it starts in the same column.
pub(super) fn done(ok: bool) -> &'static str {
    if ok { "fait  " } else { "ÉCHEC " }
}

pub(super) fn apply_services(list: &[(&str, &str)], j: &Journal) -> Result<u32, String> {
    let mut failed = 0;
    for (name, _) in list {
        match start_mode(name) {
            None => println!("ignoré {name} : absent"),
            Some("disabled") => println!("ignoré {name} : déjà désactivé"),
            Some(mode) => {
                // log BEFORE changing; the "was running" line goes first so that undo (newest first) restores the mode, then starts it
                if svc::is_running(name) && matches!(mode, "auto" | "delayed-auto") {
                    j.record(&Entry::SvcRun { name: name.to_string() })?;
                }
                j.record(&Entry::Svc { name: name.to_string(), mode: mode.to_string() })?;
                let ok = svc::set_start(name, "disabled");
                svc::stop(name);
                failed += !ok as u32;
                println!("{}  {name} : {mode} -> désactivé", done(ok));
            }
        }
    }
    Ok(failed)
}

pub(super) fn apply_regs(list: &[RegItem], j: &Journal) -> Result<u32, String> {
    let mut failed = 0;
    for (key, value, data, _) in list {
        let old = match reg_val(key, value) {
            Val::Dword(d) if d == *data => {
                println!("ignoré {value} : déjà à {data}");
                continue;
            }
            Val::Other => {
                println!("ignoré {value} : pas un DWORD, laissé tel quel");
                continue;
            }
            Val::Dword(d) => Some(("REG_DWORD".to_string(), d.to_string())),
            Val::Missing => None,
        };
        j.record(&Entry::Reg { key: key.to_string(), name: value.to_string(), old })?;
        let ok = reg_set(key, value, *data); // verified by reading it back
        failed += !ok as u32;
        println!("{}  {value} = {data}", done(ok));
    }
    Ok(failed)
}

pub(super) fn disable_tasks(list: &[String], j: &Journal) -> Result<u32, String> {
    let mut failed = 0;
    for t in list {
        if task_enabled(t) != Some(true) {
            println!("ignoré {t} : déjà désactivée");
            continue;
        }
        j.record(&Entry::TaskOff { path: t.clone() })?;
        let ok = run("schtasks.exe", &["/change", "/tn", t, "/disable"]).0 && task_enabled(t) == Some(false);
        failed += !ok as u32;
        println!("{}  {t} : désactivée", done(ok));
    }
    Ok(failed)
}

pub(super) fn apply_updaters(j: &Journal, winget: bool) -> Result<u32, String> {
    let mut failed = apply_services(&upd_services(), j)? + disable_tasks(&updater_tasks(), j)?;
    if !winget {
        return Ok(failed);
    }
    if !has_winget() {
        println!("ignoré {WINGET_TASK} : winget n'est pas installé (Programme d'installation d'application du Store)");
    } else if task_enabled(WINGET_TASK).is_some() || task_enabled(LEGACY_WINGET_TASK).is_some() {
        println!("ignoré {WINGET_TASK} : déjà présente");
    } else {
        j.record(&Entry::TaskNew { path: WINGET_TASK.to_string() })?;
        // as the signed-in user (winget is a per-user app), elevated so installers do not ask; no window (conhost --headless)
        let user = env::var(reg::SID_ENV).ok().filter(|s| reg::valid_sid(s)).map_or("([Security.Principal.WindowsIdentity]::GetCurrent().Name)".to_string(), |s| psq(&s));
        let script = format!(
            "$a=New-ScheduledTaskAction -Execute 'conhost.exe' -Argument '--headless cmd.exe /c winget upgrade --all --silent --accept-source-agreements --accept-package-agreements --disable-interactivity'; \
             $t=New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At 12:00; \
             $s=New-ScheduledTaskSettingsSet -StartWhenAvailable -RunOnlyIfNetworkAvailable -AllowStartIfOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 2); \
             $p=New-ScheduledTaskPrincipal -UserId {user} -LogonType Interactive -RunLevel Highest; \
             Register-ScheduledTask -TaskPath '\\Oxyde\\' -TaskName 'Update apps' -Action $a -Trigger $t -Settings $s -Principal $p -Force -ErrorAction Stop | Out-Null"
        );
        let ok = ps(&script).0 && task_enabled(WINGET_TASK) == Some(true);
        failed += !ok as u32;
        println!("{}  {WINGET_TASK} : winget upgrade --all hebdomadaire (dimanche 12:00, ou au prochain démarrage)", done(ok));
    }
    Ok(failed)
}

pub(super) fn apply_defender(j: &Journal) -> Result<u32, String> {
    let have = defender_exclusions()?;
    let paths: Vec<String> = defender_paths().into_iter().filter(|p| !have.contains(&p.to_lowercase())).collect();
    let procs: Vec<String> = def_procs().into_iter().filter(|p| !have.contains(&p.to_lowercase())).collect();
    let procs: Vec<&str> = procs.iter().map(String::as_str).collect();
    if paths.is_empty() && procs.is_empty() {
        println!("ignoré : rien de nouveau à exclure");
        return Ok(0);
    }
    for p in &paths {
        j.record(&Entry::Exclusion { process: false, value: p.clone() })?;
    }
    for p in &procs {
        j.record(&Entry::Exclusion { process: true, value: p.to_string() })?;
    }
    let list = |v: &[&str]| v.iter().map(|s| psq(s)).collect::<Vec<_>>().join(",");
    let mut cmd = "Add-MpPreference -ErrorAction Stop".to_string();
    if !paths.is_empty() {
        cmd += &format!(" -ExclusionPath {}", list(&paths.iter().map(String::as_str).collect::<Vec<_>>()));
    }
    if !procs.is_empty() {
        cmd += &format!(" -ExclusionProcess {}", list(&procs));
    }
    let added = ps(&cmd).0;
    // read back: with Tamper Protection or hidden exclusions the list cannot prove the exclusion exists
    let now = defender_exclusions().unwrap_or_default();
    let mut failed = 0;
    for p in paths.iter().map(String::as_str).chain(procs.iter().copied()) {
        let ok = added && now.contains(&p.to_lowercase());
        failed += !ok as u32;
        println!("{}  exclusion {p}", done(ok));
    }
    Ok(failed)
}

pub(super) fn apply(g: Group, winget: bool) -> Result<(), String> {
    let name = g.journal().ok_or("ce groupe a été supprimé : seuls --undo et --status fonctionnent")?;
    if matches!(g, Group::Defender | Group::Vbs) {
        println!("{SECURITY_WARNING}");
        if g == Group::Vbs && vbs_locked() {
            println!("ATTENTION : VBS est verrouillé dans l'UEFI : ces valeurs seront écrites mais pourraient ne pas le désactiver.");
        }
    }
    let j = Journal::open(&name).map_err(|e| format!("{e} (lancez en administrateur)"))?;
    let failed = match g {
        Group::Base => apply_services(&g.svcs(), &j)? + apply_regs(&g.regs_of(), &j)?,
        Group::Updaters => apply_updaters(&j, winget)?,
        Group::Defender => apply_defender(&j)?,
        Group::Background | Group::Privacy | Group::Interface | Group::Widgets | Group::Edge | Group::Gaming | Group::Vbs => apply_regs(&g.regs_of(), &j)?,
        Group::Services => apply_services(&g.svcs(), &j)?,
        Group::Tasks => disable_tasks(&telemetry_tasks(), &j)?,
        Group::LegacyNtfs | Group::LegacyDns => unreachable!(),
    };
    if g == Group::Widgets {
        stop_widgets();
    }
    if j.exists() {
        println!("\nInformations d'annulation enregistrées dans {}. Certains changements nécessitent un redémarrage ou une réouverture de session.", j.path().display());
    }
    if failed > 0 { Err(format!("{failed} modification(s) en échec (lancez en administrateur)")) } else { Ok(()) }
}
