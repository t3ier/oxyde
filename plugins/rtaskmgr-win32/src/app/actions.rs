//! Menu et actions sur les lignes.
use super::*;

impl App {
    pub(super) fn selected_row(&self) -> Option<Row> {
        let ui = self.ui.borrow();
        ui.sel.as_ref().and_then(|k| ui.rows.iter().find(|r| &r.key == k).cloned())
    }

    pub(super) fn row_menu(&self) -> Vec<MI> {
        let page = self.ui.borrow().page;
        match page {
            Page::Processes | Page::Users | Page::Details => {
                let mut v = vec![];
                if let Some(r) = self.selected_row()
                    && r.expandable {
                        v.push(MI::Item(if r.expanded { "Réduire" } else { "Développer" }, Act::Toggle));
                        v.push(MI::Sep);
                    }
                v.extend([
                    MI::Item("Fin de tâche", Act::EndTask),
                    MI::Item("Redémarrer le processus", Act::Restart),
                    MI::Item("Terminer l'arborescence des processus", Act::EndTree),
                    MI::Item("Mode d'efficacité", Act::Efficiency),
                    MI::Item("Suspendre", Act::Suspend(true)),
                    MI::Item("Reprendre", Act::Suspend(false)),
                    MI::Sep,
                    MI::Sub("Priorité", sys::PRIORITIES.iter().map(|p| MI::Item(p.0, Act::Prio(p.1))).collect()),
                    MI::Sub("Cœurs du processeur", vec![MI::Item("Tous les cœurs", Act::Affinity(false)), MI::Item("Seulement la moitié des cœurs", Act::Affinity(true))]),
                    MI::Sep,
                    MI::Item("Ouvrir l'emplacement du fichier", Act::OpenDir),
                    MI::Item("Copier la ligne de commande", Act::CopyCmd),
                    MI::Sep,
                    MI::Item("Règle : baisser la priorité si CPU > 25 % pendant plus de 60 s", Act::RuleLower),
                    MI::Item("Règle : notifier si CPU > 25 % pendant plus de 60 s", Act::RuleNotify),
                ]);
                v
            }
            Page::Services => vec![MI::Item("Démarrer le service", Act::SvcStart), MI::Item("Arrêter le service", Act::SvcStop)],
            Page::Startup => vec![MI::Item("Activer", Act::StartEnable), MI::Item("Désactiver", Act::StartDisable), MI::Sep, MI::Item("Ouvrir l'emplacement du fichier", Act::OpenDir)],
            Page::Rules => vec![MI::Item("Supprimer la règle", Act::RuleDelete)],
            Page::Boost => vec![MI::Item("Activer", Act::BoostOn), MI::Item("Désactiver", Act::BoostOff)],
            _ => vec![],
        }
    }

    pub(super) fn more_menu(&self) -> Vec<MI> {
        let d = self.data.borrow();
        vec![
            MI::Item("Exporter en CSV", Act::Export),
        ]
        .into_iter()
        .chain((!d.is_admin).then_some([MI::Sep, MI::Item("Redémarrer en tant qu'administrateur", Act::RelaunchAdmin)]).into_iter().flatten())
        .collect()
    }

    pub fn tray_menu(&self) -> Vec<MI> {
        let d = self.data.borrow();
        vec![
            MI::Item("Ouvrir", Act::ShowWindow),
            MI::Sep,
            MI::Sep,
        ]
        .into_iter()
        .chain((!d.is_admin).then_some(MI::Item("Redémarrer en tant qu'administrateur", Act::RelaunchAdmin)))
        .chain([MI::Item("Quitter", Act::Exit)])
        .collect()
    }

    pub fn show_menu(&self, hwnd: HWND, items: &[MI], x: i32, y: i32) -> Option<Act> {
        if items.is_empty() {
            return None;
        }
        let mut acts: Vec<Act> = vec![];
        let mut glyphs: Vec<(u32, &'static str)> = vec![];
        let menu = build_menu(items, &mut acts, &mut glyphs);
        // the charter's menu (the one of the desktop and of the file manager), not the system's square one
        oxyde_common::cmenu::glyphs(&glyphs);
        let id = unsafe {
            if std::env::var_os("OXYDE_PREVIEW").is_none() {
                SetForegroundWindow(hwnd); // aperçu : on ne prend pas le focus de l'utilisateur
            }
            oxyde_common::cmenu::track(hwnd as _, menu as _, windows_sys::Win32::Foundation::POINT { x, y }, &|_, _, _| {})
        };
        unsafe { DestroyMenu(menu) };
        (id > 0).then(|| acts[id as usize - 1])
    }

    pub fn do_act(&self, act: Act) {
        match act {
            Act::ShowWindow => return self.show_window(),
            Act::Exit => return self.quit(),
            Act::RelaunchAdmin => {
                self.save_settings(); // the new instance reads them at start: same page, same columns
                if sys::relaunch_as_admin("") {
                    return self.quit();
                }
                return self.toast("Le lancement en tant qu'administrateur a été annulé");
            }
            Act::RunTask => {
                let _ = oxyde_common::guard::spawn("rtaskmgr", "app#1", run_dialog); // own thread: the dialog is modal
                return;
            }
            Act::ToggleCores => {
                {
                    let mut d = self.data.borrow_mut();
                    d.cfg.cores = !d.cfg.cores;
                }
                self.ui.borrow().cores_scroll.set(0.0);
                self.save_settings();
                self.invalidate();
                return;
            }
            Act::Export => return self.export(),
            _ => {}
        }
        let page = self.ui.borrow().page;
        let Some(row) = self.selected_row() else {
            self.toast("Sélectionnez d'abord une ligne dans la liste");
            return;
        };
        if act == Act::Toggle {
            return self.toggle_expand(&row.key);
        }
        match page {
            Page::Services => return self.act_service(&row, act),
            Page::Startup => return self.act_startup(&row, act),
            Page::Boost => return self.act_boost(&row, act),
            Page::Rules => {
                if act == Act::RuleDelete {
                    if let Ok(i) = row.key.parse::<usize>() {
                        let mut d = self.data.borrow_mut();
                        if i < d.rules.len() {
                            d.rules.remove(i);
                        }
                    }
                    self.save_settings();
                    self.toast("Règle supprimée");
                    self.rebuild();
                }
                return;
            }
            _ => {}
        }
        self.act_process(&row, act);
    }

    pub(super) fn act_process(&self, row: &Row, act: Act) {
        let mut pids: Vec<u32> = row.pids.iter().copied().filter(|&p| p != 0).collect();
        if pids.is_empty() {
            return;
        }
        if matches!(act, Act::EndTask | Act::Restart | Act::EndTree | Act::Suspend(true)) {
            let d = self.data.borrow();
            let total = pids.len();
            pids.retain(|&p| d.sys.process(sysinfo::Pid::from_u32(p)).is_none_or(|x| !CRITICAL.contains(&x.name().to_string_lossy().to_lowercase().as_str())));
            if pids.len() < total {
                drop(d);
                self.toast("Les processus système critiques (csrss, lsass, smss, etc.) sont protégés et ignorés");
                if pids.is_empty() {
                    return;
                }
            }
        }
        if (act == Act::EndTask && pids.len() > 1 || act == Act::EndTree) && !self.confirm(&format!("Terminer {} processus (pour une arborescence, avec ses processus enfants) ?", pids.len())) {
            return;
        }
        let report = |what: &str, ok: usize| {
            self.toast(&if ok == pids.len() { format!("{what} : terminé ({ok})") } else { format!("{what} : {ok} réussi(s) sur {} — les autres nécessitent les droits d'administrateur{}", pids.len(), if self.data.borrow().is_admin { "" } else { " (menu « … » → « Redémarrer en tant qu'administrateur »)" }) });
        };
        match act {
            Act::EndTask => {
                let d = self.data.borrow();
                let ok = pids.iter().filter(|&&p| d.sys.process(sysinfo::Pid::from_u32(p)).is_some_and(|x| x.kill())).count();
                drop(d);
                report("Fin de processus", ok);
            }
            Act::Restart => {
                // on relève le programme (chemin, arguments, dossier) avant de l'arrêter, puis on le relance une fois qu'il a disparu
                let mut again: Vec<(std::path::PathBuf, Vec<std::ffi::OsString>, Option<std::path::PathBuf>, bool)> = vec![];
                let d = self.data.borrow();
                for &p in &pids {
                    let Some(x) = d.sys.process(sysinfo::Pid::from_u32(p)) else { continue };
                    let Some(exe) = x.exe().map(|e| e.to_path_buf()) else { continue };
                    // un programme lancé sans droits d'administrateur ne doit pas en recevoir du gestionnaire (qui, lui, est élevé)
                    let drop_admin = oxyde_common::proc::elevated() && oxyde_common::proc::pid_elevated(p) == Some(false);
                    if !again.iter().any(|a| a.0 == exe && a.1 == x.cmd().iter().skip(1).cloned().collect::<Vec<_>>()) {
                        again.push((exe, x.cmd().iter().skip(1).cloned().collect(), x.cwd().map(|c| c.to_path_buf()), drop_admin));
                    }
                }
                let ok = pids.iter().filter(|&&p| d.sys.process(sysinfo::Pid::from_u32(p)).is_some_and(|x| x.kill())).count();
                drop(d);
                if again.is_empty() {
                    self.toast("Chemin du programme indisponible (processus système ou protégé) : arrêt seul");
                    return;
                }
                let _ = oxyde_common::guard::spawn("rtaskmgr", "app#2", move || {
                    std::thread::sleep(std::time::Duration::from_millis(600));
                    for (exe, args, cwd, drop_admin) in again {
                        if drop_admin {
                            let line = std::iter::once(format!("\"{}\"", exe.display())).chain(args.iter().map(|a| format!("\"{}\"", a.to_string_lossy()))).collect::<Vec<_>>().join(" ");
                            let _ = oxyde_common::proc::start_unelevated(&line);
                            continue;
                        }
                        let mut c = oxyde_common::exec::gui_command(exe);
                        c.args(args);
                        if let Some(w) = cwd { c.current_dir(w); }
                        let _ = c.spawn();
                    }
                });
                report("Redémarrage", ok);
            }
            Act::EndTree => {
                let d = self.data.borrow();
                let parents: HashMap<u32, u32> = d.procs.iter().map(|p| (p.pid, p.ppid)).collect();
                let born = |p: u32| d.sys.process(sysinfo::Pid::from_u32(p)).map(|x| x.start_time());
                let all: Vec<u32> = descendants(&parents, &pids, |k, par| matches!((born(k), born(par)), (Some(a), Some(b)) if a >= b))
                    .into_iter()
                    .filter(|&p| d.sys.process(sysinfo::Pid::from_u32(p)).is_none_or(|x| !CRITICAL.contains(&x.name().to_string_lossy().to_lowercase().as_str())))
                    .collect();
                let ok = all.iter().filter(|&&p| d.sys.process(sysinfo::Pid::from_u32(p)).is_some_and(|x| x.kill())).count();
                drop(d);
                self.toast(&format!("{ok} terminé(s) sur {} (avec les processus enfants)", all.len()));
            }
            Act::Prio(c) => report("Priorité", pids.iter().filter(|&&p| sys::set_priority(p, c)).count()),
            Act::Suspend(on) => {
                let ok: Vec<u32> = pids.iter().copied().filter(|&p| sys::suspend(p, on)).collect();
                {
                    let mut d = self.data.borrow_mut();
                    for p in &ok {
                        if on { d.suspended.insert(*p) } else { d.suspended.remove(p) };
                    }
                }
                report(if on { "Suspension" } else { "Reprise" }, ok.len());
            }
            Act::Efficiency => {
                let on = !pids.iter().all(|p| self.data.borrow().efficiency.contains(p));
                let ok: Vec<u32> = pids.iter().copied().filter(|&p| sys::set_efficiency(p, on)).collect();
                {
                    let mut d = self.data.borrow_mut();
                    for p in &ok {
                        if on { d.efficiency.insert(*p) } else { d.efficiency.remove(p) };
                    }
                }
                report(if on { "Mode d'efficacité activé" } else { "Mode d'efficacité désactivé" }, ok.len());
            }
            Act::Affinity(half) => report("Affinité des cœurs", pids.iter().filter(|&&p| sys::set_affinity(p, half)).count()),
            Act::OpenDir => {
                let d = self.data.borrow();
                let path = pids.iter().find_map(|&p| d.procs.iter().find(|x| x.pid == p).and_then(|x| x.exe.clone()));
                drop(d);
                match path {
                    Some(p) => oxyde_common::reveal(&p.replace("\\..\\", "\\")),
                    None => self.toast("Chemin du fichier indisponible (processus système ou protégé)"),
                }
            }
            Act::CopyCmd => {
                let d = self.data.borrow();
                let cmd = process_cmd(&d, pids[0]);
                drop(d);
                if cmd.is_empty() {
                    self.toast("Ligne de commande indisponible pour ce processus");
                } else {
                    nwg::Clipboard::set_data_text(&self.win, &cmd);
                    self.toast("Ligne de commande copiée");
                }
            }
            Act::RuleLower | Act::RuleNotify => {
                let name = {
                    let d = self.data.borrow();
                    d.procs.iter().find(|p| p.pid == pids[0]).map(|p| p.name.to_lowercase())
                };
                let Some(name) = name else { return };
                let act = if act == Act::RuleLower { store::RuleAct::Lower } else { store::RuleAct::Notify };
                let msg = {
                    let mut d = self.data.borrow_mut();
                    if d.rules.iter().any(|r| r.proc == name && r.act == act) {
                        "Cette règle existe déjà (page « Règles »)".to_string()
                    } else {
                        d.rules.push(store::Rule { proc: name.clone(), cpu: 25.0, secs: 60, act, hits: 0 });
                        format!("Règle ajoutée : « {name} » — CPU > 25 % pendant plus de 60 s")
                    }
                };
                self.save_settings();
                self.toast(&msg);
            }
            _ => {}
        }
    }

    pub(super) fn act_service(&self, row: &Row, act: Act) {
        let start = match act {
            Act::SvcStart => true,
            Act::SvcStop => false,
            _ => return,
        };
        let n = row.aux.clone();
        self.toast(&match sys::service_ctl(&n, start) {
            Ok(()) => format!("Service {n} : commande envoyée"),
            Err(5) => format!("Service {n} : accès refusé — lancez en tant qu'administrateur"),
            Err(e) => format!("Service {n} : erreur Win32 {e}"),
        });
    }

    pub(super) fn act_startup(&self, row: &Row, act: Act) {
        let on = match act {
            Act::StartEnable => true,
            Act::StartDisable => false,
            Act::OpenDir => {
                if let Some(p) = &row.icon_path { oxyde_common::reveal(p); }
                return;
            }
            _ => return,
        };
        if let Some(it) = self.data.borrow().startup.iter().find(|s| s.key() == row.key && (s.source == startup::TASK || s.source == startup::SERVICE)) {
            startup::set_enabled_later(it.name.clone(), it.source, on); // processus externes : pas sur le fil de l'interface
            self.toast("En cours…");
            return;
        }
        let msg = {
            let d = self.data.borrow();
            match d.startup.iter().find(|s| s.key() == row.key) {
                Some(it) => match startup::set_enabled(it, on) {
                    Ok(()) => format!("« {} » : {}", it.name, if on { "activé" } else { "désactivé — ne démarrera pas avec Windows" }),
                    Err(5) => format!("« {} » : droits d'administrateur requis", it.name),
                    Err(e) => format!("« {} » : erreur Win32 {e}", it.name),
                },
                None => return,
            }
        };
        self.data.borrow_mut().load_startup();
        self.rebuild();
        self.toast(&msg);
    }

    pub(super) fn act_boost(&self, row: &Row, act: Act) {
        let on = match act {
            Act::BoostOn => true,
            Act::BoostOff => false,
            _ => return,
        };
        let Some(id) = crate::boost::Id::from_key(row.key.split('#').next().unwrap_or("")) else { return }; // une ligne de fonction agit sur son profil
        if on && id == crate::boost::Id::Defender && !self.confirm("Defender n'analysera plus les caches de compilation ni les bibliothèques de jeux (cargo, npm, pip, Steam, Epic…). Un fichier malveillant dans ces dossiers ne sera pas détecté à l'ouverture. Activer ?") {
            return;
        }
        if on && id == crate::boost::Id::Vbs && !self.confirm("La sécurité basée sur la virtualisation et l'intégrité de la mémoire seront désactivées après le redémarrage : un pilote malveillant pourra plus facilement atteindre le noyau. Activer ?") {
            return;
        }
        match crate::boost::start(id, on) {
            Ok(()) => self.toast(&format!("{} : en cours…", id.title())),
            Err(e) => self.toast(&format!("{}: {e}", id.title())),
        }
        self.rebuild();
    }

    pub(super) fn confirm(&self, text: &str) -> bool {
        let p = nwg::MessageParams { title: "Confirmation", content: text, buttons: nwg::MessageButtons::YesNo, icons: nwg::MessageIcons::Warning };
        nwg::modal_message(&self.win, &p) == nwg::MessageChoice::Yes
    }

    pub(super) fn export(&self) {
        let ui = self.ui.borrow();
        if !ui.has_table() {
            drop(ui);
            return self.toast("Rien à exporter sur cette page");
        }
        let esc = |s: &str| format!("\"{}\"", s.replace('"', "\"\""));
        let mut out = String::from("\u{feff}");
        out += &columns(ui.page).iter().map(|c| esc(c.title)).collect::<Vec<_>>().join(";");
        for r in ui.rows.iter().filter(|r| r.aux != "section") {
            out += "\r\n";
            out += &r.cells.iter().map(|c| esc(c)).collect::<Vec<_>>().join(";");
        }
        let (y, mo, d, h, mi, s) = sys::local_time();
        let dir = std::env::var_os("USERPROFILE").map(std::path::PathBuf::from).unwrap_or_default().join("Desktop");
        let path = dir.join(format!("rtaskmgr-{}-{y:04}{mo:02}{d:02}-{h:02}{mi:02}{s:02}.csv", page_title(ui.page)));
        drop(ui);
        match std::fs::write(&path, out) {
            Ok(()) => self.toast(&format!("Enregistré : {}", path.display())),
            Err(e) => self.toast(&format!("Impossible d'enregistrer le CSV : {e}")),
        }
    }
}
