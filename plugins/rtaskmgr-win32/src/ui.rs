//! Thème, polices et primitives de dessin (GDI) dans le style du gestionnaire de tâches Windows 11.
use oxyde_common::design::gab::*;
use std::ptr::null_mut;
use winapi::shared::windef::{HDC, HFONT, HGDIOBJ, RECT};
use winapi::um::{wingdi::*, winuser::*};

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Rgb(pub u8, pub u8, pub u8);

impl Rgb {
    pub fn c(self) -> u32 {
        self.0 as u32 | (self.1 as u32) << 8 | (self.2 as u32) << 16
    }
    /// Depuis un COLORREF de la charte (`pal()`, `design::*`).
    pub fn from_c(c: u32) -> Rgb {
        Rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
    }
    pub fn lerp(self, o: Rgb, t: f32) -> Rgb {
        Rgb::from_c(oxyde_common::style::mix(self.c(), o.c(), t))
    }
}

/// Les couleurs de la charte (`style::pal()`, `card()`, `design::*`), au format du dessin de ce programme.
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub bg: Rgb,    // fond de fenêtre
    pub nav: Rgb,   // volet latéral
    pub panel: Rgb, // cartes, listes, champs
    pub text: Rgb,
    pub dim: Rgb,   // texte secondaire
    pub border: Rgb,
    pub sel: Rgb,   // ligne sélectionnée (anthracite) ; navigation : `nav_sel`
    pub nav_sel: Rgb,  // élément actif du volet latéral (selected())
    pub hover: Rgb,    // survol d'une ligne (sur une carte)
    pub bg_hover: Rgb, // survol sur le fond
    pub track_off: Rgb,
    pub accent: Rgb,
    pub on_accent: Rgb,
    pub good: Rgb,
    pub warn: Rgb,
    pub bad: Rgb,
    pub heat0: Rgb, // surbrillance des cellules : de la valeur faible...
    pub heat1: Rgb, // ... à la valeur forte (dérivés de l'atone : jamais de teinte)
    pub head: Rgb,      // en-têtes de colonnes : fond_2
    pub on_sel: Rgb,    // texte sur une ligne sélectionnée (sur_anthracite)
    pub sel_hover: Rgb, // survol d'une ligne sélectionnée (anthracite_2)
    pub atone: Rgb,     // en-têtes, aides, chevrons
    pub texte_2: Rgb,   // valeur secondaire
    pub discret: Rgb,   // pastille éteinte, état vide
    pub orange: Rgb,    // focus clavier et progression seulement
    pub halo: Rgb,      // halo du focus
}

/// Le thème courant : clair ou sombre selon Windows (ou `OXYDE_THEME`), accent de Windows.
pub fn theme() -> Theme {
    use oxyde_common::{design as d, style as st};
    let (p, card) = (st::pal(), st::card());
    let c = Rgb::from_c;
    Theme {
        dark: !st::style().light(),
        bg: c(p.bg),
        nav: c(d::side()),
        panel: c(card),
        text: c(d::texte()),
        dim: c(d::atone()),
        border: c(d::divider()),
        sel: c(d::anthracite()), // sélection d'une ligne de tableau : anthracite (COU-4)
        nav_sel: c(d::selected()),
        hover: c(d::row_hover()),
        bg_hover: c(d::fond_3()),
        track_off: c(d::track_off()),
        accent: c(d::anthracite()),
        on_accent: c(d::sur_anthracite()),
        good: c(d::succes()),
        warn: c(d::alerte()),
        bad: c(d::erreur()),
        heat0: c(card),
        heat1: c(st::mix(card, d::atone(), 0.42)),
        head: c(d::fond_2()),
        on_sel: c(d::sur_anthracite()),
        sel_hover: c(d::anthracite_2()),
        atone: c(d::atone()),
        texte_2: c(d::texte_2()),
        discret: c(d::discret()),
        orange: c(d::orange()),
        halo: c(d::focus_halo()),
    }
}

#[derive(Clone, Copy, PartialEq)]
pub struct R {
    pub l: i32,
    pub t: i32,
    pub r: i32,
    pub b: i32,
}

impl R {
    pub fn new(l: i32, t: i32, r: i32, b: i32) -> R {
        R { l, t, r, b }
    }
    pub fn w(&self) -> i32 {
        self.r - self.l
    }
    pub fn h(&self) -> i32 {
        self.b - self.t
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.l && x < self.r && y >= self.t && y < self.b
    }
    pub fn inset(&self, d: i32) -> R {
        R::new(self.l + d, self.t + d, self.r - d, self.b - d)
    }
    pub fn rc(&self) -> RECT {
        RECT { left: self.l, top: self.t, right: self.r, bottom: self.b }
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Font {
    Ui,       // texte principal
    Small,    // petit
    Semibold, // titres de colonnes/sections
    Title,    // titre de page, grand nombre (TITLE 20/600)
    Big,      // grand chiffre d'un en-tête (SUBTITLE 20/600)
    Icons,    // icônes d'en-tête (ICON_M)
    IconsSm,  // icônes de listes, de menu latéral et d'outils (ICON_S)
    Head,     // en-têtes de colonnes (COLUMN_HEAD 12/400, sans capitales : comme l'Explorateur)
    Heading,  // nom d'appareil, titre d'un état vide (HEADING 18/600)
    IconsL,   // icône d'un état vide (ICON_L)
}

pub struct Fonts {
    f: [HFONT; 10],
}

fn mk(face: &str, px: i32, weight: i32) -> HFONT {
    let w: Vec<u16> = face.encode_utf16().chain(Some(0)).collect();
    unsafe { CreateFontW(-px, 0, 0, 0, weight, 0, 0, 0, DEFAULT_CHARSET, 0, 0, CLEARTYPE_QUALITY, 0, w.as_ptr()) }
}

impl Fonts {
    /// Les crans de `design::Type` (12/14/18/20) à l'échelle `s` ; la famille vient de `Type::face()`.
    pub fn new(s: f64) -> Fonts {
        use oxyde_common::design::{FILE_TEXT, BODY, COLUMN_HEAD, CAPTION, HEADING, ICON_L, ICON_M, ICON_S, SUBTITLE, TITLE, Type};
        let t = |t: Type| mk(t.face(), (t.px as f64 * s).round() as i32, t.weight);
        let icons = |px: i32| mk(oxyde_common::style::icon_face(), (px as f64 * s).round() as i32, 400);
        Fonts { f: [t(FILE_TEXT), t(CAPTION), t(BODY), t(TITLE), t(SUBTITLE), icons(ICON_M), icons(ICON_S), t(COLUMN_HEAD), t(HEADING), icons(ICON_L)] }
    }
    pub fn get(&self, f: Font) -> HFONT {
        self.f[f as usize]
    }
}

impl Drop for Fonts {
    fn drop(&mut self) {
        for f in self.f {
            unsafe { DeleteObject(f as HGDIOBJ) };
        }
    }
}

/// GDI+ démarré une fois pour le processus (formes anti-crénelées).
fn gdip_start() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
    });
}

/// Contexte de dessin : DC + échelle + thème + polices.
pub struct G<'a> {
    pub dc: HDC,
    pub s: f64,
    pub th: Theme,
    pub fonts: &'a Fonts,
}

impl<'a> G<'a> {
    pub fn px(&self, v: f64) -> i32 {
        (v * self.s).round() as i32
    }

    /// Une valeur de la grille de la charte (`design::SP_*`, `R_*`, `H_*`) à l'échelle.
    pub fn sp(&self, v: i32) -> i32 {
        (v as f64 * self.s).round() as i32
    }

    /// Découpe en rectangle arrondi (rayon en px logiques).
    pub fn clip_round(&self, r: R, radius: i32) {
        unsafe {
            let d = self.sp(radius).min(r.h() / 2).min(r.w() / 2) * 2;
            let rgn = CreateRoundRectRgn(r.l, r.t, r.r + 1, r.b + 1, d, d);
            SelectClipRgn(self.dc, rgn);
            DeleteObject(rgn as HGDIOBJ);
        }
    }

    pub fn fill(&self, r: R, c: Rgb) {
        unsafe {
            let b = CreateSolidBrush(c.c());
            FillRect(self.dc, &r.rc(), b);
            DeleteObject(b as HGDIOBJ);
        }
    }

    pub fn hline(&self, x0: i32, x1: i32, y: i32, c: Rgb) {
        self.fill(R::new(x0, y, x1, y + 1.max(self.px(G1 as f64) / 2)), c)
    }

    pub fn vline(&self, x: i32, y0: i32, y1: i32, c: Rgb) {
        self.fill(R::new(x, y0, x + 1.max(self.px(G1 as f64) / 2), y1), c)
    }

    /// Ombre forte d'un élément flottant (infobulle, notification) : couches translucides décalées vers le bas.
    pub fn shadow(&self, r: R, radius: i32) {
        let a = oxyde_common::design::shadow_alpha() as u32;
        let c = Rgb::from_c(oxyde_common::design::shadow_color());
        let (dy, spread) = (self.sp(oxyde_common::design::SHADOW_Y) / 2, self.sp(oxyde_common::design::SHADOW_BLUR) / 3);
        for i in (1..=6).rev() {
            let grow = spread * i / 6;
            let alpha = (a * 18 / 100 / 6 + 1).min(255);
            self.round_argb(R::new(r.l - grow, r.t - grow + dy, r.r + grow, r.b + grow + dy), self.sp(radius) + grow, Some((c, alpha as u8)), None);
        }
    }

    /// Rectangle arrondi anti-crénelé (GDI+), bordure de 1 px à l'intérieur ; le rayon est borné à la moitié du plus petit côté
    /// (une pilule ou une pastille ronde passe `R_PILL`). `r` est inclusif, comme l'ancien `RoundRect`.
    pub fn round(&self, r: R, radius: i32, fill: Option<Rgb>, border: Option<Rgb>) {
        self.round_argb(r, radius, fill.map(|c| (c, 255)), border.map(|c| (c, 255)));
    }

    /// Comme `round`, avec une opacité (0..255) par couleur ; `radius` est ici en px physiques.
    pub fn round_argb(&self, r: R, radius: i32, fill: Option<(Rgb, u8)>, border: Option<(Rgb, u8)>) {
        use windows_sys::Win32::Graphics::GdiPlus::*;
        if fill.is_none() && border.is_none() {
            return;
        }
        gdip_start();
        let argb = |c: (Rgb, u8)| (c.1 as u32) << 24 | (c.0.0 as u32) << 16 | (c.0.1 as u32) << 8 | c.0.2 as u32;
        unsafe {
            let mut g: *mut GpGraphics = null_mut();
            GdipCreateFromHDC(self.dc as _, &mut g);
            if g.is_null() {
                return;
            }
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            let shape = |x: f32, y: f32, w: f32, h: f32| -> *mut GpPath {
                let mut path: *mut GpPath = null_mut();
                GdipCreatePath(FillModeAlternate, &mut path);
                let rad = (radius as f32).min(w / 2.0).min(h / 2.0);
                if rad < 1.0 {
                    GdipAddPathRectangle(path, x, y, w, h);
                } else {
                    let d = rad * 2.0;
                    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
                    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
                    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
                    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
                    GdipClosePathFigure(path);
                }
                path
            };
            let (x, y, w, h) = (r.l as f32, r.t as f32, (r.w() + 1) as f32, (r.h() + 1) as f32);
            if let Some(c) = fill {
                let mut b: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(argb(c), &mut b);
                let p = shape(x, y, w, h);
                GdipFillPath(g, b as *mut GpBrush, p);
                GdipDeletePath(p);
                GdipDeleteBrush(b as *mut GpBrush);
            }
            if let Some(c) = border {
                let mut pen: *mut GpPen = null_mut();
                GdipCreatePen1(argb(c), 1.0, UnitPixel, &mut pen);
                let p = shape(x + 0.5, y + 0.5, w - 1.0, h - 1.0);
                GdipDrawPath(g, pen, p);
                GdipDeletePath(p);
                GdipDeletePen(pen);
            }
            GdipDeleteGraphics(g);
        }
    }

    /// Texte dans un rectangle. `flags` : DT_* ; par défaut à gauche, centré verticalement, avec points de suspension.
    pub fn text_in(&self, r: R, s: &str, f: Font, c: Rgb, flags: u32) {
        if s.is_empty() {
            return;
        }
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, c.c());
            let mut rc = r.rc();
            DrawTextW(self.dc, w.as_ptr(), w.len() as i32, &mut rc, flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }

    pub fn text(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    /// En-tête de colonne : 12/400 `atone()`, sans capitales ni espacement (Windows 11) ; `right` aligne à droite.
    pub fn head(&self, r: R, s: &str, c: Rgb, right: bool) {
        self.text_in(r, s, Font::Head, c, if right { DT_RIGHT } else { DT_LEFT } | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
    }

    pub fn text_right(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    pub fn text_center(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    /// Hauteur d'un texte à retour à la ligne pour une largeur donnée.
    pub fn wrap_h(&self, s: &str, f: Font, w: i32) -> i32 {
        let ws: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let mut rc = RECT { left: 0, top: 0, right: w.max(10), bottom: 0 };
            DrawTextW(self.dc, ws.as_ptr(), ws.len() as i32, &mut rc, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
            SelectObject(self.dc, old);
            rc.bottom
        }
    }

    pub fn text_wrapped(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_TOP | DT_WORDBREAK);
    }

    pub fn text_w(&self, s: &str, f: Font) -> i32 {
        let w: Vec<u16> = s.encode_utf16().collect();
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let mut sz = std::mem::zeroed();
            GetTextExtentPoint32W(self.dc, w.as_ptr(), w.len() as i32, &mut sz);
            SelectObject(self.dc, old);
            sz.cx
        }
    }

    /// Glyphe de `design::icon` centré dans le rectangle (`small` : 16 px, sinon 20 px).
    pub fn glyph(&self, r: R, ch: &str, c: Rgb, small: bool) {
        self.glyph_in(r, ch, if small { Font::IconsSm } else { Font::Icons }, c);
    }

    /// Glyphe dans un cran précis (`Font::IconsSm` 16, `Icons` 20, `IconsL` 24).
    /// Centré sur l'encre du glyphe (GetGlyphOutline) et non sur la boîte de ligne de la police : les glyphes de Segoe Fluent Icons
    /// ont des marges asymétriques, DT_VCENTER les laisserait décalés dans leur pastille ou leur bouton.
    pub fn glyph_in(&self, r: R, ch: &str, f: Font, c: Rgb) {
        let Some(code) = ch.encode_utf16().next().filter(|_| ch.chars().count() == 1) else { return self.text_center(r, ch, f, c) };
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let mut gm: GLYPHMETRICS = std::mem::zeroed();
            let mat = MAT2 { eM11: FIXED { fract: 0, value: 1 }, eM12: FIXED { fract: 0, value: 0 }, eM21: FIXED { fract: 0, value: 0 }, eM22: FIXED { fract: 0, value: 1 } };
            let rc = GetGlyphOutlineW(self.dc, code as u32, GGO_METRICS, &mut gm, 0, null_mut(), &mat);
            if rc == GDI_ERROR || gm.gmBlackBoxX == 0 || gm.gmBlackBoxY == 0 {
                SelectObject(self.dc, old);
                return self.text_center(r, ch, f, c);
            }
            let (cx, cy) = ((r.l + r.r) as f64 / 2.0, (r.t + r.b) as f64 / 2.0);
            let x = (cx - gm.gmptGlyphOrigin.x as f64 - gm.gmBlackBoxX as f64 / 2.0).round() as i32;
            let base = (cy + gm.gmptGlyphOrigin.y as f64 - gm.gmBlackBoxY as f64 / 2.0).round() as i32;
            let prev = SetTextAlign(self.dc, TA_LEFT | TA_BASELINE);
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, c.c());
            TextOutW(self.dc, x, base, &code, 1);
            SetTextAlign(self.dc, prev);
            SelectObject(self.dc, old);
        }
    }

    /// Comme `polyline`, en coordonnées décimales : une courbe de 60 points sur 72 px ne tombe plus sur la grille des pixels
    /// (les miniatures étaient crénelées).
    pub fn polyline_f(&self, pts: &[(f32, f32)], c: Rgb, width: f32) {
        use windows_sys::Win32::Graphics::GdiPlus::*;
        if pts.len() < 2 {
            return;
        }
        gdip_start();
        unsafe {
            let mut gr: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(self.dc as _, &mut gr) != 0 || gr.is_null() {
                return;
            }
            GdipSetSmoothingMode(gr, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(gr, PixelOffsetModeHalf);
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(0xFF00_0000 | (c.c() & 255) << 16 | (c.c() & 0xFF00) | (c.c() >> 16 & 255), width, UnitPixel, &mut pen);
            GdipSetPenLineJoin(pen, LineJoinRound);
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            let v: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
            GdipDrawLines(gr, pen, v.as_ptr(), v.len() as i32);
            GdipDeletePen(pen);
            GdipDeleteGraphics(gr);
        }
    }

    /// Comme `polygon`, en coordonnées décimales.
    pub fn polygon_f(&self, pts: &[(f32, f32)], c: Rgb) {
        use windows_sys::Win32::Graphics::GdiPlus::*;
        if pts.len() < 3 {
            return;
        }
        gdip_start();
        unsafe {
            let mut gr: *mut GpGraphics = null_mut();
            if GdipCreateFromHDC(self.dc as _, &mut gr) != 0 || gr.is_null() {
                return;
            }
            GdipSetSmoothingMode(gr, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(gr, PixelOffsetModeHalf);
            let mut br: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(0xFF00_0000 | (c.c() & 255) << 16 | (c.c() & 0xFF00) | (c.c() >> 16 & 255), &mut br);
            let v: Vec<PointF> = pts.iter().map(|p| PointF { X: p.0, Y: p.1 }).collect();
            GdipFillPolygon(gr, br as *mut GpBrush, v.as_ptr(), v.len() as i32, FillModeAlternate);
            GdipDeleteBrush(br as *mut GpBrush);
            GdipDeleteGraphics(gr);
        }
    }

    /// Disque plein anti-crénelé (repère sur une courbe) avec un anneau de la couleur du fond.
    pub fn dot(&self, cx: i32, cy: i32, radius: i32, c: Rgb, ring: Rgb) {
        self.round(R::new(cx - radius - 2, cy - radius - 2, cx + radius + 2, cy + radius + 2), radius + 2, Some(ring), None);
        self.round(R::new(cx - radius, cy - radius, cx + radius, cy + radius), radius, Some(c), None);
    }

    pub fn icon(&self, hicon: isize, x: i32, y: i32, size: i32) {
        if hicon != 0 {
            unsafe { DrawIconEx(self.dc, x, y, hicon as _, size, size, 0, null_mut(), 3 /*DI_NORMAL*/) };
        }
    }

    pub fn clip(&self, r: R) {
        unsafe {
            let rgn = CreateRectRgn(r.l, r.t, r.r, r.b);
            SelectClipRgn(self.dc, rgn);
            DeleteObject(rgn as HGDIOBJ);
        }
    }

    pub fn unclip(&self) {
        unsafe { SelectClipRgn(self.dc, null_mut()) };
    }
}

/// Teinte d'une cellule « chaleur » selon sa part de l'échelle (racine : les petites valeurs restent visibles) ; du fond de carte à l'atone.
pub fn heat(th: &Theme, value: f64, scale: f64) -> Rgb {
    th.heat0.lerp(th.heat1, ((value / scale).max(0.0).sqrt()) as f32)
}

/// Unités lisibles.
pub fn fmt_mem(bytes: u64) -> String {
    let mb = bytes as f64 / 1_048_576.0;
    if mb >= 1000.0 { format!("{} Mo", group_thousands(mb as u64)) } else if mb >= 100.0 { format!("{} Mo", crate::model::dec(mb, 0)) } else { format!("{} Mo", crate::model::dec(mb, 1)) }
}

pub fn group_thousands(n: u64) -> String {
    let s = n.to_string();
    let mut out = String::new();
    for (i, c) in s.chars().enumerate() {
        if i > 0 && (s.len() - i).is_multiple_of(3) {
            out.push(' ');
        }
        out.push(c);
    }
    out
}




pub fn fmt_uptime(secs: u64) -> String {
    format!("{}:{:02}:{:02}:{:02}", secs / 86400, secs / 3600 % 24, secs / 60 % 60, secs % 60)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn formats() {
        assert_eq!(group_thousands(3572), "3 572");
        assert_eq!(group_thousands(12), "12");
        assert_eq!(fmt_mem(3_746_000_000), "3 572 Mo");
        assert_eq!(fmt_uptime(2 * 86400 + 18 * 3600 + 27 * 60 + 54), "2:18:27:54");
    }

    #[test]
    fn heat_is_monotonic_and_clamped() {
        let t = theme();
        assert_eq!(heat(&t, 0.0, 50.0), t.heat0);
        assert_eq!(heat(&t, 500.0, 50.0), t.heat1);
        let (a, b) = (heat(&t, 5.0, 50.0), heat(&t, 25.0, 50.0));
        let dist = |c: Rgb| (c.0 as i32 - t.heat0.0 as i32).abs() + (c.1 as i32 - t.heat0.1 as i32).abs() + (c.2 as i32 - t.heat0.2 as i32).abs();
        assert!(dist(b) > dist(a));
    }

    #[test]
    fn lerp_endpoints() {
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 0.0), Rgb(0, 0, 0));
        assert_eq!(Rgb(0, 0, 0).lerp(Rgb(100, 200, 50), 1.0), Rgb(100, 200, 50));
    }
}
