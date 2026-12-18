//! `rust-explorer --cache-thumbs` : prépare d'avance les vignettes des images, vidéos, PDF et documents du disque système (le profil de l'utilisateur
//! d'abord : si le cache se remplit, ce sont ses images qui y sont), à la demande (bouton du module dans Oxyde, qui en suit
//! l'avancement). Jamais le réseau ni un dossier synchronisé (OneDrive, Nextcloud…) : les parcourir coûterait du trafic ou des
//! téléchargements. Sans cela une vignette n'entre dans le cache que lorsqu'on l'affiche. Sans fenêtre ; s'arrête quand tout
//! est fait ou quand le cache est plein : ici le nettoyage ne ferait que remplacer des vignettes préparées par d'autres.
use std::{fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Arc, Mutex, atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}}, time::Duration};
use oxyde_common::{guard::{LockExt, ResultExt}, thumbstore::{self, Progress}};

/// Un dossier à parcourir ? Ni caché, ni système, ni lien vers ailleurs, ni dossier technique (`.git`, `node_modules`) :
/// leurs images ne sont pas celles qu'on feuillette.
pub(crate) fn worth_walking(name: &str, attr: u32) -> bool {
    attr & (0x2 | 0x4 | 0x400) == 0 && !name.starts_with('.') && !name.eq_ignore_ascii_case("node_modules")
}

/// Un fichier dont le contenu est sur ce disque ? (lire un fichier « en ligne seulement » le téléchargerait)
pub(crate) fn on_this_disk(attr: u32) -> bool {
    attr & (0x1000 | 0x4_0000 | 0x40_0000) == 0 // OFFLINE | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS
}

/// Le journal que le client Nextcloud (ou ownCloud) pose à la racine d'un dossier qu'il synchronise : il le signale même
/// quand Windows ne le connaît pas comme dossier synchronisé (synchronisation classique, sans fichiers virtuels).
pub(crate) fn sync_marker(name: &str) -> bool {
    let n = name.to_ascii_lowercase();
    (n.starts_with(".sync_") || n.starts_with("._sync_")) && n.ends_with(".db") || n == ".owncloudsync.log"
}

/// `dir` est-il l'un des dossiers `skip`, ou dedans ? (sans casse, sur des composants entiers)
pub(crate) fn within(dir: &Path, skip: &[PathBuf]) -> bool {
    let low = |p: &Path| PathBuf::from(p.to_string_lossy().to_lowercase());
    let dir = low(dir);
    skip.iter().any(|s| dir.starts_with(low(s)))
}

/// Les fichiers à vignette sous `dir` qui ne l'ont pas encore, au plus `most` en tout dans `out` ; les dossiers `skip` et
/// les dossiers synchronisés ou distants sont laissés.
fn images(dir: &Path, most: usize, skip: &[PathBuf], out: &mut Vec<PathBuf>) {
    if within(dir, skip) || crate::skip_sizes(dir) { return; }
    let Ok(rd) = fs::read_dir(dir) else { return };
    let entries: Vec<_> = rd.flatten().collect();
    if entries.iter().any(|e| sync_marker(&e.file_name().to_string_lossy())) { return; }
    for e in entries {
        if out.len() >= most { return; }
        let (Ok(m), name) = (e.metadata(), e.file_name().to_string_lossy().into_owned()) else { continue };
        let p = e.path();
        if m.is_dir() {
            if worth_walking(&name, m.file_attributes()) { images(&p, most, skip, out); }
        } else if on_this_disk(m.file_attributes()) && crate::sh::thumb_wanted(&p) {
            out.push(p);
        }
    }
}

#[derive(Default)]
struct Shared { done: AtomicUsize, total: AtomicUsize, full: AtomicBool }

impl Shared {
    fn progress(&self, finished: bool) -> Progress {
        Progress { done: self.done.load(Relaxed), total: self.total.load(Relaxed), finished, full: self.full.load(Relaxed) }
    }
}

fn work(shared: &Arc<Shared>) {
    let room = crate::sh::thumb_room();
    let mut todo = Vec::new();
    let var = |name: &str| std::env::var_os(name).map(PathBuf::from);
    let drive = PathBuf::from(format!(r"{}\", std::env::var("SystemDrive").unwrap_or_else(|_| "C:".into())));
    // Windows n'a que ses propres images (des dizaines de milliers d'icônes et de fonds) : elles rempliraient le cache pour rien
    let mut skip: Vec<PathBuf> = var("SystemRoot").into_iter().collect();
    if let Some(home) = var("USERPROFILE") {
        images(&home, room + 1, &skip, &mut todo);
        skip.push(home);
    }
    images(&drive, room + 1, &skip, &mut todo);
    shared.full.store(todo.len() > room, Relaxed);
    todo.truncate(room);
    shared.total.store(todo.len(), Relaxed);
    let todo = Arc::new(Mutex::new(todo));
    let workers: Vec<_> = ["precache#2", "precache#3", "precache#4", "precache#5"].into_iter().filter_map(|name| {
        let (todo, shared) = (todo.clone(), shared.clone());
        oxyde_common::guard::spawn("rx", name, move || {
            crate::background_thread(); // lancé pendant qu'on travaille : priorité processeur et disque basses
            loop {
                let Some(p) = todo.lock_safe().pop() else { return };
                // une extension du shell qui panique sur une image ne doit pas arrêter les autres
                crate::guard("precache", || crate::sh::cache_thumb(&p));
                shared.done.fetch_add(1, Relaxed);
            }
        }).ok()
    }).collect();
    for w in workers { let _ = w.join(); }
}

pub fn run() {
    let Some(state) = thumbstore::progress_file() else { return };
    // une seule à la fois : un second clic ne double pas le travail
    if thumbstore::read_progress(&state).is_some_and(|(_, running)| running) { return; }
    let shared = Arc::new(Shared::default());
    let tell = |finished: bool| { thumbstore::write_progress(&state, &shared.progress(finished)).log_err("rx", "avancement de la mise en cache des vignettes"); };
    tell(false);
    let worker = { let shared = shared.clone(); oxyde_common::guard::spawn("rx", "precache#1", move || work(&shared)) };
    // ce thread ne fait qu'écrire l'avancement : Oxyde tient la mise en cache pour arrêtée s'il se tait
    while worker.as_ref().is_ok_and(|w| !w.is_finished()) {
        tell(false);
        std::thread::sleep(Duration::from_millis(250));
    }
    tell(true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn technical_and_online_only_content_is_left_alone() {
        assert!(worth_walking("Vacances 2024", 0x10));
        for (name, attr) in [(".git", 0x10), ("node_modules", 0x10), ("Caché", 0x12), ("Système", 0x14), ("Jonction", 0x410)] {
            assert!(!worth_walking(name, attr), "{name}");
        }
        assert!(on_this_disk(0x20));
        assert!(!on_this_disk(0x1000) && !on_this_disk(0x40_0000) && !on_this_disk(0x4_0000));
    }

    #[test]
    fn the_walk_stops_at_the_room_left_in_the_cache() {
        let d = std::env::temp_dir().join(format!("rx-precache-{}", std::process::id()));
        fs::create_dir_all(d.join("sous").join(".git")).unwrap();
        for f in ["a.jpg", "b.pdf", "notes.txt", r"sous\c.mp4", r"sous\.git\d.jpg"] { fs::write(d.join(f), "x").unwrap(); }
        let mut all = Vec::new();
        images(&d, 100, &[], &mut all);
        let mut names: Vec<String> = all.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        names.sort();
        assert_eq!(names, ["a.jpg", "b.pdf", "c.mp4"]);
        let mut two = Vec::new();
        images(&d, 2, &[], &mut two);
        assert_eq!(two.len(), 2);
        let mut none = Vec::new();
        images(&d, 100, &[d.join("SOUS")], &mut none);
        assert_eq!(none.len(), 2, "un dossier écarté n'est pas parcouru");
        fs::write(d.join(".sync_0a1b2c3d4e5f.db"), "x").unwrap();
        none.clear();
        images(&d, 100, &[], &mut none);
        assert!(none.is_empty(), "un dossier que Nextcloud synchronise est laissé");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn synced_and_excluded_folders_are_recognised() {
        for n in [".sync_0a1b2c3d4e5f.db", "._sync_0a1b2c3d4e5f.db", ".owncloudsync.log", ".SYNC_AB.DB"] { assert!(sync_marker(n), "{n}"); }
        for n in ["sync.db", ".sync_notes.txt", "photo.jpg"] { assert!(!sync_marker(n), "{n}"); }
        let skip = [PathBuf::from(r"C:\Windows"), PathBuf::from(r"C:\Users\moi")];
        assert!(within(Path::new(r"c:\windows\Web\Wallpaper"), &skip) && within(Path::new(r"C:\Users\moi"), &skip));
        assert!(!within(Path::new(r"C:\WindowsApps"), &skip) && !within(Path::new(r"C:\Users\moi2\Pictures"), &skip) && !within(Path::new(r"C:\"), &skip));
    }

    #[test]
    fn the_progress_tells_what_is_done_and_whether_the_cache_filled_up() {
        let s = Shared::default();
        s.total.store(40, Relaxed);
        s.done.store(12, Relaxed);
        assert_eq!(s.progress(false), Progress { done: 12, total: 40, finished: false, full: false });
        s.full.store(true, Relaxed);
        assert_eq!(s.progress(true), Progress { done: 12, total: 40, finished: true, full: true });
    }
}
