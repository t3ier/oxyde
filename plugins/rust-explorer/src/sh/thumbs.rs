//! Background thumbnails: the shell asks each handler for an image, padded to the list's thumbnail size.
use super::*;
use oxyde_common::guard::LockExt;
use std::sync::atomic::{AtomicUsize, Ordering::Relaxed};

/// Vignette demandée : (époque de la liste, ligne, chemin).
pub struct Job { era: u32, row: usize, path: PathBuf }

/// Ce qu'un thread doit faire de la prochaine demande.
#[derive(Debug, PartialEq)]
enum Pick { Make(usize), Skip(usize) }

/// Prend la demande la plus récente (celle de ce que l'utilisateur regarde maintenant) : les périmées (autre dossier) sont
/// jetées ; celles hors de la zone visible sont rendues à la liste (`Skip`) pour qu'elle les redemande si on y revient.
fn pick(jobs: &mut Vec<Job>, era: u32, vis: (usize, usize)) -> Option<(Pick, Job)> {
    while let Some(j) = jobs.pop() {
        if j.era != era { continue; }
        let p = if (vis.0..=vis.1).contains(&j.row) { Pick::Make(j.row) } else { Pick::Skip(j.row) };
        return Some((p, j));
    }
    None
}

struct Queue { jobs: std::sync::Mutex<Vec<Job>>, wake: std::sync::Condvar, vis: (AtomicUsize, AtomicUsize) }
static QUEUE: std::sync::OnceLock<Queue> = std::sync::OnceLock::new();

/// Demande la vignette de `row` ; `list` sert à connaître la zone visible (une page de marge de chaque côté).
pub fn request_thumb(list: *mut c_void, row: usize, path: PathBuf) {
    use windows_sys::Win32::UI::Controls::{LVM_GETCOUNTPERPAGE, LVM_GETTOPINDEX};
    let Some(q) = QUEUE.get() else { return };
    let top = crate::put(list, LVM_GETTOPINDEX, 0, 0).max(0) as usize;
    let page = crate::put(list, LVM_GETCOUNTPERPAGE, 0, 0).max(1) as usize;
    q.vis.0.store(top.saturating_sub(page), Relaxed);
    q.vis.1.store(top + 2 * page, Relaxed);
    q.jobs.lock_safe().push(Job { era: crate::GEN.load(Relaxed), row, path });
    q.wake.notify_one();
}

/// Lance les threads qui fabriquent les vignettes : GetImage pour chaque demande, résultat posté à la fenêtre `main`.
pub fn start_thumbs(main: isize) {
    let q = Queue { jobs: Default::default(), wake: Default::default(), vis: (AtomicUsize::new(0), AtomicUsize::new(usize::MAX)) };
    if QUEUE.set(q).is_err() { return; }
    for name in ["thumbs#1", "thumbs#2", "thumbs#3"] {
        let _ = oxyde_common::guard::spawn("rx", name, move || unsafe {
            let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
            crate::background_thread(); // les miniatures ne passent jamais devant la fenêtre : priorité processeur et disque basses
            let Some(q) = QUEUE.get() else { return };
            loop {
                let next = {
                    let mut jobs = q.jobs.lock_safe();
                    loop {
                        let vis = (q.vis.0.load(Relaxed), q.vis.1.load(Relaxed));
                        if let Some(x) = pick(&mut jobs, crate::GEN.load(Relaxed), vis) { break x; }
                        jobs = q.wake.wait(jobs).unwrap_or_else(|e| e.into_inner());
                    }
                };
                // une extension du shell qui panique ne doit pas arrêter le fabricant de vignettes pour la session
                crate::guard("thumbnail", || make(main, next));
            }
        });
    }
}

unsafe fn make(main: isize, (p, job): (Pick, Job)) {
    let Job { era, row, path } = job;
    if let Pick::Skip(row) = p {
        oxyde_common::ui_post::post(main as *mut c_void, crate::WM_THUMB, (era, row, 0isize));
        return;
    }
    // jamais la vignette d'un fichier du nuage : elle le téléchargerait
    if oxyde_common::cloudpath::is_cloud(&path.to_string_lossy()) { return; }
    let key = thumbcache::key_of(&path);
    let bmp = match key.as_deref().map_or(thumbcache::Stored::Unknown, |k| unsafe { thumbcache::load(k) }) {
        thumbcache::Stored::Thumb(cached) => cached,
        thumbcache::Stored::NoThumb => unsafe { produce(&path, None, SIIGBF_ICONONLY) },
        thumbcache::Stored::Unknown => unsafe { produce(&path, key.as_deref(), want(&path, key.is_some())) },
    };
    if !bmp.is_null() { oxyde_common::ui_post::post(main as *mut c_void, crate::WM_THUMB, (era, row, bmp as isize)); }
}

/// Ce qu'on demande au shell : pour un document ou une vidéo gardés au cache, la vraie vignette seulement (l'icône du type,
/// rendue faute de vignette, ne vaut pas 36 Ko par fichier) ; pour le reste, ce qu'il a.
fn want(p: &std::path::Path, kept: bool) -> SIIGBF {
    if kept && thumbcache::slow(p) { SIIGBF_THUMBNAILONLY } else { SIIGBF(0) }
}

/// La vignette de `path`, cadrée, gardée sous `key` ; null si le shell ne rend rien. Une vignette seule refusée
/// (`SIIGBF_THUMBNAILONLY`) est notée au cache, et l'icône du type est rendue à sa place.
unsafe fn produce(path: &std::path::Path, key: Option<&str>, flags: SIIGBF) -> *mut c_void {
    unsafe {
        let Ok(f) = SHCreateItemFromParsingName::<_, _, IShellItemImageFactory>(PCWSTR(wide(path).as_ptr()), None) else { return std::ptr::null_mut() };
        let get = |flags: SIIGBF| {
            let Ok(bmp) = f.GetImage(SIZE { cx: crate::THUMB, cy: crate::THUMB }, SIIGBF_BIGGERSIZEOK | flags) else { return std::ptr::null_mut() };
            let padded = pad(bmp.0);
            windows_sys::Win32::Graphics::Gdi::DeleteObject(bmp.0 as _);
            padded
        };
        let made = get(flags);
        match key {
            Some(k) if !made.is_null() => { thumbcache::store(k, made); made }
            Some(k) if flags == SIIGBF_THUMBNAILONLY => { thumbcache::store_none(k); get(SIIGBF_ICONONLY) }
            _ => made,
        }
    }
}

/// Met la vignette de `p` dans le cache sans rien afficher (`--cache-thumbs`).
pub fn cache_thumb(p: &std::path::Path) {
    let Some(key) = thumbcache::key_of(p).filter(|k| !thumbcache::has(k)) else { return };
    unsafe {
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        let made = produce(p, Some(&key), want(p, true));
        if !made.is_null() { windows_sys::Win32::Graphics::Gdi::DeleteObject(made as _); }
    }
}

/// Le nombre de vignettes que le cache peut encore recevoir.
pub fn thumb_room() -> usize { thumbcache::room() }

/// `p` est-il un fichier dont on garde la vignette (image, vidéo, PDF, document) et qui ne l'a pas encore ?
pub fn thumb_wanted(p: &std::path::Path) -> bool { thumbcache::key_of(p).is_some_and(|k| !thumbcache::has(&k)) }

/// Centers `src` (any size up to THUMB, 32-bit with alpha) on a transparent THUMB x THUMB bitmap: ImageList_Add needs exact sizes.
unsafe fn pad(src: *mut c_void) -> *mut c_void {
    use windows_sys::Win32::Graphics::Gdi::*;
    unsafe {
        let t = crate::THUMB;
        let mut bm: BITMAP = std::mem::zeroed();
        GetObjectW(src as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: t, biHeight: -t, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let dst = CreateDIBSection(std::ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if dst.is_null() { return std::ptr::null_mut(); }
        let (dc, sdc) = (CreateCompatibleDC(std::ptr::null_mut()), CreateCompatibleDC(std::ptr::null_mut()));
        let (o1, o2) = (SelectObject(dc, dst), SelectObject(sdc, src as _));
        BitBlt(dc, (t - bm.bmWidth) / 2, (t - bm.bmHeight) / 2, bm.bmWidth, bm.bmHeight, sdc, 0, 0, SRCCOPY);
        SelectObject(dc, o1); SelectObject(sdc, o2);
        DeleteDC(dc); DeleteDC(sdc);
        dst
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn job(era: u32, row: usize) -> Job { Job { era, row, path: PathBuf::new() } }

    #[test]
    fn newest_first_and_stale_dropped() {
        let mut q = vec![job(1, 0), job(1, 1), job(2, 2), job(1, 3)];
        // la plus récente est de l'époque 1 (périmée), la suivante de l'époque 2
        let (p, j) = pick(&mut q, 2, (0, 10)).unwrap();
        assert_eq!((p, j.row), (Pick::Make(2), 2));
        assert!(pick(&mut q, 2, (0, 10)).is_none(), "les demandes d'un autre dossier sont jetées");
    }

    #[test]
    fn rows_scrolled_away_go_back_to_the_list() {
        let mut q = vec![job(1, 5), job(1, 50)];
        assert_eq!(pick(&mut q, 1, (0, 20)).unwrap().0, Pick::Skip(50));
        assert_eq!(pick(&mut q, 1, (0, 20)).unwrap().0, Pick::Make(5));
    }
}
