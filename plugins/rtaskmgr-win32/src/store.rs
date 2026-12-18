//! Réglages, règles et historique dans %APPDATA%\rtaskmgr (fichiers texte).
use std::{fs, io::Write, path::PathBuf};

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum RuleAct {
    Lower,  // baisser la priorité
    Notify, // notifier seulement
}

#[derive(Clone, PartialEq, Debug)]
pub struct Rule {
    pub proc: String, // nom du processus en minuscules
    pub cpu: f32,     // seuil, % de tous les cœurs
    pub secs: u32,    // secondes consécutives au-dessus du seuil
    pub act: RuleAct,
    pub hits: u32,
}

#[derive(Clone, Debug, PartialEq)]
pub struct Settings {
    pub view: usize,
    pub sort: usize,
    pub desc: bool,
    pub pos: (i32, i32),
    pub size: (u32, u32),
    pub quit_on_close: bool, // faux (défaut) : la croix cache la fenêtre, le programme continue dans la zone de notification
    pub cores: bool,         // page CPU : grille de tous les cœurs logiques
    pub limits: [crate::alert::Limit; 3], // alertes de saturation : CPU, GPU, RAM (désactivées par défaut)
    pub theme: u8, // 0 clair, 1 sombre, 2 comme le système
    pub gpu_temp_always: bool, // lire aussi la température GPU hors de la page GPU (peut réveiller la carte d'un portable)
    pub rules: Vec<Rule>,
    pub colw: Vec<(String, usize, u32)>, // largeurs de colonnes choisies : (page, colonne, px logiques)
}

impl Default for Settings {
    fn default() -> Self {
        Self { view: 0, sort: 2, desc: true, pos: (150, 60), size: (1000, 740), quit_on_close: false, cores: false, limits: [crate::alert::Limit { on: false, pct: crate::alert::DEFAULT_PCT }; 3], theme: 2, gpu_temp_always: false, rules: vec![], colw: vec![] }
    }
}

pub fn dir() -> PathBuf {
    // aperçu (captures) : jamais les réglages ni l'historique de l'utilisateur
    if std::env::var_os("OXYDE_PREVIEW").is_some() {
        return std::env::temp_dir().join("oxyde-preview-rtaskmgr");
    }
    oxyde_common::paths::appdata("rtaskmgr").unwrap_or_else(|| std::env::temp_dir().join("rtaskmgr"))
}

pub fn render(s: &Settings) -> String {
    let mut t = format!(
        "view={}\npsort={}\ndesc={}\nx={}\ny={}\nw={}\nh={}\nquit_on_close={}\ncores={}\ntheme={}\ngputemp={}\n",
        s.view, s.sort, s.desc as u8, s.pos.0, s.pos.1, s.size.0, s.size.1, s.quit_on_close as u8, s.cores as u8, s.theme, s.gpu_temp_always as u8
    );
    for (k, l) in ["cpu", "gpu", "ram"].iter().zip(&s.limits) {
        t += &format!("alert_{k}={}|{}\n", l.on as u8, l.pct);
    }
    for (p, i, w) in &s.colw {
        t += &format!("colw={p}|{i}|{w}\n");
    }
    for r in &s.rules {
        t += &format!("rule={}|{}|{}|{}|{}\n", r.proc, r.cpu, r.secs, if r.act == RuleAct::Lower { "lower" } else { "notify" }, r.hits);
    }
    t
}

pub fn parse(text: &str) -> Settings {
    let mut s = Settings::default();
    for line in text.lines() {
        let Some((k, v)) = line.split_once('=') else { continue };
        match k {
            "view" => s.view = v.parse().unwrap_or(s.view),
            "psort" => s.sort = v.parse().unwrap_or(s.sort), // le « sort » de la v1 avait un autre sens : ignoré
            "desc" => s.desc = v == "1",
            "x" => s.pos.0 = v.parse().unwrap_or(s.pos.0),
            "y" => s.pos.1 = v.parse().unwrap_or(s.pos.1),
            "w" => s.size.0 = v.parse().unwrap_or(s.size.0),
            "h" => s.size.1 = v.parse().unwrap_or(s.size.1),
            "quit_on_close" => s.quit_on_close = v == "1",
            "cores" => s.cores = v == "1",
            "alert_cpu" | "alert_gpu" | "alert_ram" => {
                if let Some((on, pct)) = v.split_once('|') {
                    let i = ["alert_cpu", "alert_gpu", "alert_ram"].iter().position(|x| *x == k).unwrap_or(0);
                    s.limits[i] = crate::alert::Limit { on: on == "1", pct: crate::alert::clamp_pct(pct.parse().unwrap_or(90)) };
                }
            }
            "theme" => s.theme = v.parse().unwrap_or(2).min(2),
            "gputemp" => s.gpu_temp_always = v == "1",
            "colw" => {
                let p: Vec<&str> = v.split('|').collect();
                if let [page, i, w] = p[..] && let (Ok(i), Ok(w)) = (i.parse(), w.parse()) {
                    s.colw.push((page.to_string(), i, w));
                }
            }
            "rule" => {
                let p: Vec<&str> = v.split('|').collect();
                if let [name, cpu, secs, act, hits] = p[..]
                    && let (Ok(cpu), Ok(secs)) = (cpu.parse(), secs.parse()) {
                        s.rules.push(Rule {
                            proc: name.to_string(),
                            cpu,
                            secs,
                            act: if act == "lower" { RuleAct::Lower } else { RuleAct::Notify },
                            hits: hits.parse().unwrap_or(0),
                        });
                    }
            }
            _ => {}
        }
    }
    // garde-fou contre un fichier corrompu : fenêtre ni minuscule ni hors écran
    s.size = (s.size.0.clamp(640, 4000), s.size.1.clamp(480, 3000));
    s.pos = (s.pos.0.clamp(-200, 6000), s.pos.1.clamp(-50, 4000));
    s
}

pub fn load() -> Settings {
    fs::read_to_string(dir().join("settings.ini")).map(|t| parse(&t)).unwrap_or_default()
}

/// Les réglages que l'application Oxyde écrit dans le fichier pendant que ce programme tourne (alertes, fermeture, température
/// du GPU) : relus ici, sinon la prochaine sauvegarde de la fenêtre les écraserait par les valeurs gardées en mémoire.
pub fn refresh_external(s: &mut Settings) {
    // appelé chaque seconde : le fichier n'est relu que s'il a changé
    static SEEN: std::sync::Mutex<Option<std::time::SystemTime>> = std::sync::Mutex::new(None);
    let path = dir().join("settings.ini");
    let stamp = fs::metadata(&path).and_then(|m| m.modified()).ok();
    {
        let mut seen = oxyde_common::guard::LockExt::lock_safe(&SEEN);
        if stamp.is_some() && *seen == stamp {
            return;
        }
        *seen = stamp;
    }
    if let Ok(t) = fs::read_to_string(path) {
        let d = parse(&t);
        (s.quit_on_close, s.limits, s.gpu_temp_always) = (d.quit_on_close, d.limits, d.gpu_temp_always);
    }
}

pub fn save(s: &Settings) {
    let _ = fs::create_dir_all(dir());
    oxyde_common::guard::ResultExt::log_err(oxyde_common::atomic::write(&dir().join("settings.ini"), render(s)), "rtaskmgr", "settings.ini");
}

// ---------- historique : une ligne par minute, champs séparés par ';' ----------
fn hist_path() -> PathBuf {
    dir().join("history.csv")
}

pub fn append_history(line: &str) {
    let _ = fs::create_dir_all(dir());
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(hist_path()) {
        let _ = writeln!(f, "{line}");
    }
    // résident pendant des semaines : une ligne par minute, on coupe à 7 jours environ une fois par jour
    static APPENDS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if APPENDS.fetch_add(1, std::sync::atomic::Ordering::Relaxed) % 1440 == 1439 {
        trim_history(10_080);
    }
}

/// Garde les `max` dernières lignes du fichier (≈ 7 jours pour max = 10080).
pub fn trim_history(max: usize) {
    let Ok(t) = fs::read_to_string(hist_path()) else { return };
    let lines: Vec<&str> = t.lines().collect();
    if lines.len() > max {
        oxyde_common::guard::ResultExt::log_err(oxyde_common::atomic::write(&hist_path(), lines[lines.len() - max..].join("\n") + "\n"), "rtaskmgr", "history.csv");
    }
}

fn read_tail(path: &std::path::Path, bytes: u64) -> String {
    use std::io::{Read, Seek, SeekFrom};
    let Ok(mut f) = fs::File::open(path) else { return String::new() };
    let len = f.metadata().map_or(0, |m| m.len());
    let start = len.saturating_sub(bytes);
    let mut b = Vec::new();
    if f.seek(SeekFrom::Start(start)).and_then(|_| f.read_to_end(&mut b)).is_err() {
        return String::new();
    }
    let t = String::from_utf8_lossy(&b).into_owned();
    // la première ligne lue peut être coupée : on la jette si on n'est pas au début du fichier
    if start > 0 { t.split_once('\n').map(|x| x.1.to_string()).unwrap_or_default() } else { t }
}

/// Les `limit` dernières entrées, les plus récentes en haut.
pub fn read_history(limit: usize) -> Vec<Vec<String>> {
    // seule la fin du fichier compte : une ligne fait ~100 octets, on n'en lit pas plus qu'il n'en faut
    let t = read_tail(&hist_path(), (limit as u64 + 1) * 160);
    t.lines().rev().take(limit).map(|l| l.split(';').map(str::to_string).collect()).filter(|r: &Vec<String>| r.len() >= 6).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn settings_roundtrip() {
        let mut s = Settings::default();
        s.view = 3;
        s.sort = 5;
        s.theme = 1;
        s.gpu_temp_always = true;
        s.desc = false;
        s.quit_on_close = true;
        s.cores = true;
        s.limits[1] = crate::alert::Limit { on: true, pct: 75 };
        s.rules.push(Rule { proc: "chrome.exe".into(), cpu: 50.0, secs: 60, act: RuleAct::Lower, hits: 2 });
        assert_eq!(parse(&render(&s)), s);
    }

    #[test]
    fn the_tail_of_a_file_starts_on_a_whole_line() {
        let f = std::env::temp_dir().join(format!("oxyde-tail-{}.csv", std::process::id()));
        fs::write(&f, "aaaa;1\nbbbb;2\ncccc;3\n").unwrap();
        assert_eq!(read_tail(&f, 1000), "aaaa;1\nbbbb;2\ncccc;3\n");
        assert_eq!(read_tail(&f, 10), "cccc;3\n"); // « bb;2\n » coupée : jetée
        let _ = fs::remove_file(&f);
    }

    #[test]
    fn defaults_run_in_background_and_alerts_are_off() {
        let s = Settings::default();
        assert!(!s.quit_on_close && !s.cores);
        assert!(s.limits.iter().all(|l| !l.on && l.pct == 90));
        let l = parse("alert_cpu=1|5").limits[0];
        assert!(l.on && l.pct == 50);
    }

    #[test]
    fn garbage_is_clamped_and_ignored() {
        let s = parse("w=1\nh=99999\nx=-99999\nrule=bad\nnonsense\nview=abc");
        assert_eq!(s.size, (640, 3000));
        assert_eq!(s.pos.0, -200);
        assert!(s.rules.is_empty());
        assert_eq!(s.view, 0);
    }
}
