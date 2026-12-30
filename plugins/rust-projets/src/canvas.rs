//! Dessin GDI aux jetons de la charte : texte, fonds arrondis, glyphes, icônes de site.
use oxyde_common::{design::{self, Type}, style, wstr::wide};
use std::{cell::RefCell, collections::HashMap, path::{Path, PathBuf}, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
};

pub const LEFT: u32 = DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
pub const CENTER: u32 = DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX;
pub const RIGHT: u32 = DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX;
pub const WRAP: u32 = DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX;

thread_local! {
    static FONTS: RefCell<HashMap<(i32, i32, bool), usize>> = RefCell::new(HashMap::new());
    static IMAGES: RefCell<HashMap<PathBuf, usize>> = RefCell::new(HashMap::new());
}

/// Police de texte (`icon` faux) ou d'icônes, à `px` pixels réels ; gardée pour la durée du programme.
pub fn font(px: i32, weight: i32, icon: bool) -> HFONT {
    FONTS.with_borrow_mut(|f| {
        *f.entry((px, weight, icon)).or_insert_with(|| {
            let face = wide(if icon { style::icon_face() } else { style::sans_face() });
            // SAFETY: `face` vit pendant l'appel ; la police est gardée dans le cache.
            unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr()) as usize }
        }) as HFONT
    })
}

/// Hauteur d'un texte à la ligne dans une largeur donnée (pixels réels).
pub fn text_height(s: &str, t: Type, dpi: i32, width: i32) -> i32 {
    let w: Vec<u16> = if s.is_empty() { vec![b' ' as u16] } else { s.encode_utf16().collect() };
    let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
    // SAFETY: contexte de l'écran rendu aussitôt ; `w` vit pendant l'appel.
    unsafe {
        let dc = GetDC(null_mut());
        let old = SelectObject(dc, font(t.px * dpi / 96, t.weight, false) as _);
        DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut r, WRAP | DT_CALCRECT);
        SelectObject(dc, old);
        ReleaseDC(null_mut(), dc);
    }
    r.bottom
}

pub struct Canvas {
    pub dc: HDC,
    pub dpi: i32,
}

impl Canvas {
    pub fn sc(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }

    pub fn fill(&self, r: RECT, color: u32, radius: i32, border: Option<(u32, i32)>) {
        // SAFETY: `dc` est le tampon de dessin courant ; chaque objet créé est désélectionné puis détruit.
        unsafe {
            let brush = CreateSolidBrush(color);
            let (bc, bw) = border.unwrap_or((color, 1));
            let pen = CreatePen(PS_INSIDEFRAME, self.sc(bw).max(1), bc);
            let (ob, op) = (SelectObject(self.dc, brush as _), SelectObject(self.dc, pen as _));
            let d = self.sc(radius.min(design::gab::G100)) * 2;
            RoundRect(self.dc, r.left, r.top, r.right, r.bottom, d, d);
            SelectObject(self.dc, ob);
            SelectObject(self.dc, op);
            DeleteObject(brush as _);
            DeleteObject(pen as _);
        }
    }

    /// Contour seul (focus clavier).
    pub fn outline(&self, r: RECT, color: u32, radius: i32) {
        // SAFETY: idem ; le pinceau creux est un objet du système.
        unsafe {
            let pen = CreatePen(PS_INSIDEFRAME, self.sc(design::gab::G2), color);
            let (ob, op) = (SelectObject(self.dc, GetStockObject(NULL_BRUSH)), SelectObject(self.dc, pen as _));
            let d = self.sc(radius) * 2;
            RoundRect(self.dc, r.left, r.top, r.right, r.bottom, d, d);
            SelectObject(self.dc, ob);
            SelectObject(self.dc, op);
            DeleteObject(pen as _);
        }
    }

    fn draw(&self, s: &str, mut r: RECT, f: HFONT, color: u32, flags: u32) {
        // un texte vide n'a pas de tampon : `DrawTextW` y lirait une adresse invalide
        if s.is_empty() {
            return;
        }
        let w: Vec<u16> = s.encode_utf16().collect();
        // SAFETY: `w` vit pendant l'appel et sa longueur est passée.
        unsafe {
            let old = SelectObject(self.dc, f as _);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, color);
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut r, flags);
            SelectObject(self.dc, old);
        }
    }

    pub fn text(&self, s: &str, r: RECT, t: Type, color: u32, flags: u32) {
        self.draw(s, r, font(self.sc(t.px), t.weight, false), color, flags);
    }

    /// La largeur d'un texte d'une ligne.
    pub fn text_width(&self, s: &str, t: Type) -> i32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        let mut size = windows_sys::Win32::Foundation::SIZE { cx: 0, cy: 0 };
        // SAFETY: la police reste sélectionnée le temps de la mesure ; `w` a la longueur annoncée.
        unsafe {
            let old = SelectObject(self.dc, font(self.sc(t.px), t.weight, false) as _);
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut size);
            SelectObject(self.dc, old);
        }
        size.cx
    }

    pub fn glyph(&self, g: &str, r: RECT, px: i32, color: u32) {
        self.draw(g, r, font(self.sc(px), 400, true), color, CENTER);
    }

    /// L'image du fichier ajustée au rectangle ; `false` si elle ne se lit pas.
    pub fn image(&self, path: &Path, r: RECT) -> bool {
        let img = IMAGES.with_borrow_mut(|m| {
            *m.entry(path.to_path_buf()).or_insert_with(|| {
                let w = wide(&path.to_string_lossy());
                let mut bmp: *mut GpBitmap = null_mut();
                // SAFETY: GDI+ est démarré au lancement ; `w` vit pendant l'appel.
                unsafe { GdipCreateBitmapFromFile(w.as_ptr(), &mut bmp) };
                bmp as usize
            })
        });
        if img == 0 {
            return false;
        }
        // SAFETY: `img` est une image GDI+ vivante du cache.
        unsafe {
            let mut g: *mut GpGraphics = null_mut();
            GdipCreateFromHDC(self.dc, &mut g);
            GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
            GdipDrawImageRectI(g, img as *mut GpImage, r.left, r.top, r.right - r.left, r.bottom - r.top);
            GdipDeleteGraphics(g);
        }
        true
    }
}

/// Libère l'image d'un fichier avant qu'il soit remplacé (GDI+ le garde ouvert).
pub fn forget_image(path: &Path) {
    if let Some(i) = IMAGES.with_borrow_mut(|m| m.remove(path))
        && i != 0
    {
        // SAFETY: retirée du cache : plus personne ne s'en sert.
        unsafe { GdipDisposeImage(i as *mut GpImage) };
    }
}

/// Assombrit une zone sans la masquer (GDI+ : GDI ne connaît pas la transparence).
pub fn scrim(dc: windows_sys::Win32::Graphics::Gdi::HDC, r: windows_sys::Win32::Foundation::RECT) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    // SAFETY: les objets GDI+ sont créés, utilisés et détruits ici, sur un contexte vivant.
    unsafe {
        let (mut g, mut brush) = (std::ptr::null_mut::<GpGraphics>(), std::ptr::null_mut::<GpSolidFill>());
        if GdipCreateFromHDC(dc, &mut g) != Ok {
            return;
        }
        GdipCreateSolidFill(0x5900_0000, &mut brush);
        GdipFillRectangleI(g, brush as *mut GpBrush, r.left, r.top, r.right - r.left, r.bottom - r.top);
        GdipDeleteBrush(brush as *mut GpBrush);
        GdipDeleteGraphics(g);
    }
}
