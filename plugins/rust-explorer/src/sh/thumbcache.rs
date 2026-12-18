//! Cache disque des vignettes d'images. Mesuré sur 173 photos : redemander une vignette au cache de Windows coûte 8 à 13 ms
//! (création de l'objet shell comprise), la relire ici 0,2 ms. Un fichier par vignette, les pixels bruts déjà cadrés ; la clé
//! porte le chemin, la taille et la date du fichier : une image modifiée a une autre clé, l'ancienne part au ménage.
//! À la limite réglée dans Oxyde, les vignettes les plus anciennes partent : le cache continue de servir.
use std::{ffi::c_void, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::{Mutex, atomic::{AtomicU32, AtomicU64, Ordering::Relaxed}}};
use oxyde_common::thumbstore;

const BYTES: usize = (crate::THUMB * crate::THUMB * 4) as usize;
/// Octets occupés, tels que ce processus les connaît (d'autres fenêtres écrivent aussi : chaque nettoyage recompte) ;
/// u64::MAX : pas encore comptés.
static USED: AtomicU64 = AtomicU64::new(u64::MAX);
static CLEANING: Mutex<()> = Mutex::new(());

fn dir() -> Option<PathBuf> { thumbstore::dir() }

/// Relue à chaque fois : un changement dans Oxyde vaut pour les fenêtres déjà ouvertes.
fn max_bytes() -> u64 {
    (oxyde_common::modcfg::thumb_cache_mb(&oxyde_common::modcfg::Paths::system()) as u64) << 20
}

/// Ce que le cache occupe après une vignette de plus ; `known` : le compte d'avant, None s'il reste à faire.
fn used_after(known: Option<u64>, count: impl FnOnce() -> u64) -> u64 {
    known.map_or_else(count, |u| u + BYTES as u64)
}

/// Compte la vignette qui vient d'être gardée ; au-delà de la limite, un seul thread nettoie.
fn account(dir: &Path) {
    let known = Some(USED.load(Relaxed)).filter(|u| *u != u64::MAX);
    let (used, max) = (used_after(known, || thumbstore::usage(dir).1), max_bytes());
    USED.store(used, Relaxed);
    if used > max && let Ok(_one) = CLEANING.try_lock() {
        USED.store(thumbstore::prune(dir, max, thumbstore::keep_bytes(max)), Relaxed);
    }
}

fn fnv(seed: u64, data: &[u8]) -> u64 {
    data.iter().fold(seed, |h, b| (h ^ *b as u64).wrapping_mul(0x0100_0000_01b3))
}

/// Le nom du fichier de cache : 128 bits (deux hachages), pour qu'une collision ne montre jamais la vignette d'un autre fichier.
pub(super) fn key(path_lower: &str, size: u64, time: u64) -> String {
    let s = format!("{path_lower}|{size}|{time}|{}", crate::THUMB);
    format!("{:016x}{:016x}", fnv(0xcbf2_9ce4_8422_2325, s.as_bytes()), fnv(0x6c62_272e_07bb_0142, s.as_bytes()))
}

/// Vidéos, PDF et documents : leur vignette est la plus lente à obtenir (le shell ouvre le fichier avec un programme tiers).
const SLOW: [&str; 23] = ["mp4", "mkv", "avi", "mov", "wmv", "webm", "m4v", "mpg", "mpeg", "flv", "3gp", "mts", "m2ts", "pdf", "docx", "xlsx", "pptx", "doc", "xls", "ppt", "odt", "ods", "odp"];

/// Un fichier qui n'a une vignette que si un programme la fournit (sinon le shell rend l'icône de son type).
pub(super) fn slow(p: &Path) -> bool {
    p.extension().and_then(|e| e.to_str()).is_some_and(|e| SLOW.iter().any(|s| e.eq_ignore_ascii_case(s)))
}

/// La clé de `p`, pour les fichiers gardés : images, vidéos, PDF, documents. Pour les autres le shell rend une icône.
pub(super) fn key_of(p: &Path) -> Option<String> {
    if !oxyde_common::imgview::is_image(p) && !slow(p) { return None; }
    let m = fs::metadata(p).ok()?;
    Some(key(&p.to_string_lossy().to_lowercase(), m.len(), m.last_write_time()))
}

/// Ce que le cache sait d'un fichier.
#[derive(PartialEq, Eq, Debug)]
pub(super) enum Stored<T> {
    Thumb(T),
    /// Déjà demandée : le shell n'en a pas (un fichier vide le note) ; inutile de rouvrir le document à chaque visite.
    NoThumb,
    Unknown,
}

fn read_in(dir: &Path, key: &str) -> Stored<Vec<u8>> {
    match fs::read(dir.join(key)) {
        Ok(b) if b.len() == BYTES => Stored::Thumb(b),
        Ok(b) if b.is_empty() => Stored::NoThumb,
        _ => Stored::Unknown,
    }
}

/// Écrit à côté puis renomme : un autre thread ne lit jamais une vignette à moitié écrite.
fn store_in(dir: &Path, key: &str, pixels: &[u8]) {
    static N: AtomicU32 = AtomicU32::new(0);
    if pixels.len() != BYTES || fs::create_dir_all(dir).is_err() { return; }
    let tmp = dir.join(format!("{key}.{}.tmp", N.fetch_add(1, Relaxed)));
    if fs::write(&tmp, pixels).and_then(|_| fs::rename(&tmp, dir.join(key))).is_err() { let _ = fs::remove_file(&tmp); }
}

pub(super) fn has(key: &str) -> bool {
    dir().is_some_and(|d| d.join(key).is_file())
}

/// Le nombre de vignettes que le cache peut encore recevoir sans rien retirer.
pub(super) fn room() -> usize {
    let used = dir().map_or(0, |d| thumbstore::usage(&d).1);
    (thumbstore::keep_bytes(max_bytes()).saturating_sub(used) / BYTES as u64) as usize
}

/// La vignette gardée sous `key`, en bitmap THUMB x THUMB prêt pour la liste ; None si elle n'y est pas.
pub(super) unsafe fn load(key: &str) -> Stored<*mut c_void> {
    match dir().map_or(Stored::Unknown, |d| read_in(&d, key)) {
        Stored::Thumb(pixels) => { let b = unsafe { bitmap(&pixels) }; if b.is_null() { Stored::Unknown } else { Stored::Thumb(b) } }
        Stored::NoThumb => Stored::NoThumb,
        Stored::Unknown => Stored::Unknown,
    }
}

/// Note que le fichier de `key` n'a pas de vignette.
pub(super) fn store_none(key: &str) {
    // au mieux : sans cette note la vignette est simplement redemandée la prochaine fois
    if let Some(d) = dir() && fs::create_dir_all(&d).is_ok() { let _ = fs::write(d.join(key), []); }
}

/// Garde `padded` (le bitmap cadré par `pad`) sous `key`.
pub(super) unsafe fn store(key: &str, padded: *mut c_void) {
    if let (Some(d), Some(px)) = (dir(), unsafe { pixels(padded) }) {
        store_in(&d, key, &px);
        account(&d);
    }
}

unsafe fn bitmap(pixels: &[u8]) -> *mut c_void {
    use windows_sys::Win32::Graphics::Gdi::*;
    let t = crate::THUMB;
    // SAFETY: en-tête C sans invariant ; `bits` reçoit BYTES octets (32 bits, t x t), autant que `pixels` (vérifié à la lecture).
    unsafe {
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: t, biHeight: -t, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
        let mut bits = std::ptr::null_mut();
        let dst = CreateDIBSection(std::ptr::null_mut(), &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if !dst.is_null() && !bits.is_null() && pixels.len() == BYTES { std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u8>(), BYTES); }
        dst
    }
}

unsafe fn pixels(bmp: *mut c_void) -> Option<Vec<u8>> {
    use windows_sys::Win32::Graphics::Gdi::{BITMAP, GetObjectW};
    // SAFETY: GetObjectW remplit BITMAP pour une section DIB ; bmBits désigne ses pixels tant que le bitmap vit.
    unsafe {
        let mut bm: BITMAP = std::mem::zeroed();
        if GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 { return None; }
        let ours = bm.bmWidth == crate::THUMB && bm.bmHeight == crate::THUMB && bm.bmBitsPixel == 32 && !bm.bmBits.is_null();
        ours.then(|| std::slice::from_raw_parts(bm.bmBits.cast::<u8>(), BYTES).to_vec())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(name: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx-thumbcache-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn a_changed_file_gets_another_key() {
        let k = key(r"c:\photos\a.jpg", 10, 5);
        assert_eq!(k, key(r"c:\photos\a.jpg", 10, 5));
        assert_eq!(k.len(), 32);
        assert!(k != key(r"c:\photos\a.jpg", 11, 5) && k != key(r"c:\photos\a.jpg", 10, 6) && k != key(r"c:\photos\b.jpg", 10, 5));
        assert_eq!(key_of(Path::new(r"C:\Windows\notepad.exe")), None, "ni image, ni vidéo, ni document : rien n'est gardé");
        assert!(slow(Path::new("film.MP4")) && slow(Path::new("devis.pdf")) && slow(Path::new("note.docx")));
        assert!(!slow(Path::new("photo.jpg")) && !slow(Path::new("outil.exe")) && !slow(Path::new("sans-extension")));
    }

    #[test]
    fn a_thumbnail_comes_back_pixel_for_pixel() {
        let d = tmp("roundtrip");
        let px: Vec<u8> = (0..BYTES).map(|i| (i % 251) as u8).collect();
        store_in(&d, "k", &px);
        assert_eq!(read_in(&d, "k"), Stored::Thumb(px.clone()));
        assert_eq!(read_in(&d, "absent"), Stored::Unknown);
        fs::write(d.join("court"), [1, 2, 3]).unwrap();
        assert_eq!(read_in(&d, "court"), Stored::Unknown, "un fichier tronqué n'est pas une vignette");
        fs::write(d.join("vide"), []).unwrap();
        assert_eq!(read_in(&d, "vide"), Stored::NoThumb, "un document sans vignette n'est pas rouvert");
        unsafe {
            let b = bitmap(&px);
            assert_eq!(pixels(b), Some(px));
            windows_sys::Win32::Graphics::Gdi::DeleteObject(b as _);
        }
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn the_folder_is_counted_once_then_each_thumbnail_adds_its_size() {
        assert_eq!(used_after(None, || 500), 500, "premier passage : le dossier est compté, la vignette y est déjà");
        assert_eq!(used_after(Some(500), || unreachable!()), 500 + BYTES as u64);
    }
}
