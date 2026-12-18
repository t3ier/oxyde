//! Cache disque des icônes propres aux fichiers (.exe, raccourcis…). Chaque fenêtre est un processus : sans lui, chacune rouvre
//! chaque programme pour en extraire l'icône et résout chaque raccourci. L'icône lue une fois est gardée en `.ico`
//! (petite, 32 et 48 px) ; le shell la reprend de là comme n'importe quelle icône, donc avec un index de sa liste d'images : rien
//! ne change pour le dessin. La clé porte le chemin, la taille et la date : un programme mis à jour a une autre clé.
use super::*;
use std::{fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, sync::atomic::{AtomicU32, Ordering::Relaxed}};

/// Environ 4 000 icônes ; au-delà, le ménage du démarrage retire les plus anciennes.
const MAX_BYTES: u64 = 64 << 20;

fn dir() -> Option<PathBuf> { oxyde_common::paths::local_appdata(r"Oxyde\icones") }

fn file_of(p: &Path) -> Option<PathBuf> {
    let m = fs::metadata(p).ok()?;
    Some(dir()?.join(format!("{}.ico", thumbcache::key(&p.to_string_lossy().to_lowercase(), m.len(), m.last_write_time()))))
}

pub(super) fn prune() {
    if let Some(d) = dir() { oxyde_common::thumbstore::prune(&d, MAX_BYTES, oxyde_common::thumbstore::keep_bytes(MAX_BYTES)); }
}

/// L'index, dans la liste d'images du système, de l'icône gardée pour `p` ; None si elle n'est pas au cache.
pub(super) fn load(p: &Path) -> Option<i32> {
    let f = file_of(p).filter(|f| f.is_file())?;
    let i = unsafe { Shell_GetCachedImageIndexW(PCWSTR(wide(&f).as_ptr()), 0, 0) };
    (i >= 0).then_some(i)
}

/// Garde l'icône de `p`, que le shell vient de lire (`sys_index`).
pub(super) fn store(p: &Path, sys_index: i32) {
    static N: AtomicU32 = AtomicU32::new(0);
    let Some(f) = file_of(p).filter(|f| !f.exists()) else { return };
    // SHIL_SMALL, SHIL_LARGE, SHIL_EXTRALARGE : la liste des détails, et de quoi rester net si le shell en demande une plus grande
    let images: Vec<Image> = [1, 0, 2].into_iter().filter_map(|list| unsafe { image(list, sys_index) }).collect();
    if images.is_empty() { return; }
    let Some(d) = f.parent() else { return };
    if fs::create_dir_all(d).is_err() { return; }
    // écrit à côté puis renomme : un autre processus ne lit jamais une icône à moitié écrite
    let tmp = f.with_extension(format!("{}.{}.tmp", std::process::id(), N.fetch_add(1, Relaxed)));
    if fs::write(&tmp, ico(&images)).and_then(|_| fs::rename(&tmp, &f)).is_err() { let _ = fs::remove_file(&tmp); }
}

/// Une image carrée de l'icône : pixels BGRA, lignes du bas vers le haut (l'ordre d'un fichier .ico).
pub(super) struct Image { pub side: u32, pub bgra: Vec<u8> }

/// Le fichier .ico de ces images (32 bits avec transparence ; le masque, inutilisé à 32 bits, est à zéro).
pub(super) fn ico(images: &[Image]) -> Vec<u8> {
    let mask = |side: u32| (side.div_ceil(32) * 4 * side) as usize;
    let mut out = Vec::new();
    out.extend([0u16, 1, images.len() as u16].iter().flat_map(|v| v.to_le_bytes()));
    let mut offset = 6 + 16 * images.len();
    for im in images {
        let bytes = 40 + im.bgra.len() + mask(im.side);
        out.extend([im.side as u8, im.side as u8, 0, 0]); // 0 se lit 256
        out.extend([1u16, 32].iter().flat_map(|v| v.to_le_bytes()));
        out.extend((bytes as u32).to_le_bytes());
        out.extend((offset as u32).to_le_bytes());
        offset += bytes;
    }
    for im in images {
        // BITMAPINFOHEADER : la hauteur compte l'image et son masque
        out.extend([40u32, im.side, im.side * 2].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([1u16, 32].iter().flat_map(|v| v.to_le_bytes()));
        out.extend([0u8; 24]);
        out.extend(&im.bgra);
        out.resize(out.len() + mask(im.side), 0);
    }
    out
}

/// Une icône sans canal alpha (anciens programmes) : la transparence est dans son masque (`mask` : non nul = transparent).
pub(super) fn alpha_from_mask(bgra: &mut [u8], mask: &[u8]) {
    if bgra.as_chunks::<4>().0.iter().any(|p| p[3] != 0) { return; }
    for (p, m) in bgra.as_chunks_mut::<4>().0.iter_mut().zip(mask.chunks_exact(4)) { p[3] = if m[0] != 0 { 0 } else { 255 }; }
}

unsafe fn image(list: i32, sys_index: i32) -> Option<Image> {
    use windows_sys::Win32::{Graphics::Gdi::*, UI::{Controls::{ILD_TRANSPARENT, ImageList_GetIcon}, WindowsAndMessaging::{DestroyIcon, GetIconInfo, ICONINFO}}};
    // IID_IImageList
    let iid = windows_sys::core::GUID { data1: 0x46EB5926, data2: 0x582E, data3: 0x4017, data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50] };
    // SAFETY: tampons dimensionnés d'après la taille que GetObjectW donne ; icône, bitmaps et DC libérés sur tous les chemins.
    unsafe {
        let mut il: *mut c_void = std::ptr::null_mut();
        if windows_sys::Win32::UI::Shell::SHGetImageList(list, &iid, &mut il) != 0 || il.is_null() { return None; }
        let icon = ImageList_GetIcon(il as _, sys_index, ILD_TRANSPARENT);
        if icon.is_null() { return None; }
        let mut info: ICONINFO = std::mem::zeroed();
        let got = GetIconInfo(icon, &mut info) != 0;
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let pixels = |bmp: HBITMAP| -> Option<(u32, Vec<u8>)> {
            let mut bm: BITMAP = std::mem::zeroed();
            if bmp.is_null() || GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 || bm.bmWidth <= 0 || bm.bmWidth != bm.bmHeight || bm.bmWidth > 256 { return None; }
            let side = bm.bmWidth as u32;
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: side as i32, biHeight: side as i32, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
            let mut buf = vec![0u8; (side * side * 4) as usize];
            (GetDIBits(dc, bmp, 0, side, buf.as_mut_ptr().cast(), &mut bi, DIB_RGB_COLORS) == side as i32).then_some((side, buf))
        };
        let out = got.then(|| pixels(info.hbmColor)).flatten().map(|(side, mut bgra)| {
            if let Some((s, mask)) = pixels(info.hbmMask) && s == side { alpha_from_mask(&mut bgra, &mask); }
            Image { side, bgra }
        });
        DeleteDC(dc);
        if got { DeleteObject(info.hbmColor as _); DeleteObject(info.hbmMask as _); }
        DestroyIcon(icon);
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ico_file_lists_each_image_where_it_is() {
        let images = [Image { side: 16, bgra: vec![7; 16 * 16 * 4] }, Image { side: 48, bgra: vec![9; 48 * 48 * 4] }];
        let f = ico(&images);
        let u32_at = |i: usize| u32::from_le_bytes([f[i], f[i + 1], f[i + 2], f[i + 3]]);
        assert_eq!(&f[..6], [0, 0, 1, 0, 2, 0], "en-tête : type icône, deux images");
        let (first, second) = (6 + 32, 6 + 32 + 40 + 16 * 16 * 4 + 4 * 16);
        assert_eq!((f[6], u32_at(6 + 12)), (16, first as u32));
        assert_eq!((f[22], u32_at(22 + 12)), (48, second as u32));
        assert_eq!(u32_at(6 + 8) as usize, second - first, "taille de la première image, masque compris");
        assert_eq!((u32_at(first), u32_at(first + 4), u32_at(first + 8)), (40, 16, 32), "hauteur doublée : image et masque");
        assert_eq!(f[first + 40], 7);
        assert_eq!(f[second + 40], 9);
        assert_eq!(f.len(), second + 40 + 48 * 48 * 4 + 8 * 48);
    }

    #[test]
    fn an_icon_without_alpha_takes_its_transparency_from_the_mask() {
        let mut old = vec![10, 20, 30, 0, 40, 50, 60, 0];
        alpha_from_mask(&mut old, &[255, 255, 255, 0, 0, 0, 0, 0]);
        assert_eq!(old, [10, 20, 30, 0, 40, 50, 60, 255]);
        let mut modern = vec![10, 20, 30, 128, 40, 50, 60, 0];
        alpha_from_mask(&mut modern, &[0; 8]);
        assert_eq!(modern, [10, 20, 30, 128, 40, 50, 60, 0], "une icône qui a son alpha le garde");
    }
}
