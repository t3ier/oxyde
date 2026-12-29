//! La pastille posée sur l'icône près de l'horloge. L'icône est copiée pixel à pixel : sa transparence est gardée.
use windows_sys::Win32::{
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::{CreateIconIndirect, DrawIconEx, DI_NORMAL, HICON, ICONINFO},
};

const ORANGE: [u32; 3] = [0xF5, 0x82, 0x20];

/// Les pixels (ARGB, alpha non prémultiplié) de l'icône de côté `size`, pastille comprise.
pub fn pixels(icon: HICON, size: i32) -> Option<Vec<u32>> {
    let header = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: size, biHeight: -size, biPlanes: 1, biBitCount: 32, ..Default::default() };
    // SAFETY: la section fait `size`² pixels de 32 bits, lue avant sa destruction ; contexte et bitmap libérés ici.
    let mut px = unsafe {
        let mut bits = std::ptr::null_mut();
        let dc = CreateCompatibleDC(std::ptr::null_mut());
        let info = BITMAPINFO { bmiHeader: header, ..std::mem::zeroed() };
        let bmp = CreateDIBSection(dc, &info, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        if bmp.is_null() {
            DeleteDC(dc);
            return None;
        }
        let old = SelectObject(dc, bmp as _);
        DrawIconEx(dc, 0, 0, icon, size, size, 0, std::ptr::null_mut(), DI_NORMAL);
        GdiFlush();
        let px = std::slice::from_raw_parts(bits as *const u32, (size * size) as usize).to_vec();
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
        px
    };
    for p in &mut px {
        // Windows dessine en alpha prémultiplié ; une icône attend l'alpha simple
        let a = *p >> 24;
        if a > 0 && a < 255 {
            let c = |s: u32| (((*p >> s) & 255) * 255 / a).min(255) << s;
            *p = a << 24 | c(16) | c(8) | c(0);
        }
    }
    dot(&mut px, size);
    Some(px)
}

/// Un disque lissé en bas à droite.
fn dot(px: &mut [u32], size: i32) {
    let radius = size as f32 * 0.25;
    let centre = size as f32 - radius;
    for y in 0..size {
        for x in 0..size {
            let (dx, dy) = (x as f32 + 0.5 - centre, y as f32 + 0.5 - centre);
            let cover = (radius + 0.5 - (dx * dx + dy * dy).sqrt()).clamp(0.0, 1.0);
            if cover == 0.0 {
                continue;
            }
            let p = &mut px[(y * size + x) as usize];
            let under = (*p >> 24) as f32 / 255.0;
            let out = cover + under * (1.0 - cover);
            let c = |s: u32, top: u32| (((top as f32 * cover + ((*p >> s) & 255) as f32 * under * (1.0 - cover)) / out) as u32) << s;
            *p = ((out * 255.0) as u32) << 24 | c(16, ORANGE[0]) | c(8, ORANGE[1]) | c(0, ORANGE[2]);
        }
    }
}

/// L'icône avec sa pastille ; à détruire par l'appelant.
pub fn icon(base: HICON, size: i32) -> Option<HICON> {
    let px = pixels(base, size)?;
    // SAFETY: les bitmaps sont copiés par `CreateIconIndirect`, puis détruits.
    unsafe {
        let color = CreateBitmap(size, size, 1, 32, px.as_ptr() as *const _);
        let mask = CreateBitmap(size, size, 1, 1, std::ptr::null());
        let info = ICONINFO { fIcon: 1, xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let out = CreateIconIndirect(&info);
        DeleteObject(color as _);
        DeleteObject(mask as _);
        (!out.is_null()).then_some(out)
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_dot_covers_the_corner_only() {
        let mut px = vec![0u32; 256];
        super::dot(&mut px, 16);
        assert_eq!((px[0], px[11 * 16 + 11]), (0, 0xFFF5_8220));
    }
}
