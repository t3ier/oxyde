//! Le cache disque des vignettes de l'explorateur, vu des deux côtés : l'explorateur le remplit et le nettoie, Oxyde en montre
//! l'occupation, règle sa limite et suit une mise en cache demandée (`rust-explorer --cache-thumbs`).
use std::{fs, io, os::windows::fs::MetadataExt, path::{Path, PathBuf}, time::{Duration, SystemTime}};

/// Les limites proposées, en Mo (une vignette pèse 36 Ko : 256 Mo en gardent 7 000, 4 Go 116 000).
pub const LIMITS_MB: [u32; 5] = [256, 512, 1024, 2048, 4096];
pub const DEFAULT_MB: u32 = 1024;

/// Sans nouvelle de la mise en cache depuis ce délai, elle est tenue pour arrêtée (elle écrit son avancement 4 fois par seconde).
const SILENT: Duration = Duration::from_secs(5);

pub fn dir() -> Option<PathBuf> { crate::paths::local_appdata(r"Oxyde\vignettes") }

/// Le fichier où la mise en cache écrit son avancement (hors du dossier des vignettes : il n'est ni compté ni nettoyé).
pub fn progress_file() -> Option<PathBuf> { crate::paths::local_appdata(r"Oxyde\vignettes.etat") }

/// La limite écrite dans un fichier de réglage ; toute autre valeur que celles proposées donne la valeur par défaut.
pub fn limit_from(text: &str) -> u32 {
    text.trim().parse().ok().filter(|mb| LIMITS_MB.contains(mb)).unwrap_or(DEFAULT_MB)
}

/// Le nettoyage redescend sous la limite d'un dixième : il ne revient pas à chaque vignette ajoutée.
pub fn keep_bytes(max: u64) -> u64 { max / 10 * 9 }

/// Nombre de vignettes et octets occupés.
pub fn usage(dir: &Path) -> (usize, u64) {
    fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok()).fold((0, 0), |(n, b), m| (n + 1, b + m.len()))
}

/// Retire les vignettes les plus anciennes quand le dossier dépasse `max` octets, jusqu'à `keep` ; renvoie ce qui reste occupé.
pub fn prune(dir: &Path, max: u64, keep: u64) -> u64 {
    let mut files: Vec<(u64, u64, PathBuf)> = fs::read_dir(dir).into_iter().flatten().flatten().filter_map(|e| e.metadata().ok().map(|m| (m.last_write_time(), m.len(), e.path()))).collect();
    let mut total: u64 = files.iter().map(|f| f.1).sum();
    if total <= max { return total; }
    files.sort_by_key(|f| f.0);
    for (_, len, p) in files {
        if total <= keep { break; }
        if fs::remove_file(&p).is_ok() { total -= len; }
    }
    total
}

/// L'avancement d'une mise en cache demandée.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct Progress {
    pub done: usize,
    /// 0 tant que les dossiers sont parcourus.
    pub total: usize,
    pub finished: bool,
    /// Toutes les images n'entraient pas sous la limite : les dernières ont été laissées.
    pub full: bool,
}

impl Progress {
    pub fn line(&self) -> String {
        format!("{}|{}|{}|{}", self.done, self.total, self.finished as u8, self.full as u8)
    }

    pub fn parse(text: &str) -> Option<Progress> {
        let mut f = text.trim().split('|');
        let p = Progress { done: f.next()?.parse().ok()?, total: f.next()?.parse().ok()?, finished: f.next()? == "1", full: f.next()? == "1" };
        f.next().is_none().then_some(p)
    }

    /// Encore en cours ? `age` : le temps écoulé depuis sa dernière écriture (un programme tué ne dit jamais qu'il a fini).
    pub fn running(&self, age: Duration) -> bool { !self.finished && age < SILENT }

    /// Ce que l'interface en dit.
    pub fn text(&self, running: bool) -> String {
        match (running, self.finished) {
            (true, _) if self.total == 0 => "Recherche des fichiers…".into(),
            (true, _) => format!("{} sur {} fichiers", self.done, self.total),
            (false, false) => format!("Interrompue à {} sur {} fichiers", self.done, self.total),
            (false, true) if self.full => format!("{} fichiers préparés, puis limite atteinte", self.done),
            (false, true) if self.done == 0 => "Tout était déjà prêt".into(),
            (false, true) => format!("{} fichiers préparés", self.done),
        }
    }
}

pub fn write_progress(path: &Path, p: &Progress) -> io::Result<()> {
    if let Some(d) = path.parent() { fs::create_dir_all(d)?; }
    fs::write(path, p.line())
}

/// Le dernier avancement écrit, et s'il est encore en cours.
pub fn read_progress(path: &Path) -> Option<(Progress, bool)> {
    let p = Progress::parse(&fs::read_to_string(path).ok()?)?;
    let age = fs::metadata(path).and_then(|m| m.modified()).ok().and_then(|t| SystemTime::now().duration_since(t).ok()).unwrap_or(SILENT);
    Some((p, p.running(age)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unknown_limit_falls_back_to_the_default() {
        assert_eq!(limit_from("2048\n"), 2048);
        for bad in ["", "abc", "0", "300", "999999"] { assert_eq!(limit_from(bad), DEFAULT_MB, "{bad}"); }
        assert!(LIMITS_MB.contains(&DEFAULT_MB));
        assert!(keep_bytes(1000) < 1000 && keep_bytes(1000) >= 800);
    }

    #[test]
    fn the_oldest_thumbnails_leave_when_the_cache_is_full() {
        let d = std::env::temp_dir().join(format!("oxyde-thumbstore-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        for n in ["a", "b", "c", "d"] {
            fs::write(d.join(n), [0u8; 100]).unwrap();
            std::thread::sleep(Duration::from_millis(30));
        }
        assert_eq!(usage(&d), (4, 400));
        assert_eq!(prune(&d, 400, 200), 400, "pas plein : rien ne part");
        assert_eq!(prune(&d, 300, 200), 200);
        assert!(!d.join("a").exists() && !d.join("b").exists() && d.join("c").exists() && d.join("d").exists());
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn progress_survives_the_file_and_a_killed_run_is_not_running() {
        let p = Progress { done: 12, total: 40, finished: false, full: false };
        assert_eq!(Progress::parse(&p.line()), Some(p));
        assert_eq!(Progress::parse("1|2|3"), None);
        assert_eq!(Progress::parse("x|2|0|0"), None);
        assert!(p.running(Duration::from_secs(1)) && !p.running(Duration::from_secs(60)));
        assert!(!Progress { finished: true, ..p }.running(Duration::ZERO));
        assert_eq!(p.text(true), "12 sur 40 fichiers");
        assert_eq!(p.text(false), "Interrompue à 12 sur 40 fichiers");
        assert_eq!(Progress::default().text(true), "Recherche des fichiers…");
        assert_eq!(Progress { done: 0, total: 0, finished: true, full: false }.text(false), "Tout était déjà prêt");
        assert_eq!(Progress { done: 9, total: 9, finished: true, full: true }.text(false), "9 fichiers préparés, puis limite atteinte");
    }
}
