//! Images des éléments du menu au format de la charte : rééchantillonnées une seule fois par ouverture du menu (pas à chaque
//! WM_PAINT, qui se produit à chaque survol), puis dessinées telles quelles.
use super::*;

thread_local! {
    /// (image d'origine, taille voulue) -> image prête à dessiner ; vidée à la fermeture du menu, qui détruit les images d'origine.
    static READY: RefCell<std::collections::HashMap<(usize, i32), usize>> = RefCell::default();
}

/// Libère les images prêtes : à appeler quand le dernier niveau du menu se ferme.
pub(super) fn clear() {
    for (_, h) in READY.with_borrow_mut(|m| m.drain().collect::<Vec<_>>()) { unsafe { DeleteObject(h as _) }; }
}

/// L'image `bmp` à `s` x `s` pixels, avec alpha prémultiplié ; null si elle n'est pas lisible.
pub(super) unsafe fn ready(dc: HDC, bmp: HBITMAP, s: i32) -> HBITMAP {
    if let Some(h) = READY.with_borrow(|m| m.get(&(bmp as usize, s)).copied()) { return h as HBITMAP; }
    let out = unsafe { build(dc, bmp, s) };
    if !out.is_null() { READY.with_borrow_mut(|m| m.insert((bmp as usize, s), out as usize)); }
    out
}

unsafe fn build(dc: HDC, bmp: HBITMAP, s: i32) -> HBITMAP {
    unsafe {
        let mut b: BITMAP = std::mem::zeroed();
        if GetObjectW(bmp as _, size_of::<BITMAP>() as i32, &mut b as *mut _ as *mut _) == 0 || b.bmWidth <= 0 { return null_mut(); }
        let (bw, bh) = (b.bmWidth as usize, b.bmHeight.unsigned_abs() as usize);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: bw as i32, biHeight: -(bh as i32), biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut src = vec![0u32; bw * bh];
        let mem = CreateCompatibleDC(dc);
        let got = GetDIBits(mem, bmp, 0, bh as u32, src.as_mut_ptr() as *mut _, &mut bi, DIB_RGB_COLORS);
        DeleteDC(mem);
        if got == 0 { return null_mut(); }
        let dst = resample(src, bw, bh, s as usize);
        let mut di: BITMAPINFO = std::mem::zeroed();
        di.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: s, biHeight: -s, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let out = CreateDIBSection(dc, &di, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if out.is_null() || bits.is_null() { return null_mut(); }
        std::ptr::copy_nonoverlapping(dst.as_ptr(), bits as *mut u32, dst.len());
        out
    }
}

/// `src` (`bw` x `bh`, BGRA) ramené à `su` x `su` : bilinéaire, 4 x 4 échantillons par pixel, alpha prémultiplié.
/// Une image sans canal alpha (tout à 0) est opaque.
pub(super) fn resample(mut src: Vec<u32>, bw: usize, bh: usize, su: usize) -> Vec<u32> {
    if src.iter().all(|p| p >> 24 == 0) { for p in src.iter_mut() { *p |= 0xFF00_0000; } }
    let mut dst = vec![0u32; su * su];
    let sample = |xx: f32, yy: f32| -> [f32; 4] {
        let (xx, yy) = (xx.clamp(0.0, bw as f32 - 1.0), yy.clamp(0.0, bh as f32 - 1.0));
        let (x0, y0) = (xx as usize, yy as usize);
        let (x1, y1) = ((x0 + 1).min(bw - 1), (y0 + 1).min(bh - 1));
        let (fx, fy) = (xx - x0 as f32, yy - y0 as f32);
        let mut o = [0f32; 4];
        for (c, sh) in [0u32, 8, 16, 24].into_iter().enumerate() {
            let g = |xi: usize, yi: usize| (src[yi * bw + xi] >> sh & 255) as f32;
            o[c] = (g(x0, y0) * (1.0 - fx) + g(x1, y0) * fx) * (1.0 - fy) + (g(x0, y1) * (1.0 - fx) + g(x1, y1) * fx) * fy;
        }
        o
    };
    let (kx, ky) = (bw as f32 / su as f32, bh as f32 / su as f32);
    for dy in 0..su {
        for dx in 0..su {
            let mut acc = [0f32; 4];
            for sy in 0..4 { for sx in 0..4 {
                let o = sample((dx as f32 + (sx as f32 + 0.5) / 4.0) * kx - 0.5, (dy as f32 + (sy as f32 + 0.5) / 4.0) * ky - 0.5);
                for c in 0..4 { acc[c] += o[c]; }
            } }
            let v = |c: usize| (acc[c] / 16.0).round().clamp(0.0, 255.0) as u32;
            dst[dy * su + dx] = v(3) << 24 | v(2) << 16 | v(1) << 8 | v(0);
        }
    }
    dst
}

#[cfg(test)]
mod tests {
    use super::resample;

    #[test]
    fn a_flat_image_stays_flat_at_any_size() {
        let px = 0xFF20_4060u32;
        assert!(resample(vec![px; 16 * 16], 16, 16, 20).iter().all(|&p| p == px));
    }

    #[test]
    fn an_image_without_alpha_becomes_opaque() {
        assert!(resample(vec![0x0010_2030; 4], 2, 2, 4).iter().all(|&p| p >> 24 == 0xFF));
    }
}
