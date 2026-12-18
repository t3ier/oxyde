//! Icône propre à un fichier (exe, lnk, ico, url, scr) : le shell doit l'ouvrir pour la lire, ce qui bloquerait la liste
//! sur un disque lent. Deux threads les lisent, la dernière demandée d'abord (ce qui est à l'écran) ; en attendant, la ligne montre l'icône générique de son extension.
use super::*;
use oxyde_common::guard::LockExt;
use std::{path::Path, collections::{HashMap, HashSet}, sync::{Condvar, Mutex, OnceLock}};

/// Icônes déjà lues, par chemin : un rafraîchissement du dossier ne refait pas clignoter les lignes. Le booléen : elle vient
/// du cache disque, qui ne garde pas la très grande taille.
/// shortcut: pas invalidé si le fichier change d'icône ; vidé au-delà de `CACHE_MAX`.
static DONE: Mutex<Option<HashMap<std::path::PathBuf, (i32, bool)>>> = Mutex::new(None);
static PENDING: Mutex<Option<HashSet<std::path::PathBuf>>> = Mutex::new(None);
/// Demandes en attente (époque, ligne, chemin) : une pile, pour servir d'abord les lignes que l'on regarde.
static QUEUE: OnceLock<(Mutex<Vec<(u32, String, PathBuf)>>, Condvar)> = OnceLock::new();
const CACHE_MAX: usize = 20_000;

/// Les extensions dont l'icône est dans le fichier lui-même.
pub fn is_own(ext: &str, dir: bool) -> bool { !dir && matches!(ext, "exe" | "lnk" | "ico" | "url" | "scr") }

/// Une icône déjà lue sert-elle telle quelle ? Celle du cache disque s'arrête à 48 px : la vue en vignettes, qui la dessine
/// plus grande, la fait relire dans le fichier.
pub(super) fn usable(from_disk_cache: bool, thumbs: bool) -> bool { !(from_disk_cache && thumbs) }

/// L'icône propre de `p`, si elle a déjà été lue.
pub fn icon_done(p: &Path) -> Option<i32> {
    let thumbs = crate::THUMBS.load(std::sync::atomic::Ordering::Relaxed);
    DONE.lock_safe().as_ref().and_then(|m| m.get(p).copied()).filter(|(_, cached)| usable(*cached, thumbs)).map(|(i, _)| i)
}

/// Demande la lecture de l'icône de `p` (ligne `name`) ; le résultat revient à la fenêtre par `WM_ICON`.
pub fn request_icon(era: u32, name: String, p: PathBuf) {
    let Some((jobs, wake)) = QUEUE.get() else { return };
    if !PENDING.lock_safe().get_or_insert_with(Default::default).insert(p.clone()) { return; }
    jobs.lock_safe().push((era, name, p));
    wake.notify_one();
}

/// Lance les threads de lecture ; `main` reçoit `WM_ICON` (wp = (époque, nom de la ligne, index de l'image système)).
pub fn start_icons(main: isize) {
    if QUEUE.set(Default::default()).is_err() { return; }
    for thread in ["icons#1", "icons#2"] {
        let _ = oxyde_common::guard::spawn("rx", thread, move || unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            crate::background_thread();
            if thread == "icons#1" { iconcache::prune(); }
            let Some((jobs, wake)) = QUEUE.get() else { return };
            loop {
                let (era, name, p) = {
                    let mut j = jobs.lock_safe();
                    loop {
                        if let Some(x) = j.pop() { break x; }
                        j = wake.wait(j).unwrap_or_else(|e| e.into_inner());
                    }
                };
                crate::guard("icon", || {
                    if era == crate::GEN.load(std::sync::atomic::Ordering::Relaxed) { read(main, era, name, &p); }
                    PENDING.lock_safe().get_or_insert_with(Default::default).remove(&p);
                });
            }
        });
    }
}

unsafe fn read(main: isize, era: u32, name: String, p: &Path) {
    // jamais ouvrir un fichier du nuage ou du réseau : un .lnk sur un partage mort bloquerait ce thread (l'icône générique reste)
    if crate::is_remote(p) || oxyde_common::cloudpath::is_cloud(&p.to_string_lossy()) { return; }
    let thumbs = crate::THUMBS.load(std::sync::atomic::Ordering::Relaxed);
    let (icon, cached) = match Some(()).filter(|_| usable(true, thumbs)).and_then(|_| iconcache::load(p)) {
        Some(i) => (i, true),
        None => {
            let mut fi = SHFILEINFOW::default();
            let ok = unsafe { SHGetFileInfoW(PCWSTR(wide(p).as_ptr()), Default::default(), Some(&mut fi), size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON) };
            if ok == 0 { return; }
            iconcache::store(p, fi.iIcon);
            (fi.iIcon, false)
        }
    };
    {
        let mut m = DONE.lock_safe();
        let m = m.get_or_insert_with(Default::default);
        if m.len() >= CACHE_MAX { m.clear(); }
        m.insert(p.to_path_buf(), (icon, cached));
    }
    oxyde_common::ui_post::post(main as *mut c_void, crate::WM_ICON, (era, name, icon));
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_thumbnail_view_reads_big_icons_from_the_file_itself() {
        assert!(super::usable(true, false) && super::usable(false, false) && super::usable(false, true));
        assert!(!super::usable(true, true));
    }
}
