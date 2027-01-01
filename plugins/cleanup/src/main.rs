// cleanup                       lists what can be cleaned (nothing is modified), same as --items
// cleanup --items               one line per cleanable item: id|category|order|title|detail|risk (0-1)|bytes|files
//                               (an item with nothing to free is not listed)
// cleanup --clean <id>…         deletes the content of those items; one `ok|id|bytes|files|skipped` line each, then `total|bytes|files`
//
// DEFINITIVE: unlike debloat there is nothing to undo, deleted files do not go to the Recycle Bin (that is the point).
// Only well-known caches and temporary files, each under a root computed from the environment, never a user document.
// Safety rules: the root itself is kept; symbolic links and junctions are never followed or removed; a file in use is
// skipped, not forced; the temporary folders keep what was changed in the last 24 hours (a running installer needs it).
use std::{
    env, fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    time::{Duration, SystemTime},
};
use oxyde_common::svc;

const REPARSE_POINT: u32 = 0x400;
const DAY: Duration = Duration::from_secs(24 * 3600);

/// What an item empties.
enum Kind {
    /// The content of these folders (files and subfolders); `prefix`: only the files directly inside that start so;
    /// `keep`: what was modified more recently than that stays; `stop`: a service stopped while deleting, then started again.
    Dirs { roots: Vec<PathBuf>, prefix: Option<&'static str>, keep: Duration, stop: Option<&'static str> },
    /// The Recycle Bin of the user (the shell's own call).
    Recycle,
}

struct Item {
    id: &'static str,
    cat: &'static str,
    order: u8,
    title: &'static str,
    /// Where, and what it costs (a first launch that is slower, a download to redo…).
    detail: String,
    risk: u8,
    kind: Kind,
}

fn var(n: &str) -> Option<PathBuf> {
    env::var_os(n).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// `%TEMP%` is only emptied when it really is a temporary folder: a TEMP set to a work folder must not be wiped.
fn temp_like(p: &Path) -> bool {
    p.file_name().is_some_and(|n| n.eq_ignore_ascii_case("temp") || n.eq_ignore_ascii_case("tmp"))
}

fn windir() -> PathBuf {
    var("SystemRoot").unwrap_or_else(|| PathBuf::from(r"C:\Windows"))
}

/// A folder this program accepts to empty: absolute, at least three levels deep (never a drive, `C:\Windows` or `C:\Users`),
/// and inside a user profile only under `AppData`: a `%TEMP%` redirected to the profile must never reach Documents or Desktop.
fn safe_root(p: &Path) -> bool {
    let c: Vec<_> = p.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
    let in_profile_data = c.get(2).is_none_or(|u| u != "users") || (c.len() >= 6 && c[4] == "appdata");
    p.is_absolute() && c.len() >= 4 && !p.to_string_lossy().contains("..") && in_profile_data
}

/// The profile folders of a Chromium browser (`Default`, `Profile 1`…) with the cache folders each one holds.
fn chromium(user_data: &Path, caches: &[&str]) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(user_data) else { return vec![] };
    let mut v = vec![];
    for e in rd.flatten() {
        let n = e.file_name().to_string_lossy().to_string();
        if n == "Default" || n.starts_with("Profile ") {
            v.extend(caches.iter().map(|c| e.path().join(c)));
        }
    }
    v
}

fn firefox(local: &Path) -> Vec<PathBuf> {
    let Ok(rd) = fs::read_dir(local.join(r"Mozilla\Firefox\Profiles")) else { return vec![] };
    rd.flatten().map(|e| e.path().join("cache2")).collect()
}

fn dirs(roots: Vec<PathBuf>, keep: Duration) -> Kind {
    Kind::Dirs { roots, prefix: None, keep, stop: None }
}

fn items() -> Vec<Item> {
    let local = var("LOCALAPPDATA");
    let w = windir();
    let on = |sub: &str| local.as_ref().map(|l| l.join(sub));
    let mut v = vec![];
    let mut add = |id, cat, order, title, detail: &str, risk, kind| v.push(Item { id, cat, order, title, detail: detail.to_string(), risk, kind });

    add("temp:user", "Fichiers temporaires", 0, "Dossier temporaire de l'utilisateur", "%TEMP% : les fichiers modifiés depuis moins de 24 heures restent.", 0, dirs(var("TEMP").filter(|p| temp_like(p)).into_iter().collect(), DAY));
    add("temp:windows", "Fichiers temporaires", 0, "Dossier temporaire de Windows", r"C:\Windows\Temp : les fichiers modifiés depuis moins de 24 heures restent.", 0, dirs(vec![w.join("Temp")], DAY));
    add("temp:dumps", "Fichiers temporaires", 0, "Rapports de plantage et vidages mémoire", "CrashDumps, Minidump, rapports d'erreurs : utiles seulement pour diagnostiquer un plantage.", 0, dirs(
        [on("CrashDumps"), Some(w.join("Minidump")), var("ProgramData").map(|p| p.join(r"Microsoft\Windows\WER\ReportArchive")), var("ProgramData").map(|p| p.join(r"Microsoft\Windows\WER\ReportQueue"))].into_iter().flatten().collect(),
        Duration::ZERO,
    ));
    add("temp:thumbs", "Fichiers temporaires", 0, "Cache des miniatures", "Les miniatures de l'Explorateur sont recréées à la demande.", 0, Kind::Dirs {
        roots: on(r"Microsoft\Windows\Explorer").into_iter().collect(),
        prefix: Some("thumbcache_"),
        keep: Duration::ZERO,
        stop: None,
    });
    add("temp:shaders", "Fichiers temporaires", 0, "Caches de shaders graphiques", "DirectX et NVIDIA : recréés au prochain lancement d'un jeu, qui peut démarrer un peu plus lentement une fois.", 1, dirs(
        [on("D3DSCache"), on(r"NVIDIA\DXCache"), on(r"NVIDIA\GLCache"), on("AMD\\DxCache")].into_iter().flatten().collect(),
        Duration::ZERO,
    ));

    add("win:update", "Windows", 1, "Fichiers de mise à jour déjà téléchargés", "SoftwareDistribution\\Download : ce que Windows Update a téléchargé ; il le retélécharge si une mise à jour n'est pas installée. Le service Windows Update est arrêté puis relancé.", 1, Kind::Dirs {
        roots: vec![w.join(r"SoftwareDistribution\Download")],
        prefix: None,
        keep: Duration::ZERO,
        stop: Some("wuauserv"),
    });
    add("win:delivery", "Windows", 1, "Cache d'optimisation de la distribution", "Mises à jour partagées en pair à pair : le cache se reconstitue seul.", 0, dirs(vec![w.join(r"ServiceProfiles\NetworkService\AppData\Local\Microsoft\Windows\DeliveryOptimization\Cache")], Duration::ZERO));
    add("win:recycle", "Windows", 1, "Corbeille", "Vide la Corbeille : ce qu'elle contient n'est plus récupérable.", 1, Kind::Recycle);

    let l = local.clone().unwrap_or_default();
    add("web:edge", "Navigateurs (fermez-les avant)", 2, "Cache de Microsoft Edge", "Pages et images mises en cache : elles se retéléchargent à la visite suivante. Mots de passe et historique ne sont pas touchés.", 0, dirs(
        chromium(&l.join(r"Microsoft\Edge\User Data"), &[r"Cache\Cache_Data", "Code Cache", "GPUCache"]),
        Duration::ZERO,
    ));
    add("web:chrome", "Navigateurs (fermez-les avant)", 2, "Cache de Google Chrome", "Pages et images mises en cache : elles se retéléchargent à la visite suivante. Mots de passe et historique ne sont pas touchés.", 0, dirs(
        chromium(&l.join(r"Google\Chrome\User Data"), &[r"Cache\Cache_Data", "Code Cache", "GPUCache"]),
        Duration::ZERO,
    ));
    add("web:firefox", "Navigateurs (fermez-les avant)", 2, "Cache de Firefox", "Pages et images mises en cache : elles se retéléchargent à la visite suivante. Mots de passe et historique ne sont pas touchés.", 0, dirs(firefox(&l), Duration::ZERO));
    v
}

// ---------- measuring and deleting ----------

#[derive(Default, Clone, Copy, PartialEq, Debug)]
struct Tally {
    bytes: u64,
    files: u64,
    skipped: u64,
}

impl Tally {
    fn add(&mut self, o: Tally) {
        self.bytes += o.bytes;
        self.files += o.files;
        self.skipped += o.skipped;
    }
}

fn is_reparse(m: &fs::Metadata) -> bool {
    m.file_attributes() & REPARSE_POINT != 0
}

/// Whether the file was both created and last changed longer than `keep` ago: an installer unpacks files that carry an old date.
fn old_enough(m: &fs::Metadata, keep: Duration) -> bool {
    let old = |t: std::io::Result<SystemTime>| t.ok().and_then(|t| SystemTime::now().duration_since(t).ok()).is_some_and(|age| age >= keep);
    keep.is_zero() || (old(m.modified()) && old(m.created()))
}

/// Opens a folder without following a link and without letting anyone rename or replace it while it is open (no
/// FILE_SHARE_DELETE): between the check and the listing, a user cannot swap it for a junction. None for a link or a non-folder.
fn open_dir(p: &Path) -> Option<fs::File> {
    use std::os::windows::fs::OpenOptionsExt;
    const FILE_LIST_DIRECTORY: u32 = 0x1;
    const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
    const BACKUP_SEMANTICS_AND_OPEN_REPARSE_POINT: u32 = 0x0200_0000 | 0x0020_0000;
    let f = fs::OpenOptions::new().access_mode(FILE_LIST_DIRECTORY).share_mode(SHARE_READ_WRITE).custom_flags(BACKUP_SEMANTICS_AND_OPEN_REPARSE_POINT).open(p).ok()?;
    let m = f.metadata().ok()?;
    (m.is_dir() && !is_reparse(&m)).then_some(f)
}

/// Deeper than this is left alone (a hostile tree must not exhaust the stack: every level holds an open folder).
const MAX_DEPTH: usize = 64;

/// Walks `root` (never into a link or junction, not even `root` itself) and calls `file` on every file that passes the
/// filters; `dir_after` receives each subfolder once it has been walked, so that emptied ones can be removed.
fn walk(root: &Path, prefix: Option<&str>, keep: Duration, file: &mut dyn FnMut(&Path, &fs::Metadata), dir_after: &mut dyn FnMut(&Path)) {
    walk_in(root, prefix, keep, file, dir_after, 0);
}

fn walk_in(d: &Path, prefix: Option<&str>, keep: Duration, file: &mut dyn FnMut(&Path, &fs::Metadata), dir_after: &mut dyn FnMut(&Path), depth: usize) {
    // held until the end of the function: the folder and (through the callers) its parents cannot be replaced meanwhile
    let Some(_held) = open_dir(d) else { return };
    let Ok(rd) = fs::read_dir(d) else { return };
    for e in rd.flatten() {
        // DirEntry::metadata ne suit pas les liens sous Windows et vient de l'énumération : pas d'appel système de plus
        let Ok(m) = e.metadata() else { continue };
        if is_reparse(&m) {
            continue; // a link or a junction is not followed and not removed
        }
        if m.is_dir() {
            if prefix.is_none() && depth < MAX_DEPTH {
                walk_in(&e.path(), prefix, keep, file, dir_after, depth + 1);
                if old_enough(&m, keep) {
                    dir_after(&e.path());
                }
            }
        } else if prefix.is_none_or(|p| e.file_name().to_string_lossy().starts_with(p)) && old_enough(&m, keep) {
            file(&e.path(), &m);
        }
    }
}

fn measure_dirs(roots: &[PathBuf], prefix: Option<&str>, keep: Duration) -> Tally {
    let mut t = Tally::default();
    for r in roots.iter().filter(|r| safe_root(r)) {
        walk(r, prefix, keep, &mut |_, m| { t.bytes += m.len(); t.files += 1 }, &mut |_| {});
    }
    t
}

fn delete_file(p: &Path) -> bool {
    if fs::remove_file(p).is_ok() {
        return true;
    }
    // a read-only file: lift the attribute once, then retry
    if let Ok(m) = fs::metadata(p) {
        let mut perm = m.permissions();
        if perm.readonly() {
            #[allow(clippy::permissions_set_readonly_false)]
            perm.set_readonly(false);
            let _ = fs::set_permissions(p, perm);
            return fs::remove_file(p).is_ok();
        }
    }
    false
}

fn clean_dirs(roots: &[PathBuf], prefix: Option<&str>, keep: Duration) -> Tally {
    let mut t = Tally::default();
    for r in roots.iter().filter(|r| safe_root(r)) {
        walk(
            r,
            prefix,
            keep,
            &mut |p, m| {
                if delete_file(p) {
                    t.bytes += m.len();
                    t.files += 1;
                } else {
                    t.skipped += 1; // in use: left alone
                }
            },
            &mut |d| {
                let _ = fs::remove_dir(d); // only when empty
            },
        );
    }
    t
}

/// Waits (about 15 s) until the service is no longer running.
fn wait_stopped(name: &str) {
    for _ in 0..75 {
        if !svc::is_running(name) {
            return;
        }
        std::thread::sleep(Duration::from_millis(200));
    }
}

mod bin {
    use windows_sys::Win32::UI::Shell::{SHEmptyRecycleBinW, SHQUERYRBINFO, SHQueryRecycleBinW};

    pub(super) fn size() -> (u64, u64) {
        unsafe {
            let mut q = SHQUERYRBINFO { cbSize: size_of::<SHQUERYRBINFO>() as u32, i64Size: 0, i64NumItems: 0 };
            if SHQueryRecycleBinW(std::ptr::null(), &mut q) == 0 { (q.i64Size.max(0) as u64, q.i64NumItems.max(0) as u64) } else { (0, 0) }
        }
    }

    /// No confirmation, no progress window, no sound.
    pub(super) fn empty() -> bool {
        unsafe { SHEmptyRecycleBinW(std::ptr::null_mut(), std::ptr::null(), 0x1 | 0x2 | 0x4) == 0 }
    }
}

fn measure(i: &Item) -> Tally {
    match &i.kind {
        Kind::Dirs { roots, prefix, keep, .. } => measure_dirs(roots, *prefix, *keep),
        Kind::Recycle => {
            let (bytes, files) = bin::size();
            Tally { bytes, files, skipped: 0 }
        }
    }
}

struct Restart(&'static str);

impl Drop for Restart {
    fn drop(&mut self) {
        svc::start(self.0);
    }
}

fn clean(i: &Item) -> Tally {
    match &i.kind {
        Kind::Dirs { roots, prefix, keep, stop } => {
            let was_running = stop.is_some_and(svc::is_running);
            // relancé aussi si le nettoyage panique : Windows Update ne doit pas rester arrêté
            let _restart = match (stop, was_running) {
                (Some(s), true) => {
                    svc::stop(s);
                    wait_stopped(s);
                    Some(Restart(s))
                }
                _ => None,
            };
            clean_dirs(roots, *prefix, *keep)
        }
        Kind::Recycle => {
            let before = measure(i);
            if bin::empty() { before } else { Tally { skipped: before.files, ..Tally::default() } }
        }
    }
}

// ---------- command line ----------

fn one_line(s: &str) -> String {
    s.replace(['|', '\n', '\r'], "/")
}

fn item_lines() -> Vec<String> {
    let all = items();
    // chaque élément a son propre disque ou dossier : mesurés ensemble, le temps est celui du plus gros cache, pas la somme
    std::thread::scope(|sc| {
        let jobs: Vec<_> = all.iter().map(|i| sc.spawn(move || measure(i))).collect();
        all.iter()
            .zip(jobs)
            .filter_map(|(i, j)| {
                let t = j.join().ok()?;
                (t.files > 0).then(|| format!("{}|{}|{}|{}|{}|{}|{}|{}", i.id, i.cat, i.order, i.title, one_line(&i.detail), i.risk, t.bytes, t.files))
            })
            .collect()
    })
}

fn main() {
    oxyde_common::guard::install_panic_hook("cleanup");
    oxyde_common::utf8_console();
    let args: Vec<String> = env::args().skip(1).collect();
    if args.first().is_some_and(|a| a == "--clean") {
        let all = items();
        let mut total = Tally::default();
        let mut unknown = 0;
        for id in &args[1..] {
            let Some(i) = all.iter().find(|i| i.id == id) else {
                eprintln!("élément inconnu « {id} »");
                unknown += 1;
                continue;
            };
            let t = clean(i);
            println!("ok|{id}|{}|{}|{}", t.bytes, t.files, t.skipped);
            total.add(t);
        }
        println!("total|{}|{}|{}", total.bytes, total.files, total.skipped);
        if unknown > 0 {
            std::process::exit(2);
        }
        return;
    }
    for l in item_lines() {
        println!("{l}");
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn temp(name: &str) -> PathBuf {
        let d = env::temp_dir().join(format!("oxyde-cleanup-{name}-{}-{}", std::process::id(), SystemTime::now().duration_since(SystemTime::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn roots_must_be_deep_and_absolute() {
        assert!(!safe_root(Path::new(r"C:\")));
        assert!(!safe_root(Path::new(r"C:\Windows")));
        assert!(!safe_root(Path::new(r"C:\Users")));
        assert!(!safe_root(Path::new("Temp")));
        assert!(!safe_root(Path::new(r"C:\Users\x\..\..")));
        assert!(!safe_root(Path::new(r"C:\Users\x")));
        assert!(!safe_root(Path::new(r"C:\Users\x\Documents\Temp")));
        assert!(!safe_root(Path::new(r"C:\Users\x\AppData")));
        assert!(safe_root(Path::new(r"C:\Windows\Temp")));
        assert!(safe_root(Path::new(r"C:\Users\x\AppData\Local\Temp")));
    }

    #[test]
    fn cleaning_frees_files_keeps_the_root_and_skips_what_is_recent() {
        let root = temp("a").join("x").join("y");
        fs::create_dir_all(root.join("sub/deeper")).unwrap();
        fs::write(root.join("a.tmp"), [0u8; 100]).unwrap();
        fs::write(root.join("sub/b.tmp"), [0u8; 50]).unwrap();
        fs::write(root.join("sub/deeper/c.tmp"), [0u8; 10]).unwrap();
        let roots = vec![root.clone()];
        assert_eq!(measure_dirs(&roots, None, Duration::ZERO), Tally { bytes: 160, files: 3, skipped: 0 });
        // everything was just written: a 24 h filter leaves it all
        assert_eq!(measure_dirs(&roots, None, DAY).files, 0);
        assert_eq!(clean_dirs(&roots, None, DAY).files, 0);
        assert!(root.join("a.tmp").exists());
        assert_eq!(clean_dirs(&roots, None, Duration::ZERO), Tally { bytes: 160, files: 3, skipped: 0 });
        assert!(root.is_dir() && !root.join("sub").exists(), "the root stays, emptied subfolders go");
        fs::remove_dir_all(root.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn what_an_installer_just_unpacked_stays() {
        let root = temp("f").join("x").join("y");
        fs::create_dir_all(root.join("vide")).unwrap();
        fs::write(root.join("setup.dll"), [0u8; 10]).unwrap();
        fs::File::options().write(true).open(root.join("setup.dll")).unwrap().set_modified(SystemTime::now() - 400 * DAY).unwrap();
        assert_eq!(clean_dirs(std::slice::from_ref(&root), None, DAY).files, 0, "date ancienne, mais créé à l'instant");
        assert!(root.join("setup.dll").exists() && root.join("vide").is_dir(), "le dossier vide récent reste aussi");
        fs::remove_dir_all(root.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_read_only_file_is_deleted_and_a_prefix_only_matches_top_level_files() {
        let root = temp("b").join("x").join("y");
        fs::create_dir_all(root.join("sub")).unwrap();
        fs::write(root.join("thumbcache_32.db"), [0u8; 8]).unwrap();
        fs::write(root.join("iconcache.db"), [0u8; 8]).unwrap();
        fs::write(root.join("sub/thumbcache_x.db"), [0u8; 8]).unwrap();
        let mut perm = fs::metadata(root.join("thumbcache_32.db")).unwrap().permissions();
        perm.set_readonly(true);
        fs::set_permissions(root.join("thumbcache_32.db"), perm).unwrap();
        let t = clean_dirs(std::slice::from_ref(&root), Some("thumbcache_"), Duration::ZERO);
        assert_eq!((t.files, t.skipped), (1, 0));
        assert!(root.join("iconcache.db").exists() && root.join("sub/thumbcache_x.db").exists());
        fs::remove_dir_all(root.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn a_junction_is_never_followed() {
        let base = temp("c");
        let (root, target) = (base.join("x").join("y"), base.join("keep"));
        fs::create_dir_all(&root).unwrap();
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("precious.txt"), "do not delete").unwrap();
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(root.join("link")).arg(&target).output().is_ok_and(|o| o.status.success());
        if ok {
            assert_eq!(clean_dirs(std::slice::from_ref(&root), None, Duration::ZERO).files, 0);
            assert!(target.join("precious.txt").exists(), "the file behind the junction is untouched");
        }
        let _ = std::process::Command::new("cmd").args(["/c", "rmdir"]).arg(root.join("link")).output();
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_root_that_is_itself_a_junction_is_not_emptied() {
        let base = temp("d");
        let (target, link) = (base.join("x").join("keep"), base.join("x").join("link"));
        fs::create_dir_all(&target).unwrap();
        fs::write(target.join("precious.txt"), "do not delete").unwrap();
        let ok = std::process::Command::new("cmd").args(["/c", "mklink", "/J"]).arg(&link).arg(&target).output().is_ok_and(|o| o.status.success());
        if ok {
            assert_eq!(measure_dirs(std::slice::from_ref(&link), None, Duration::ZERO).files, 0);
            assert_eq!(clean_dirs(std::slice::from_ref(&link), None, Duration::ZERO).files, 0);
            assert!(target.join("precious.txt").exists());
        }
        let _ = std::process::Command::new("cmd").args(["/c", "rmdir"]).arg(&link).output();
        fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn a_folder_open_for_listing_cannot_be_replaced() {
        let root = temp("e").join("x").join("y");
        fs::create_dir_all(root.join("sub")).unwrap();
        let held = open_dir(&root.join("sub")).unwrap();
        assert!(fs::rename(root.join("sub"), root.join("other")).is_err(), "no swap while the folder is held");
        drop(held);
        assert!(fs::rename(root.join("sub"), root.join("other")).is_ok());
        fs::remove_dir_all(root.parent().unwrap().parent().unwrap()).unwrap();
    }

    #[test]
    fn only_a_temporary_looking_folder_counts_as_temp() {
        assert!(temp_like(Path::new(r"C:\Users\x\AppData\Local\Temp")));
        assert!(temp_like(Path::new(r"D:\tmp")));
        assert!(!temp_like(Path::new(r"D:\Work\Documents")));
    }

    #[test]
    fn items_have_unique_ids_and_fit_one_line() {
        let all = items();
        let ids: std::collections::HashSet<_> = all.iter().map(|i| i.id).collect();
        assert_eq!(ids.len(), all.len());
        for i in &all {
            assert!(i.id.split(':').count() == 2 && i.risk <= 1 && !i.title.contains('|'), "{}", i.id);
        }
        assert!(item_lines().iter().all(|l| l.split('|').count() == 8), "{:?}", item_lines());
    }
}
