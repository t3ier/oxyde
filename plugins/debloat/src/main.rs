// debloat                      show what would change (nothing is modified)
// debloat --apply              apply (admin); the old state of every change is written to the journal BEFORE the change
// debloat --undo               put every value, service and task back exactly as it was
// debloat <cmd> <group>        the same for one optional group, each with its own journal (the Accélération Windows page uses them):
//   updaters   third-party updater services and tasks off (browsers keep theirs). `--with-winget` (opt-in, off by default)
//              also creates one weekly `winget upgrade --all` task (Highest): without it nothing updates those apps by itself
//   background Store apps kept out of the background, no peer-to-peer update sharing
//   defender   Defender exclusions for build caches and game libraries (opt-in, LOWERS SECURITY: those folders are no longer scanned)
//   widgets    the Widgets panel off (policy + taskbar button), its processes ended; nothing replaces it
//   vbs        virtualization-based security and memory integrity off (opt-in, LOWERS SECURITY; after a reboot)
// debloat --status <group>     prints on/off; exit code 0 = applied (its journal exists)
// debloat --list               one line per group: name|applied (1/0)|description
// debloat --items              one line per single action: id|category|order|title|change|why|risk (0-2)|in place (1/0)
// debloat --undo-items <id>…   puts only those actions back (the journal's old value; else Windows' default)
// debloat --apply-items <id>…  applies only those actions (each through its group's journal, so the group's --undo puts them back)
//
// Journals: `%ProgramFiles%\Oxyde\journal\debloat.txt` (base) and `debloat-<group>.txt`, format and replay in common::journal.
// A journal from an older version (`%ProgramData%\oxyde-debloat\undo*.txt`, including the removed `ntfs` and `dns` groups)
// is still undone by `--undo` (every line checked against the known items), then deleted. `--apply`/plan no longer know ntfs/dns.
//
// Only reversible things. Not touched on purpose: Windows Update, Print Spooler, Xbox/Game services, SysMain, installed apps,
// browser updaters (a browser must patch itself quickly), the hosts file.
// Side effect worth knowing: Edge shows "managed by your organization" while its two policies below are set.
// Undo restarts a service that was running and is restored to automatic start; a service restored to manual/disabled stays stopped.
use std::{
    env, fs, io,
    path::{Path, PathBuf},
};
use oxyde_common::{
    journal::{Entry, Journal, restore_basic},
    reg, svc,
};

#[path = "parts/catalog.rs"]
mod catalog;
use catalog::*;
#[path = "parts/group.rs"]
mod group;
use group::*;
#[path = "parts/items.rs"]
mod items;
use items::*;
#[path = "parts/system.rs"]
mod system;
use system::*;
#[path = "parts/apply.rs"]
mod apply;
use apply::*;
#[path = "parts/undo.rs"]
mod undo;
use undo::*;

fn main() {
    oxyde_common::guard::install_panic_hook("debloat");
    oxyde_common::utf8_console();
    let args: Vec<String> = env::args().skip(1).collect();
    let has = |f: &str| args.iter().any(|a| a == f);
    if has(oxyde_common::contract::DEBLOAT_LIST) {
        for l in list_lines(Group::applied) {
            println!("{l}");
        }
        return;
    }
    if has("--items") {
        for l in item_lines() {
            println!("{l}");
        }
        return;
    }
    if has("--undo-items") {
        let ids: Vec<String> = args.iter().filter(|a| !a.starts_with("--")).cloned().collect();
        if let Err(e) = undo_items(&ids) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    if has("--apply-items") {
        let ids: Vec<String> = args.iter().filter(|a| !a.starts_with("--")).cloned().collect();
        if let Err(e) = apply_items(&ids) {
            eprintln!("{e}");
            std::process::exit(1);
        }
        return;
    }
    let group = match args.iter().find(|a| !a.starts_with("--")) {
        None => Group::Base,
        Some(g) => match Group::parse_any(g) {
            Some(g) => g,
            None => {
                eprintln!("groupe inconnu « {g} » (updaters, background, privacy, interface, widgets, edge, gaming, services, tasks, defender, vbs)");
                std::process::exit(2);
            }
        },
    };
    let r = if has("--status") {
        let on = group.applied();
        println!("{}", if on { "on" } else { "off" });
        std::process::exit(!on as i32);
    } else if has(oxyde_common::contract::DEBLOAT_UNDO) {
        undo(group)
    } else if matches!(group, Group::LegacyNtfs | Group::LegacyDns) {
        Err(format!("le groupe « {} » a été supprimé : seuls --undo et --status fonctionnent", group.name()))
    } else if has(oxyde_common::contract::DEBLOAT_APPLY) {
        apply(group, has("--with-winget"))
    } else {
        plan(group, has("--with-winget"));
        Ok(())
    };
    if let Err(e) = r {
        eprintln!("{e}");
        std::process::exit(1);
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_action_has_its_own_advantage_and_warning() {
        let all = super::items();
        assert!(!all.is_empty());
        for i in &all {
            let (g, w) = super::item_texts(i);
            assert!(!g.is_empty(), "{} : pas d'avantage", i.id);
            assert!(!w.is_empty(), "{} : pas d'avertissement", i.id);
        }
    }

    use super::*;

    #[test]
    fn legacy_journal_is_read_strictly() {
        let ok = "svc|DiagTrack|auto\r\nreg|HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem|NtfsDisableLastAccessUpdate|0\nreg|HKCU\\Software\\Policies\\Microsoft\\Windows\\Explorer|DisableSearchBoxSuggestions|-\ntask|\\Mozilla\\Firefox Background Update 3080\nnewtask|\\Oxyde\\Update apps\nmpx|path|C:\\Build\nmpx|proc|cargo.exe\nhosts|block\n";
        let v = parse_legacy(ok).unwrap();
        assert_eq!(v.len(), 8);
        assert_eq!(v[0], Legacy::Entry(Entry::Svc { name: "DiagTrack".into(), mode: "auto".into() }));
        assert_eq!(v[1], Legacy::Entry(Entry::Reg { key: r"HKLM\SYSTEM\CurrentControlSet\Control\FileSystem".into(), name: "NtfsDisableLastAccessUpdate".into(), old: Some(("REG_DWORD".into(), "0".into())) }));
        assert!(matches!(&v[2], Legacy::Entry(Entry::Reg { old: None, .. })));
        assert_eq!(v[7], Legacy::HostsBlock);
        for bad in [
            "svc|Spooler|auto\n",
            "svc|DiagTrack|boot\n",
            "reg|HKLM\\SOFTWARE\\Evil|Run|1\n",
            "reg|HKLM\\SYSTEM\\CurrentControlSet\\Control\\FileSystem|NtfsDisableLastAccessUpdate|x\n",
            "task|\\Microsoft\\Windows\\Defrag\\ScheduledDefrag\n",
            "newtask|\\Evil\\Task\n",
            "mpx|dir|C:\\x\n",
            "hosts|block|extra\n",
            "svc|DiagTrack|auto\nunknown|record\n",
            "svc|DiagTrack|auto",
            "svc|DiagTrack|auto\0\n",
        ] {
            assert!(parse_legacy(bad).is_err(), "{bad:?}");
        }
        assert_eq!(parse_legacy("svc|DiagTrack|auto\nbogus\n"), Err(2));
        assert_eq!(parse_legacy("").unwrap(), vec![]);
    }

    #[test]
    fn legacy_undo_keeps_the_file_until_a_retry_succeeds() {
        let dir = env::temp_dir().join(format!("oxyde-debloat-undo-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir(&dir).unwrap();
        let path = dir.join("undo.txt");
        assert_eq!(undo_legacy(&path, Err(io::ErrorKind::NotFound.into()), |_| panic!("restore")), Ok(false));
        assert!(undo_legacy(&path, Err(io::ErrorKind::PermissionDenied.into()), |_| panic!("restore")).is_err());
        for invalid in ["svc|DiagTrack|auto\nunknown|record\nhosts|block\n", "svc|DiagTrack|auto\nreg|HKLM\\Example|Value|1\n", "svc|DiagTrack|auto"] {
            fs::write(&path, invalid).unwrap();
            assert!(undo_legacy(&path, fs::read_to_string(&path), |_| panic!("restore")).is_err());
            assert_eq!(fs::read_to_string(&path).unwrap(), invalid);
        }
        let journal = "svc|DiagTrack|auto\r\nsvc|DiagTrack|demand\r\n";
        fs::write(&path, journal).unwrap();
        assert!(undo_legacy(&path, fs::read_to_string(&path), |_| Err("no".into())).is_err());
        assert_eq!(fs::read_to_string(&path).unwrap(), journal);
        let mut modes = vec![];
        assert_eq!(
            undo_legacy(&path, fs::read_to_string(&path), |i| {
                let Legacy::Entry(Entry::Svc { mode, .. }) = i else { panic!("unexpected") };
                modes.push(mode.clone());
                Ok(())
            }),
            Ok(true)
        );
        assert_eq!(modes, ["demand", "auto"]);
        assert!(!path.exists());
        fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn defender_undo_can_retry_after_only_one_exclusion_was_removed() {
        let mut present = [true, true];
        let mut restore = |index: usize, interrupted: bool| {
            let (kind, value) = [("Path", r"C:\Build"), ("Process", "build.exe")][index];
            restore_defender_exclusion(kind, value, |script| {
                if script.starts_with("Remove-MpPreference") {
                    let removed = present[index] && !interrupted;
                    if removed {
                        present[index] = false;
                    }
                    (removed, String::new())
                } else {
                    assert!(script.starts_with("$p=Get-MpPreference -ErrorAction Stop;"));
                    assert!(script.contains("HideExclusionsFromLocalAdmins") && script.contains("$visibility.Value -eq 0"));
                    assert!(script.contains(&format!(".Exclusion{kind} -notcontains {}", psq(value))));
                    (true, if present[index] { "" } else { "absent\r\n" }.into())
                }
            })
        };

        assert!(restore(0, false));
        assert!(!restore(1, true));
        assert!(restore(0, false));
        assert!(restore(1, false));
        assert_eq!(present, [false, false]);
    }

    #[test]
    fn defender_undo_does_not_accept_absence_from_a_failed_query() {
        assert!(!restore_defender_exclusion("Path", r"C:\Build", |script| {
            let output = if script.starts_with("Remove-MpPreference") { "" } else { "absent\r\n" };
            (false, output.into())
        }));
    }

    #[test]
    fn undo_task_only_accepts_explicitly_confirmed_absence() {
        let task = r"\Vendor\Update";
        assert!(task_is_missing(task, |script| {
            assert!(script.contains(r"GetFolder('\Vendor').GetTask('Update')"));
            (true, "absent\r\n".into())
        }));
        assert!(!task_is_missing(task, |_| (true, String::new())));
        assert!(!task_is_missing(task, |_| (false, "absent".into())));
    }

    /// La règle d'entrée du catalogue : pas d'action sans ce qui démontre son effet.
    #[test]
    fn every_catalogue_action_has_its_evidence() {
        for g in ALL {
            for (n, why) in g.svcs() {
                assert!(evidence(&ItemAct::Svc(n, why)).is_some(), "service {n} : pas de preuve");
            }
            for r in g.regs_of() {
                assert!(evidence(&ItemAct::Reg(r)).is_some(), "{} {} : pas de preuve", r.0, r.1);
            }
        }
        let gain = item_texts(&Item { id: String::new(), group: Group::Base, title: String::new(), change: String::new(), why: "x".into(), in_place: false, act: ItemAct::Svc("DiagTrack", "") }).0;
        assert!(gain.contains("Gestionnaire des tâches"), "l'avantage affiché porte la preuve : {gain}");
    }

    /// UCPD refuse ces valeurs même à un administrateur : une action qui en écrirait une échouerait toujours.
    #[test]
    fn no_action_writes_a_value_windows_keeps_for_itself() {
        for g in ALL {
            for (k, v, _, _) in g.regs_of() {
                assert!(!windows_only(k, v), "{} : {k} {v}", g.name());
            }
        }
        assert!(windows_only(r"hklm\software\policies\microsoft\dsh", "allownewsandinterests"));
        let entry = |key: &str, name: &str| Entry::Reg { key: key.into(), name: name.into(), old: None };
        let refused = || Err("refusé".to_string());
        assert!(tolerate_windows_only(&entry(WINDOWS_ONLY[1].0, WINDOWS_ONLY[1].1), refused()).is_ok(), "TaskbarDa ne bloque pas le retrait");
        assert!(tolerate_windows_only(&entry(r"HKLM\SOFTWARE\X", "Y"), refused()).is_err());
        let (k, v, _, _) = widgets_regs()[0];
        assert!(replaces(k, v).is_some_and(|(k, v, _)| windows_only(k, v)), "l'ancienne stratégie Widgets reste rétablissable");
    }

    /// Les valeurs retirées du catalogue restent annulables depuis un ancien journal.
    #[test]
    fn removed_actions_can_still_be_undone() {
        assert!(parse_legacy_line("svc|DPS|auto").is_some());
        assert!(parse_legacy_line(r"reg|HKLM\SOFTWARE\Policies\Microsoft\Windows\WindowsCopilot|TurnOffWindowsCopilot|-").is_some());
        assert!(parse_legacy_line("svc|Spooler|auto").is_none());
    }

    #[test]
    fn reads_values_and_start_modes_natively() {
        let nt = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion";
        assert!(matches!(reg_val(nt, "CurrentMajorVersionNumber"), Val::Dword(d) if d >= 10));
        assert_eq!(reg_val(nt, "ProductName"), Val::Other, "REG_SZ is not ours to overwrite");
        assert_eq!(reg_val(nt, "no-such-value-oxyde"), Val::Missing);
        // the native start mode agrees with what sc.exe (the old way) reports, for every service debloat touches
        for (name, _) in services().into_iter().chain(upd_services()) {
            let (ok, out) = run("sc.exe", &["qc", name]);
            let line = out.lines().find(|l| ok && l.contains("START_TYPE")).unwrap_or("");
            let sc = if line.contains("DISABLED") { Some("disabled") } else if line.contains("DEMAND_START") { Some("demand") } else if line.contains("AUTO_START") { Some(if line.contains("DELAYED") { "delayed-auto" } else { "auto" }) } else { None };
            assert_eq!(start_mode(name), sc, "{name}");
        }
    }

    #[test]
    fn every_registry_item_is_hkcu_or_hklm_and_unique() {
        let mut seen = std::collections::HashSet::new();
        for (k, v, _, _) in regs().into_iter().chain(bg_regs()).chain(vbs_regs()) {
            assert!(k.starts_with("HKLM\\") || k.starts_with("HKCU\\"), "{k}");
            assert!(seen.insert((k, v)), "duplicate {k} {v}");
        }
    }

    #[test]
    fn task_names_from_schtasks_csv() {
        let csv = "\r\n\"\\Adobe Acrobat Update Task\",\"21.11.2026 10:00:00\",\"Ready\"\r\n\"\\Mozilla\\Firefox Background Update 308046B0AF4A39CB\",\"N/A\",\"Ready\"\r\n\"\\Mozilla\\Firefox Background Update 308046B0AF4A39CB\",\"N/A\",\"Ready\"\r\nINFO: x\r\n";
        assert_eq!(parse_task_names(csv), vec![r"\Adobe Acrobat Update Task", r"\Mozilla\Firefox Background Update 308046B0AF4A39CB"]);
    }

    #[test]
    fn task_files_are_decoded_and_their_enabled_flag_read() {
        let xml = "<Task><Triggers><LogonTrigger><Enabled>false</Enabled></LogonTrigger></Triggers><Settings><Enabled>false</Enabled></Settings></Task>";
        let mut utf16 = vec![0xFF, 0xFE];
        utf16.extend(xml.encode_utf16().flat_map(u16::to_le_bytes));
        assert_eq!(decode_task_xml(&utf16), xml);
        assert_eq!(decode_task_xml(xml.as_bytes()), xml);
        assert_eq!(enabled_in_xml(xml), Some(false));
        assert_eq!(enabled_in_xml("<Task><Triggers><X><Enabled>false</Enabled></X></Triggers><Settings></Settings></Task>"), Some(true));
        assert_eq!(enabled_in_xml("<Task/>"), None);
    }

    #[test]
    fn steam_library_paths() {
        let vdf = "\"libraryfolders\"\n{\n\t\"0\"\n\t{\n\t\t\"path\"\t\t\"C:\\\\Program Files (x86)\\\\Steam\"\n\t}\n\t\"1\"\n\t{\n\t\t\"path\"\t\t\"D:\\\\SteamLibrary\"\n\t}\n}";
        assert_eq!(parse_vdf_paths(vdf), vec![r"C:\Program Files (x86)\Steam", r"D:\SteamLibrary"]);
    }

    #[test]
    fn hosts_block_is_stripped_for_old_journals() {
        let block = format!("{HOSTS_BEGIN}\r\n0.0.0.0 ads.example\r\n{HOSTS_END}\r\n");
        let orig = "# Copyright\r\n127.0.0.1 localhost\r\n";
        let with = format!("{}\r\n\r\n{block}", orig.trim_end());
        assert_eq!(strip_block(&with), orig);
        assert_eq!(strip_block(&format!("{with}10.0.0.1 nas\r\n")), format!("{orig}10.0.0.1 nas\r\n"));
        assert_eq!(strip_block(&block), "");
        assert_eq!(strip_block(orig), orig);
    }

    #[test]
    fn single_actions_have_unique_ids_and_fit_one_line() {
        let lines = item_lines();
        let ids: std::collections::HashSet<&str> = lines.iter().map(|l| l.split('|').next().unwrap()).collect();
        assert_eq!(ids.len(), lines.len(), "duplicate action id");
        assert!(lines.iter().all(|l| l.split('|').count() == 10), "{lines:?}");
    }

    #[test]
    fn groups_and_list() {
        let names: Vec<_> = ALL.iter().map(|g| g.name()).collect();
        assert_eq!(names, ["base", "updaters", "background", "privacy", "interface", "widgets", "edge", "gaming", "services", "tasks", "defender", "vbs"]);
        for n in names.iter().skip(1).copied() {
            assert_eq!(Group::parse(n).unwrap().name(), n);
        }
        assert_eq!(Group::parse("base"), None);
        assert_eq!((Group::parse("ntfs"), Group::parse("dns"), Group::parse("x")), (None, None, None));
        assert_eq!((Group::parse_any("ntfs"), Group::parse_any("dns")), (Some(Group::LegacyNtfs), Some(Group::LegacyDns)));
        let journals: std::collections::HashSet<_> = ALL.iter().filter_map(|g| g.journal()).collect();
        assert_eq!(journals.len(), ALL.len());
        assert!(journals.contains("debloat") && journals.contains("debloat-vbs"));
        let lines = list_lines(|g| g == Group::Defender);
        assert_eq!(lines.len(), ALL.len());
        assert!(lines[0].starts_with("base|0|") && lines[10].starts_with("defender|1|"));
        for (l, g) in lines.iter().zip(ALL) {
            assert_eq!(l.split('|').count(), 6, "{l}");
            assert!(!g.gain().is_empty() && !g.warnings().is_empty() && !g.changes().is_empty(), "{}", g.name());
        }
        assert!(Group::Updaters.description().contains("--with-winget"));
    }
}
