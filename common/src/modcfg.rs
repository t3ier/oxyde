//! Réglages des modules, lus et écrits dans les MÊMES fichiers que ceux que lisent les programmes (gestionnaire des
//! tâches, explorateur). L'application Oxyde les présente dans la page de chaque module (docs/CHARTE.md, NAV-2) ; un
//! programme qui tourne relit ses fichiers (au plus une fois par seconde) ou à son prochain lancement : chaque réglage dit
//! lequel (`Quand`).
//!
//! Les formats vivent ici, en fonctions pures (`parse`, `apply`) testées sur des dossiers temporaires : aucun test ne
//! touche aux vrais fichiers de l'utilisateur. Le thème clair/sombre reste dans `style.rs`, qui le lit déjà : l'application appelle `set_theme_mode`.
use std::{
    fs, io,
    path::{Path, PathBuf},
};

/// Quand un réglage agit sur le programme qui le lit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Quand {
    /// Le programme relit le fichier lui-même (au plus une fois par seconde) ou sur le message `changed_msg()`.
    Direct,
    /// Le fichier n'est lu qu'au démarrage du programme.
    ProchainLancement,
}

// ---- Lecture clé=valeur, sans rien perdre du reste du fichier -----------------------------------------------------------

/// La valeur de `key` dans un texte `clé=valeur` (une paire par ligne ; la première occurrence gagne).
pub fn kv_get<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.trim_end_matches('\r'))
}

/// Le texte avec `key=val` : la ligne existante est remplacée, sinon la paire est ajoutée en fin ; toutes les autres lignes
/// (clés inconnues, règles, position de fenêtre) sont gardées telles quelles. Les doublons de `key` sont supprimés.
pub fn kv_set(text: &str, key: &str, val: &str) -> String {
    let mut out = String::with_capacity(text.len() + key.len() + val.len() + 2);
    let mut done = false;
    for l in text.lines() {
        if l.split_once('=').is_some_and(|(k, _)| k == key) {
            if !done {
                out += &format!("{key}={val}\n");
                done = true;
            }
        } else {
            out += l;
            out.push('\n');
        }
    }
    if !done {
        out += &format!("{key}={val}\n");
    }
    out
}

/// Un fichier lu comme texte ; un fichier absent, illisible ou qui n'est pas de l'UTF-8 donne `None` (= les valeurs par défaut).
fn read(p: &Path) -> Option<String> {
    fs::read_to_string(p).ok()
}

fn write(p: &Path, text: &str) -> io::Result<()> {
    if let Some(d) = p.parent() {
        fs::create_dir_all(d)?;
    }
    crate::atomic::write(p, text)
}

/// Un marqueur : le fichier existe = activé (il se pose avec « 1 », s'enlève).
fn marker_set(p: &Path, on: bool) -> io::Result<()> {
    if on { write(p, "1") } else { fs::remove_file(p).or_else(|e| if e.kind() == io::ErrorKind::NotFound { Ok(()) } else { Err(e) }) }
}

// ---- Où sont les fichiers -----------------------------------------------------------------------------------------------

/// Les dossiers de réglages : injectés, pour que les tests (et l'aperçu hors écran) n'atteignent jamais ceux de l'utilisateur.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `%ProgramData%\Oxyde` : thème (voir `style.rs`).
    pub data: PathBuf,
    /// `%APPDATA%` : réglages par utilisateur du gestionnaire des tâches et de l'explorateur.
    pub appdata: PathBuf,
}

impl Paths {
    /// Les vrais dossiers du système (les variables d'environnement, relues à chaque appel).
    pub fn system() -> Paths {
        let var = |k: &str, d: &str| PathBuf::from(std::env::var_os(k).unwrap_or_else(|| d.into()));
        Paths { data: var("ProgramData", r"C:\ProgramData").join("Oxyde"), appdata: var("APPDATA", "") }
    }
    /// Tout sous `root` (tests, aperçu).
    pub fn under(root: &Path) -> Paths {
        Paths { data: root.join("pd").join("Oxyde"), appdata: root.join("appdata") }
    }
}

/// Efface les données d'usage et de réglage des programmes Oxyde (`%APPDATA%\Oxyde`, `rtaskmgr`, `rust-explorer`, et les
/// fichiers de style et de thème de `%ProgramData%\Oxyde`). Modules activés, journaux (`install.log`) et programmes restent.
/// Rend le nombre d'éléments effacés.
pub fn erase_user_data(p: &Paths) -> io::Result<usize> {
    let mut n = 0;
    let mut rm = |path: &Path| -> io::Result<()> {
        let r = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        match r {
            Ok(()) => { n += 1; Ok(()) }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    };
    for d in ["Oxyde", "rtaskmgr", "rust-explorer"] {
        rm(&p.appdata.join(d))?;
    }
    for f in ["style.txt", "colors.txt", "themes.txt", "theme.txt"] {
        rm(&p.data.join(f))?;
    }
    Ok(n)
}

// ---- Gestionnaire des tâches (rtaskmgr-win32) ---------------------------------------------------------------------------

/// `%APPDATA%\rtaskmgr\settings.ini`.
pub fn taskmgr_file(p: &Paths) -> PathBuf {
    p.appdata.join("rtaskmgr").join("settings.ini")
}

/// Les seuils d'alerte vont de 50 à 100 % (90 par défaut).
pub const ALERT_MIN: u8 = 50;
pub const ALERT_MAX: u8 = 100;
pub const ALERT_DEFAULT: u8 = 90;
pub const ALERT_KEYS: [&str; 3] = ["alert_cpu", "alert_gpu", "alert_ram"];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Alert {
    pub on: bool,
    pub pct: u8,
}

/// Ce que l'application règle dans `settings.ini` : le programme écrit aussi la position de sa fenêtre, ses règles, etc.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TaskMgr {
    /// Faux (par défaut) : la croix cache la fenêtre, le programme continue dans la zone de notification.
    pub quit_on_close: bool,
    /// Page « Processeur » : la grille de tous les cœurs logiques.
    pub cores: bool,
    /// Alertes de saturation : processeur, processeur graphique, mémoire.
    pub alerts: [Alert; 3],
    /// Lire la température du processeur graphique même hors de sa page (peut réveiller la carte d'un portable).
    pub gpu_temp_always: bool,
}

impl Default for TaskMgr {
    fn default() -> Self {
        TaskMgr { quit_on_close: false, cores: false, alerts: [Alert { on: false, pct: ALERT_DEFAULT }; 3], gpu_temp_always: false }
    }
}

impl TaskMgr {
    /// Lit un `settings.ini` : une valeur manquante ou en désordre donne celle par défaut, jamais une erreur.
    pub fn parse(text: &str) -> TaskMgr {
        let mut s = TaskMgr::default();
        let on = |k: &str| kv_get(text, k).map(|v| v.trim() == "1");
        s.quit_on_close = on("quit_on_close").unwrap_or(false);
        s.cores = on("cores").unwrap_or(false);
        s.gpu_temp_always = on("gputemp").unwrap_or(false);
        for (a, k) in s.alerts.iter_mut().zip(ALERT_KEYS) {
            if let Some((o, pct)) = kv_get(text, k).and_then(|v| v.split_once('|')) {
                a.on = o.trim() == "1";
                a.pct = pct.trim().parse::<i32>().map_or(ALERT_DEFAULT, |p| p.clamp(ALERT_MIN as i32, ALERT_MAX as i32) as u8);
            }
        }
        s
    }

    /// `text` avec ces réglages : les autres lignes du fichier restent intactes.
    pub fn apply(&self, text: &str) -> String {
        let b = |v: bool| if v { "1" } else { "0" };
        let mut t = kv_set(text, "quit_on_close", b(self.quit_on_close));
        t = kv_set(&t, "cores", b(self.cores));
        t = kv_set(&t, "gputemp", b(self.gpu_temp_always));
        for (a, k) in self.alerts.iter().zip(ALERT_KEYS) {
            t = kv_set(&t, k, &format!("{}|{}", b(a.on), a.pct.clamp(ALERT_MIN, ALERT_MAX)));
        }
        t
    }
}

pub fn taskmgr(p: &Paths) -> TaskMgr {
    read(&taskmgr_file(p)).map_or_else(TaskMgr::default, |t| TaskMgr::parse(&t))
}

pub fn set_taskmgr(p: &Paths, s: &TaskMgr) -> io::Result<()> {
    let f = taskmgr_file(p);
    let text = s.apply(&read(&f).unwrap_or_default());
    write(&f, &text)
}

/// Lancer au démarrage de Windows : la tâche planifiée `rtaskmgr-boot` (créée à l'activation du module, démarrage masqué dans la
/// zone de notification, avec `--tray`). L'ancienne valeur `RTaskMgr` de la clé Run est encore lue et retirée au premier changement.
pub const AUTOSTART_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";
pub const AUTOSTART_NAME: &str = "RTaskMgr";
pub const AUTOSTART_TASK: &str = "rtaskmgr-boot";

fn schtasks(args: &[&str]) -> Option<(bool, String)> {
    let o = crate::exec::run_hidden("schtasks", args).ok()?;
    Some((o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()))
}

/// Vrai si la tâche existe et n'est pas désactivée (le XML ne dépend pas de la langue de Windows).
pub fn task_xml_enabled(xml: &str) -> bool {
    !xml.contains("<Enabled>false</Enabled>")
}

pub fn taskmgr_autostart() -> bool {
    let task = schtasks(&["/query", "/tn", AUTOSTART_TASK, "/xml"]).is_some_and(|(ok, xml)| ok && task_xml_enabled(&xml));
    task || crate::reg::get_text(&crate::reg::user_path(AUTOSTART_KEY), AUTOSTART_NAME).is_some()
}

pub fn set_taskmgr_autostart(on: bool, exe: &Path) -> bool {
    let key = crate::reg::user_path(AUTOSTART_KEY);
    let has_task = schtasks(&["/query", "/tn", AUTOSTART_TASK]).is_some_and(|(ok, _)| ok);
    if has_task {
        let ok = schtasks(&["/change", "/tn", AUTOSTART_TASK, if on { "/enable" } else { "/disable" }]).is_some_and(|(ok, _)| ok);
        if ok {
            crate::reg::delete_value(&key, AUTOSTART_NAME); // un seul mécanisme : jamais deux lancements
        }
        return ok;
    }
    if on { crate::reg::set_text(&key, AUTOSTART_NAME, 1, &format!("\"{}\" --tray", exe.display())) } else { crate::reg::delete_value(&key, AUTOSTART_NAME) }
}

// ---- Explorateur (rust-explorer) ----------------------------------------------------------------------------------------

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Explorer {
    /// Dossiers avant les fichiers : l'absence de `%APPDATA%\rust-explorer\folders-mixed`.
    pub folders_first: bool,
    /// `%APPDATA%\rust-explorer\group-by-date`.
    pub group_by_date: bool,
    /// `show-hidden` : les éléments masqués sont listés (atténués).
    pub show_hidden: bool,
    /// `show-system` : les fichiers protégés du système sont listés.
    pub show_system: bool,
    /// `hide-extensions` : les noms de fichiers s'affichent sans leur extension.
    pub hide_ext: bool,
    /// `thumb-cache-mb` : la limite du cache disque des vignettes, en Mo.
    pub thumb_cache_mb: u32,
}

impl Default for Explorer {
    fn default() -> Self {
        Explorer { folders_first: true, group_by_date: false, show_hidden: false, show_system: false, hide_ext: false, thumb_cache_mb: crate::thumbstore::DEFAULT_MB }
    }
}

/// La limite du cache des vignettes, seule : l'explorateur la relit à chaque vignette gardée.
pub fn thumb_cache_mb(p: &Paths) -> u32 {
    read(&p.appdata.join("rust-explorer").join("thumb-cache-mb")).map_or(crate::thumbstore::DEFAULT_MB, |t| crate::thumbstore::limit_from(&t))
}

pub fn explorer(p: &Paths) -> Explorer {
    let rx = p.appdata.join("rust-explorer");
    Explorer { folders_first: !rx.join("folders-mixed").exists(), group_by_date: rx.join("group-by-date").exists(), show_hidden: rx.join("show-hidden").exists(), show_system: rx.join("show-system").exists(), hide_ext: rx.join("hide-extensions").exists(), thumb_cache_mb: thumb_cache_mb(p) }
}

pub fn set_explorer(p: &Paths, e: &Explorer) -> io::Result<()> {
    let rx = p.appdata.join("rust-explorer");
    marker_set(&rx.join("folders-mixed"), !e.folders_first)?;
    marker_set(&rx.join("show-hidden"), e.show_hidden)?;
    marker_set(&rx.join("show-system"), e.show_system)?;
    marker_set(&rx.join("hide-extensions"), e.hide_ext)?;
    write(&rx.join("thumb-cache-mb"), &e.thumb_cache_mb.to_string())?;
    marker_set(&rx.join("group-by-date"), e.group_by_date)
}

// ---- Prévenir les programmes --------------------------------------------------------------------------------------------

/// Le message que l'application diffuse après un changement de réglage d'un module : les programmes relisent
/// leurs fichiers et se redessinent sans attendre.
pub fn changed_msg() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let n: Vec<u16> = "OxydeModuleSettingsChanged\0".encode_utf16().collect();
            let m = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(n.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

pub fn notify() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW};
    unsafe { PostMessageW(HWND_BROADCAST, changed_msg(), 0, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Un dossier temporaire neuf par test (jamais les fichiers de l'utilisateur).
    fn temp(name: &str) -> Paths {
        let root = std::env::temp_dir().join(format!("oxyde-modcfg-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Paths::under(&root)
    }

    #[test]
    fn erasing_user_data_keeps_logs_and_other_apps_files() {
        let t = temp("erase");
        for f in [t.appdata.join("Oxyde").join("a.txt"), t.appdata.join("rtaskmgr").join("settings.ini"), t.appdata.join("other-app.txt"), t.data.join("style.txt"), t.data.join("install.log")] {
            write(&f, "x").unwrap();
        }
        assert_eq!(erase_user_data(&t).unwrap(), 3);
        assert!(!t.appdata.join("Oxyde").exists() && !t.appdata.join("rtaskmgr").exists() && !t.data.join("style.txt").exists());
        assert!(t.appdata.join("other-app.txt").exists() && t.data.join("install.log").exists());
        assert_eq!(erase_user_data(&t).unwrap(), 0); // nothing left: not an error
    }

    #[test]
    fn kv_set_replaces_one_line_and_keeps_the_rest() {
        let t = "view=3\nquit_on_close=0\nrule=chrome.exe|50|60|lower|2\nx=10\n";
        let u = kv_set(t, "quit_on_close", "1");
        assert_eq!(u, "view=3\nquit_on_close=1\nrule=chrome.exe|50|60|lower|2\nx=10\n");
        assert_eq!(kv_get(&u, "rule"), Some("chrome.exe|50|60|lower|2"));
        assert_eq!(kv_set("", "a", "1"), "a=1\n");
        assert_eq!(kv_set("a=1\na=2\n", "a", "3"), "a=3\n", "les doublons disparaissent");
        assert_eq!(kv_get("k=v\r\n", "k"), Some("v"));
    }

    #[test]
    fn task_xml_is_enabled_unless_marked_disabled() {
        assert!(task_xml_enabled("<Settings><Enabled>true</Enabled></Settings>") && task_xml_enabled("<Settings></Settings>"));
        assert!(!task_xml_enabled("<Settings><Enabled>false</Enabled></Settings>"));
    }

    #[test]
    fn taskmgr_defaults_when_the_file_is_missing_or_junk() {
        assert_eq!(TaskMgr::parse(""), TaskMgr::default());
        assert_eq!(TaskMgr::parse("n'importe quoi\n\u{0}\u{1}==\nalert_cpu=zz\nalert_gpu=1|abc\nquit_on_close=oui"), {
            let mut d = TaskMgr::default();
            d.alerts[1].on = true; // « 1| » est lu, le seuil illisible reprend 90
            d
        });
        let p = temp("tm-missing");
        assert_eq!(taskmgr(&p), TaskMgr::default());
        // un fichier qui n'est pas de l'UTF-8 : les valeurs par défaut
        fs::create_dir_all(taskmgr_file(&p).parent().unwrap()).unwrap();
        fs::write(taskmgr_file(&p), [0xFF, 0xFE, 0x00, 0xD8]).unwrap();
        assert_eq!(taskmgr(&p), TaskMgr::default());
    }

    #[test]
    fn taskmgr_thresholds_are_clamped() {
        let s = TaskMgr::parse("alert_cpu=1|5\nalert_ram=0|500\n");
        assert_eq!((s.alerts[0].on, s.alerts[0].pct), (true, 50));
        assert_eq!((s.alerts[2].on, s.alerts[2].pct), (false, 100));
    }

    #[test]
    fn taskmgr_roundtrip_keeps_what_the_program_wrote() {
        let p = temp("tm-roundtrip");
        let f = taskmgr_file(&p);
        fs::create_dir_all(f.parent().unwrap()).unwrap();
        fs::write(&f, "view=2\npsort=5\ndesc=1\nx=150\ny=60\nw=1000\nh=740\ntheme=2\nrule=a.exe|50|60|lower|1\nfutur=inconnu\n").unwrap();
        let mut s = taskmgr(&p);
        assert_eq!(s, TaskMgr::default());
        s.quit_on_close = true;
        s.cores = true;
        s.gpu_temp_always = true;
        s.alerts[0] = Alert { on: true, pct: 75 };
        s.alerts[2] = Alert { on: true, pct: 95 };
        set_taskmgr(&p, &s).unwrap();
        assert_eq!(taskmgr(&p), s);
        let after = fs::read_to_string(&f).unwrap();
        for keep in ["view=2", "psort=5", "x=150", "w=1000", "theme=2", "rule=a.exe|50|60|lower|1", "futur=inconnu"] {
            assert!(after.lines().any(|l| l == keep), "{keep} perdu : {after}");
        }
        assert!(after.contains("alert_cpu=1|75") && after.contains("alert_gpu=0|90"));
        // le programme relit sans erreur ce que l'application a écrit : mêmes clés que store.rs
        assert!(["quit_on_close=1", "cores=1", "gputemp=1", "alert_ram=1|95"].iter().all(|k| after.contains(k)));
    }

    #[test]
    fn explorer_defaults_and_roundtrip() {
        let p = temp("rx");
        assert_eq!(explorer(&p), Explorer::default());
        let e = Explorer { folders_first: false, group_by_date: true, show_hidden: true, show_system: true, hide_ext: true, thumb_cache_mb: 2048 };
        set_explorer(&p, &e).unwrap();
        assert_eq!(explorer(&p), e);
        assert!(p.appdata.join("rust-explorer").join("folders-mixed").exists(), "dossiers mêlés = marqueur posé");
        set_explorer(&p, &Explorer::default()).unwrap();
        assert!(!p.appdata.join("rust-explorer").join("folders-mixed").exists());
        assert_eq!(explorer(&p), Explorer::default());
    }

    #[test]
    fn the_message_name_is_registered_once() {
        assert_ne!(changed_msg(), 0);
        assert_eq!(changed_msg(), changed_msg());
    }
}
