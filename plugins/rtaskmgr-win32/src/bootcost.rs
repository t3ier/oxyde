//! Ce que chaque programme de démarrage coûte vraiment, mesuré. Le journal de Windows (Diagnostics-Performance) ne cite que les
//! programmes qu'il juge lents, et seulement avec les droits d'administrateur : tout le reste restait « — ». Ici le gestionnaire,
//! lancé à l'ouverture de session (tâche `rtaskmgr-boot`), regarde les programmes de la liste de démarrage pendant leurs 60
//! premières secondes : temps processeur et octets lus + écrits. Le résultat est gardé pour la session et classé comme Windows
//! le fait : Élevé, Moyen, Faible, Aucun.
use std::{
    collections::{HashMap, HashSet},
    sync::Mutex,
};
use sysinfo::System;

/// Fenêtre de mesure d'un programme : ses 60 premières secondes.
const WINDOW_S: u64 = 60;
/// On ne regarde que les 10 premières minutes de la session : après, ce qui démarre n'est plus du démarrage.
const SESSION_S: u64 = 600;

#[derive(Clone, Copy, Default, PartialEq, Debug)]
pub struct Cost {
    pub cpu_ms: u64,
    pub io: u64,
    pub start_s: u64, // secondes après le démarrage de Windows
}

/// Mesures par pid, figées à la fin de la fenêtre (la même exe peut avoir plusieurs processus : on additionne).
static PIDS: Mutex<Vec<(u32, String, Cost)>> = Mutex::new(Vec::new());
static LOADED: Mutex<Option<HashMap<String, Cost>>> = Mutex::new(None);

fn file() -> std::path::PathBuf {
    crate::store::dir().join("boot-cost.txt")
}

fn boot_stamp() -> u64 {
    System::boot_time().unwrap_or(0)
}

/// À appeler à chaque rafraîchissement : mesure les programmes de démarrage (`wanted` : noms d'exe en minuscules).
pub fn sample(sys: &System, wanted: &HashSet<String>) {
    let uptime = System::uptime().unwrap_or(u64::MAX);
    if wanted.is_empty() || uptime > SESSION_S {
        return;
    }
    let mut pids = PIDS.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    let mut changed = false;
    for p in sys.processes().values() {
        let name = p.name().to_string_lossy().to_lowercase();
        if !wanted.contains(&name) {
            continue;
        }
        let run = p.run_time();
        if run > WINDOW_S + 5 {
            continue; // lancé avant la fenêtre qui nous intéresse, ou déjà figé
        }
        let du = p.disk_usage();
        let c = Cost { cpu_ms: p.accumulated_cpu_time(), io: du.total_read_bytes + du.total_written_bytes, start_s: uptime.saturating_sub(run) };
        let pid = p.pid().as_u32();
        match pids.iter_mut().find(|x| x.0 == pid) {
            Some(x) if run <= WINDOW_S && x.2 != c => { x.2 = c; changed = true; }
            Some(_) => {}
            None => { pids.push((pid, name, c)); changed = true; }
        }
    }
    if changed {
        let mut sum: HashMap<String, Cost> = HashMap::new();
        for (_, n, c) in pids.iter() {
            let e = sum.entry(n.clone()).or_insert(Cost { start_s: c.start_s, ..Default::default() });
            e.cpu_ms += c.cpu_ms;
            e.io += c.io;
            e.start_s = e.start_s.min(c.start_s);
        }
        let mut text = format!("boot={}\n", boot_stamp());
        for (n, c) in &sum {
            text += &format!("{n};{};{};{}\n", c.cpu_ms, c.io, c.start_s);
        }
        oxyde_common::guard::ResultExt::log_err(oxyde_common::atomic::save(&file(), text), "rtaskmgr", "coût au démarrage");
        *LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner) = Some(sum);
    }
}

/// Le coût mesuré de l'exe `name` (minuscules) pendant la session en cours, s'il l'a été.
pub fn measured(name: &str) -> Option<Cost> {
    let mut l = LOADED.lock().unwrap_or_else(std::sync::PoisonError::into_inner);
    if l.is_none() {
        let text = std::fs::read_to_string(file()).unwrap_or_default();
        let mut lines = text.lines();
        let same = lines.next().is_some_and(|h| h == format!("boot={}", boot_stamp()));
        *l = Some(if same { lines.filter_map(parse_line).collect() } else { HashMap::new() });
    }
    l.as_ref()?.get(name).copied()
}

fn parse_line(l: &str) -> Option<(String, Cost)> {
    let mut f = l.split(';');
    Some((f.next()?.to_string(), Cost { cpu_ms: f.next()?.parse().ok()?, io: f.next()?.parse().ok()?, start_s: f.next()?.parse().ok()? }))
}

/// Les seuils de Windows : Élevé au-delà d'une seconde de processeur ou de 3 Mo d'entrées-sorties, Faible sous 300 ms et 300 Ko.
pub fn level(c: &Cost) -> &'static str {
    if c.cpu_ms > 1000 || c.io > 3 << 20 {
        "Élevé"
    } else if c.cpu_ms >= 300 || c.io >= 300 << 10 {
        "Moyen"
    } else if c.cpu_ms > 0 || c.io > 0 {
        "Faible"
    } else {
        "Aucun"
    }
}

/// « Moyen · 0,6 s de processeur · 12 Mo · lancé à 14 s ».
pub fn describe(c: &Cost) -> String {
    let io = if c.io >= 1 << 20 { format!("{} Mo", crate::model::dec(c.io as f64 / 1_048_576.0, 1)) } else { format!("{} Ko", c.io / 1024) };
    format!("{} · {} s CPU · {io} · lancé à {} s", level(c), crate::model::dec(c.cpu_ms as f64 / 1000.0, 1), c.start_s)
}

/// Poids pour le tri : le temps processeur et les entrées-sorties (1 Mo ~ 100 ms).
pub fn weight(c: &Cost) -> f64 {
    c.cpu_ms as f64 + c.io as f64 / 10_485.76
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn levels_follow_windows_thresholds() {
        let c = |cpu_ms, io| Cost { cpu_ms, io, start_s: 0 };
        assert_eq!(level(&c(1500, 0)), "Élevé");
        assert_eq!(level(&c(10, 4 << 20)), "Élevé");
        assert_eq!(level(&c(400, 0)), "Moyen");
        assert_eq!(level(&c(20, 1000)), "Faible");
        assert_eq!(level(&c(0, 0)), "Aucun");
    }

    #[test]
    fn a_line_round_trips() {
        assert_eq!(parse_line("onedrive.exe;1200;5000;14"), Some(("onedrive.exe".into(), Cost { cpu_ms: 1200, io: 5000, start_s: 14 })));
        assert_eq!(parse_line("broken"), None);
    }
}
