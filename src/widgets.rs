//! La boîte à outils de l'application, à la charte (docs/CHARTE.md) : dessin (GDI+ pour les formes, GDI pour le texte) et
//! composants réutilisables : carte, ligne de réglage, interrupteur 36 x 20, segments, curseur, liste déroulante, boutons
//! (primaire, secondaire, danger, discret), pastille, fil d'Ariane, bandeau. Un nouveau module de l'application les
//! assemble dans sa page (`pages.rs`) : il ne dessine, ne mesure et ne colore jamais lui-même.
//!
//! Mode immédiat : chaque dessin enregistre ses zones cliquables (`Hit`) dans le `Frame` ; la souris et le clavier
//! s'appuient sur celles du dernier dessin. Tout texte passe par un cran de `design::Type`, toute couleur par `design::*`.
use crate::*;
use oxyde_common::design::{self, BODY, CAPTION, H_CONTROL, H_PILL, R_CARD, R_CONTROL, R_ITEM, R_PILL, SWITCH_H, SWITCH_W, Type, icon};
use std::{cell::RefCell, collections::HashMap, rc::Rc};
use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateBitmapFromStream, GdipCreatePen1, GdipDeletePen, GdipDrawImageRectI, GdipDrawPath, GdipSetInterpolationMode, GpBitmap, GpImage, GpPen, UnitPixel};

pub(crate) type Box4 = [f32; 4]; // gauche, haut, droite, bas en px logiques

pub(crate) use oxyde_common::wstr::wide;

/// COLORREF (0x00BBGGRR) + opacité -> ARGB de GDI+.
pub(crate) const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

/// Une couleur à moitié fondue dans son fond : un élément désactivé (ETA-4).
pub(crate) fn faded(c: u32, bg: u32) -> u32 {
    design::blend(c, bg, 0.5)
}

pub(crate) fn inflate(b: Box4, d: f32) -> Box4 {
    [b[0] - d, b[1] - d, b[2] + d, b[3] + d]
}

pub(crate) fn intersect(a: Box4, b: Box4) -> Box4 {
    let r = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if r[2] <= r[0] || r[3] <= r[1] { [0.0; 4] } else { r }
}

pub(crate) fn contains(b: Box4, x: f32, y: f32) -> bool {
    x >= b[0] && x < b[2] && y >= b[1] && y < b[3]
}

// drapeaux de DrawText usuels
pub(crate) const T_L: u32 = DT_LEFT | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS;
pub(crate) const T_R: u32 = DT_RIGHT | DT_SINGLELINE | DT_VCENTER;
pub(crate) const T_C: u32 = DT_CENTER | DT_SINGLELINE | DT_VCENTER;
pub(crate) const T_WRAP: u32 = DT_LEFT | DT_WORDBREAK | DT_EDITCONTROL;
pub(crate) const T_WRAP_C: u32 = DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL;

// ---------- le dessin ----------

/// Un tampon par dessin : GDI+ pour les formes anti-crénelées, puis GDI (ClearType) pour le texte par-dessus.
pub(crate) struct Ui {
    pub dc: HDC,
    pub g: *mut GpGraphics,
    pub s: f32,
}

// Les polices vivent tant que la fenêtre : la clé porte la taille en pixels, un changement de DPI ajoute des entrées (une poignée
// en tout) au lieu de recréer toutes les polices à chaque dessin.
thread_local! { static FONTS: RefCell<HashMap<(i32, i32, &'static str), HFONT>> = RefCell::new(HashMap::new()); }

impl Ui {
    pub(crate) fn new(dc: HDC, g: *mut GpGraphics, s: f32) -> Ui {
        Ui { dc, g, s }
    }
    pub(crate) fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    unsafe fn path(&self, b: Box4, rad: f32) -> *mut GpPath {
        let (s, mut path) = (self.s, null_mut::<GpPath>());
        let (x, y, w, h) = (b[0] * s, b[1] * s, (b[2] - b[0]) * s, (b[3] - b[1]) * s);
        let d = (rad * 2.0 * s).min(h).min(w).max(0.01);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        path
    }
    /// Un rectangle arrondi plein (couleur ARGB de GDI+).
    pub(crate) unsafe fn shape(&self, b: Box4, rad: f32, color: u32) {
        let path = self.path(b, rad);
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(self.g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(path);
    }
    /// Une boîte arrondie, cernée d'un trait de 1 px (`line == fill` : sans trait).
    pub(crate) unsafe fn round(&self, b: Box4, rad: f32, fill: u32, line: u32) {
        if line != fill {
            self.shape(b, rad, argb(line, 255));
            let i = 1.0 / self.s;
            self.shape([b[0] + i, b[1] + i, b[2] - i, b[3] - i], rad - i, argb(fill, 255));
        } else {
            self.shape(b, rad, argb(fill, 255));
        }
    }
    /// Un filet de 1 px.
    pub(crate) unsafe fn hair(&self, x0: f32, x1: f32, y: f32, color: u32) {
        self.shape([x0, y, x1, y + 1.0 / self.s], 0.0, argb(color, 255));
    }
    /// Un disque.
    pub(crate) unsafe fn disc(&self, cx: f32, cy: f32, r: f32, color: u32) {
        self.shape([cx - r, cy - r, cx + r, cy + r], r, argb(color, 255));
    }
    /// Un contour de `w` px (le focus clavier : 2 px orange).
    pub(crate) unsafe fn ring(&self, b: Box4, rad: f32, color: u32, w: f32) {
        let path = self.path([b[0] + w / 2.0, b[1] + w / 2.0, b[2] - w / 2.0, b[3] - w / 2.0], rad);
        let mut pen = null_mut::<GpPen>();
        GdipCreatePen1(argb(color, 255), w * self.s, UnitPixel, &mut pen);
        GdipDrawPath(self.g, pen, path);
        GdipDeletePen(pen);
        GdipDeletePath(path);
    }
    /// L'ombre forte de ce qui flotte (OMB-2) : quelques voiles décalés, jamais sur une carte.
    pub(crate) unsafe fn shadow(&self, b: Box4, rad: f32) {
        let a = design::shadow_alpha() as f32;
        for k in (1..=8).rev() {
            let e = k as f32 * 3.0;
            let o = design::SHADOW_Y as f32 * 0.5;
            self.shape([b[0] - e, b[1] - e + o, b[2] + e, b[3] + e + o], rad + e, argb(design::shadow_color(), (a / 24.0) as u8));
        }
    }
    fn font(&self, px: f32, weight: i32, face: &'static str) -> HFONT {
        let key = (self.px(px), weight, face);
        FONTS.with_borrow_mut(|m| *m.entry(key).or_insert_with(|| unsafe { CreateFontW(-key.0, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr()) }))
    }
    unsafe fn draw(&self, s: &str, b: Box4, f: HFONT, color: u32, flags: u32) {
        let of = SelectObject(self.dc, f);
        SetTextColor(self.dc, color);
        SetBkMode(self.dc, TRANSPARENT as i32);
        let mut r = RECT { left: self.px(b[0]), top: self.px(b[1]), right: self.px(b[2]), bottom: self.px(b[3]) };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        SelectObject(self.dc, of);
    }
    /// Du texte : un cran de l'échelle typographique, rien d'autre.
    pub(crate) unsafe fn text(&self, s: &str, b: Box4, t: Type, color: u32, flags: u32) {
        self.draw(s, b, self.font(t.px as f32, t.weight, t.face()), color, flags);
    }
    /// Un glyphe de Segoe Fluent Icons (`design::icon::*`), `px` de côté.
    pub(crate) unsafe fn glyph(&self, g: &str, b: Box4, px: i32, color: u32) {
        self.draw(g, b, self.font(px as f32, 400, oxyde_common::style::icon_face()), color, T_C);
    }
    /// Hauteur (px logiques) de `s` replié sur `width`.
    pub(crate) unsafe fn measure(&self, s: &str, t: Type, width: f32) -> f32 {
        let f = self.font(t.px as f32, t.weight, t.face());
        let of = SelectObject(self.dc, f);
        let mut r = RECT { left: 0, top: 0, right: self.px(width), bottom: 0 };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
        SelectObject(self.dc, of);
        r.bottom as f32 / self.s
    }
    /// Largeur (px logiques) de `s` sur une ligne.
    pub(crate) unsafe fn text_w(&self, s: &str, t: Type) -> f32 {
        let f = self.font(t.px as f32, t.weight, t.face());
        let of = SelectObject(self.dc, f);
        let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(self.dc, of);
        r.right as f32 / self.s
    }
    /// Ce qui suit reste dans `b` (formes et texte) jusqu'à `unclip`.
    pub(crate) unsafe fn clip(&self, b: Box4) {
        IntersectClipRect(self.dc, self.px(b[0]), self.px(b[1]), self.px(b[2]), self.px(b[3]));
        GdipSetClipRect(self.g, b[0] * self.s, b[1] * self.s, (b[2] - b[0]) * self.s, (b[3] - b[1]) * self.s, CombineModeReplace);
    }
    pub(crate) unsafe fn unclip(&self) {
        SelectClipRgn(self.dc, null_mut());
        GdipResetClip(self.g);
    }
    /// Le logo : symbole blanc sur fond sombre (barre d'application), anthracite sur fond clair.
    pub(crate) unsafe fn logo(&self, x: f32, y: f32, size: f32, white: bool) {
        let Some(img) = logo_bitmap(white) else { return };
        GdipSetInterpolationMode(self.g, 7); // HighQualityBicubic : 1024 px réduits à 24
        GdipDrawImageRectI(self.g, img as *mut GpImage, self.px(x), self.px(y), self.px(size), self.px(size));
    }
}

/// Le PNG décodé une fois par GDI+ (le flux mémoire reste ouvert pour toute la vie du processus).
fn logo_bitmap(white: bool) -> Option<*mut GpBitmap> {
    thread_local! { static BMP: std::cell::Cell<[usize; 2]> = const { std::cell::Cell::new([0; 2]) }; }
    let k = white as usize;
    let cur = BMP.get()[k];
    if cur != 0 {
        return Some(cur as *mut GpBitmap);
    }
    let bytes: &'static [u8] = if white { include_bytes!("../assets/brand/oxyde-blanc.png") } else { include_bytes!("../assets/brand/oxyde.png") };
    unsafe {
        let stream = windows_sys::Win32::UI::Shell::SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        let mut bmp = null_mut::<GpBitmap>();
        if stream.is_null() || GdipCreateBitmapFromStream(stream, &mut bmp) != 0 || bmp.is_null() {
            return None;
        }
        let mut a = BMP.get();
        a[k] = bmp as usize;
        BMP.set(a);
        Some(bmp)
    }
}

// ---------- les zones cliquables ----------

/// Ce qui se passe au clic : la valeur est l'indice du segment, la position du curseur, ou 0.
pub(crate) type Act = Rc<dyn Fn(f32)>;

pub(crate) struct Hit {
    pub r: Box4,
    pub rad: f32,
    pub act: Act,
    /// Curseur : (x0, x1, min, max, pas, valeur) en px logiques pour un curseur qui se tire, `None` sinon.
    pub slider: Option<(f32, f32, f32, f32, f32, f32)>,
    pub hand: bool,
    /// Navigation ou ouverture d'une confirmation : agit même en aperçu (rien d'autre n'y agit).
    pub nav: bool,
}

/// Le dessin en cours : l'outil, les zones enregistrées, ce qui est survolé et ce qui a le focus clavier.
pub(crate) struct Frame<'a> {
    pub ui: &'a Ui,
    pub hits: Vec<Hit>,
    pub hover: Option<usize>,
    pub focus: Option<usize>,
    pub keys: bool,
    /// Zone visible du contenu : les zones cliquables y sont rognées.
    pub vp: Box4,
    pub modal_from: Option<usize>,
    /// Où est la souris (px logiques) : une carte cliquable s'éclaire même quand c'est son interrupteur qui est survolé.
    pub mouse: (f32, f32),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Btn {
    Primary,
    Secondary,
    Danger,
    Ghost,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tone {
    Neutral,
    Succes,
    Alerte,
    Erreur,
    Info,
}

impl Tone {
    pub(crate) fn fg(self) -> u32 {
        match self {
            Tone::Neutral => design::texte_2(),
            Tone::Succes => design::succes(),
            Tone::Alerte => design::alerte(),
            Tone::Erreur => design::erreur(),
            Tone::Info => design::info(),
        }
    }
    pub(crate) fn bg(self) -> u32 {
        match self {
            Tone::Neutral => design::bord(),
            Tone::Succes => design::succes_doux(),
            Tone::Alerte => design::alerte_doux(),
            Tone::Erreur => design::erreur_doux(),
            Tone::Info => design::info_doux(),
        }
    }
}

impl<'a> Frame<'a> {
    pub(crate) fn new(ui: &'a Ui, hover: Option<usize>, focus: Option<usize>, keys: bool, vp: Box4) -> Frame<'a> {
        Frame { ui, hits: Vec::new(), hover, focus, keys, vp, modal_from: None, mouse: (-1.0, -1.0) }
    }

    /// Enregistre une zone et dit si elle est survolée (le premier : `hot`).
    pub(crate) fn add(&mut self, r: Box4, rad: f32, act: Act) -> bool {
        self.add_full(r, rad, act, None, true)
    }
    pub(crate) fn add_full(&mut self, r: Box4, rad: f32, act: Act, slider: Option<(f32, f32, f32, f32, f32, f32)>, hand: bool) -> bool {
        let i = self.hits.len();
        let clipped = if self.modal_from.is_some() { r } else { intersect(r, self.vp) };
        self.hits.push(Hit { r: clipped, rad, act, slider, hand, nav: false });
        self.hover == Some(i)
    }
    /// La dernière zone enregistrée est une navigation : elle répond aussi en aperçu.
    pub(crate) fn mark_nav(&mut self) {
        if let Some(h) = self.hits.last_mut() {
            h.nav = true;
        }
    }
    /// Une zone qui ne fait rien (elle bloque seulement ce qui est dessous : la boîte de confirmation).
    pub(crate) fn block(&mut self, r: Box4) {
        self.hits.push(Hit { r, rad: 0.0, act: Rc::new(|_| {}), slider: None, hand: false, nav: false });
    }
    /// Ce qui suit est au premier plan : seules ces zones reçoivent la souris.
    pub(crate) fn begin_modal(&mut self) {
        self.modal_from = Some(self.hits.len());
    }
    pub(crate) fn over(&self, b: Box4) -> bool {
        crate::ui::MOUSE_DEPENDENT.store(true, std::sync::atomic::Ordering::Relaxed);
        contains(b, self.mouse.0, self.mouse.1)
    }

    pub(crate) unsafe fn btn_w(&self, label: &str, small: bool) -> f32 {
        (self.ui.text_w(label, if small { CAPTION } else { BODY }) + if small { 24.0 } else { 32.0 }).max(if small { 56.0 } else { 80.0 })
    }

    /// Un bouton : primaire (un seul par zone), secondaire, danger (texte `erreur()`, jamais un aplat rouge) ou discret.
    pub(crate) unsafe fn button(&mut self, b: Box4, label: &str, kind: Btn, small: bool, enabled: bool, act: Act) {
        let ui = self.ui;
        let hot = enabled && self.add(b, R_CONTROL as f32, act);
        let (fill, line, fg) = match kind {
            Btn::Primary => (if hot { design::anthracite_2() } else { design::anthracite() }, design::anthracite(), design::sur_anthracite()),
            Btn::Secondary => (if hot { design::fond_3() } else { design::button() }, design::bord(), design::texte()),
            Btn::Danger => (if hot { design::fond_3() } else { design::button() }, design::bord(), design::erreur()),
            Btn::Ghost => (if hot { design::fond_3() } else { design::fond_3() }, design::fond_3(), design::texte()),
        };
        let (fill, line) = if kind == Btn::Ghost && !hot { (self.surface(), self.surface()) } else { (fill, line) };
        let (fill, line, fg) = if enabled { (fill, line, fg) } else { (faded(fill, self.surface()), faded(line, self.surface()), faded(fg, self.surface())) };
        ui.round(b, R_CONTROL as f32, fill, if hot && kind != Btn::Primary { design::discret() } else { line });
        ui.text(label, b, if small { CAPTION } else { BODY }, fg, T_C);
    }

    /// La surface sur laquelle on dessine (pour estomper un élément désactivé).
    pub(crate) fn surface(&self) -> u32 {
        oxyde_common::style::card()
    }

    pub(crate) unsafe fn switch(&mut self, x: f32, y_mid: f32, on: bool, enabled: bool, act: Act) {
        let ui = self.ui;
        let b = [x, y_mid - SWITCH_H as f32 / 2.0, x + SWITCH_W as f32, y_mid + SWITCH_H as f32 / 2.0];
        if enabled {
            self.add(inflate(b, 4.0), R_PILL as f32, act);
            self.mark_nav();
        }
        let (fill, line, thumb) = if on { (design::anthracite(), design::anthracite(), design::sur_anthracite()) } else { (design::fond_3(), design::bord(), design::switch_off_thumb()) };
        let bg = self.surface();
        let (fill, line, thumb) = if enabled { (fill, line, thumb) } else { (faded(fill, bg), faded(line, bg), faded(thumb, bg)) };
        ui.round(b, SWITCH_H as f32 / 2.0, fill, line);
        let k = 12.0;
        let tx = if on { b[2] - 4.0 - k } else { b[0] + 4.0 };
        ui.disc(tx + k / 2.0, y_mid, k / 2.0, thumb);
    }

    pub(crate) unsafe fn pill_w(&self, text: &str) -> f32 {
        self.ui.text_w(text, CAPTION) + 16.0
    }
    /// Une pastille (20 px) dont le bord gauche est `x` : renvoie sa largeur.
    pub(crate) unsafe fn pill(&self, x: f32, y_mid: f32, text: &str, tone: Tone) -> f32 {
        let w = self.pill_w(text);
        let b = [x, y_mid - H_PILL as f32 / 2.0, x + w, y_mid + H_PILL as f32 / 2.0];
        self.ui.round(b, R_PILL as f32, tone.bg(), tone.bg());
        self.ui.text(text, b, CAPTION, tone.fg(), T_C); // 400 : une pastille n'est pas un titre
        w
    }

    pub(crate) unsafe fn seg_w(&self, labels: &[String]) -> f32 {
        labels.iter().map(|l| self.ui.text_w(l, BODY) + 24.0).sum::<f32>() + 4.0
    }
    /// Des segments alignés à droite sur `right` : le choisi est anthracite (COU-4). `act(i)` à chaque clic.
    pub(crate) unsafe fn segments(&mut self, right: f32, y_mid: f32, labels: &[String], cur: Option<usize>, enabled: bool, act: Act) {
        let ui = self.ui;
        let w = self.seg_w(labels);
        let h = H_CONTROL as f32;
        let b = [right - w, y_mid - h / 2.0, right, y_mid + h / 2.0];
        ui.round(b, R_CONTROL as f32, design::fond_3(), design::bord());
        let mut x = b[0] + 2.0;
        for (i, l) in labels.iter().enumerate() {
            let iw = ui.text_w(l, BODY) + 24.0;
            let ib = [x, b[1] + 2.0, x + iw, b[3] - 2.0];
            let a = act.clone();
            let hot = enabled && self.add(ib, R_ITEM as f32, Rc::new(move |_| a(i as f32)));
            let on = cur == Some(i);
            if on {
                ui.round(ib, R_ITEM as f32, design::anthracite(), design::anthracite());
            } else if hot {
                ui.round(ib, R_ITEM as f32, design::bord(), design::bord());
            }
            let fg = if on { design::sur_anthracite() } else { design::texte() };
            ui.text(l, ib, BODY, if enabled { fg } else { faded(fg, design::fond_3()) }, T_C);
            x += iw;
        }
    }

    /// Un curseur de `w` px, alignement à droite sur `right`, suivi de sa valeur (`unit` après le nombre). Il se tire :
    /// la zone enregistre ses bornes, la fenêtre convertit la souris en valeur (`step` : pas).
    pub(crate) unsafe fn slider(&mut self, right: f32, y_mid: f32, (min, max, step): (f32, f32, f32), val: f32, unit: &str, enabled: bool, act: Act) {
        let ui = self.ui;
        let vw = 48.0;
        ui.text(&format!("{}{unit}", val as i32), [right - vw, y_mid - 10.0, right, y_mid + 10.0], BODY, if enabled { design::texte_2() } else { faded(design::texte_2(), self.surface()) }, T_R);
        let (x0, x1) = (right - vw - 8.0 - 168.0 + 8.0, right - vw - 8.0 - 8.0);
        let t = ((val - min) / (max - min)).clamp(0.0, 1.0);
        let tx = x0 + (x1 - x0) * t;
        let bg = self.surface();
        let (track, fill, thumb) = if enabled { (design::bord(), design::anthracite(), design::anthracite()) } else { (design::bord(), faded(design::anthracite(), bg), faded(design::anthracite(), bg)) };
        ui.round([x0, y_mid - 2.0, x1, y_mid + 2.0], 2.0, track, track);
        ui.round([x0, y_mid - 2.0, tx, y_mid + 2.0], 2.0, fill, fill);
        let zone = [x0 - 8.0, y_mid - 12.0, x1 + 8.0, y_mid + 12.0];
        let hot = enabled && self.add_full(zone, R_PILL as f32, act, Some((x0, x1, min, max, step, val)), true);
        ui.disc(tx, y_mid, 8.0, bg);
        ui.disc(tx, y_mid, if hot { 8.0 } else { 7.0 }, thumb);
        ui.disc(tx, y_mid, 3.0, if enabled { design::sur_anthracite() } else { faded(design::sur_anthracite(), bg) });
    }

    /// Le fond d'une carte (PAN-3) : rayon 8 (R_CARD), bordure `bord()`, `card()`, aucune ombre.
    pub(crate) unsafe fn card_bg(&self, b: Box4) {
        self.ui.round(b, R_CARD as f32, self.surface(), design::bord());
    }
}

// ---------- lignes de réglage ----------

pub(crate) const ROW_H: f32 = 48.0; // une ligne libellé + contrôle
pub(crate) const ROW_HINT_H: f32 = 60.0; // avec une aide d'une ligne
pub(crate) const CARD_HEAD: f32 = 44.0;
pub(crate) const CARD_PAD: f32 = 16.0;

/// Le contrôle à droite d'une ligne.
pub(crate) enum Ctl {
    None,
    Switch(bool),
    Seg(Vec<String>, Option<usize>),
    /// (min, max, pas), valeur, unité.
    Slider((f32, f32, f32), f32, &'static str),
    /// Des boutons alignés à droite.
    Buttons(Vec<(String, Btn, Act)>),
    /// Une valeur en lecture seule (version, raccourci).
    Value(String),
}

pub(crate) struct Row {
    pub label: String,
    pub hint: String,
    pub ctl: Ctl,
    pub act: Act,
    pub enabled: bool,
    /// Libellé en `erreur()` (suppression).
    pub danger: bool,
}

impl Row {
    pub(crate) fn new(label: impl Into<String>, ctl: Ctl, act: impl Fn(f32) + 'static) -> Row {
        Row { label: label.into(), hint: String::new(), ctl, act: Rc::new(act), enabled: true, danger: false }
    }
    pub(crate) fn info(label: impl Into<String>, value: impl Into<String>) -> Row {
        Row::new(label, Ctl::Value(value.into()), |_| {})
    }
    pub(crate) fn hint(mut self, h: impl Into<String>) -> Row {
        self.hint = h.into();
        self
    }
    pub(crate) fn enabled(mut self, e: bool) -> Row {
        self.enabled = e;
        self
    }
    pub(crate) fn danger(mut self) -> Row {
        self.danger = true;
        self
    }
    pub(crate) fn switch(label: impl Into<String>, on: bool, act: impl Fn(bool) + 'static) -> Row {
        Row::new(label, Ctl::Switch(on), move |_| act(!on))
    }
    /// Un seul bouton dans la ligne.
    pub(crate) fn button(label: impl Into<String>, text: &str, kind: Btn, act: impl Fn() + 'static) -> Row {
        let a: Act = Rc::new(move |_| act());
        Row::new(label, Ctl::Buttons(vec![(text.to_string(), kind, a)]), |_| {})
    }
}

/// Largeur du contrôle d'une ligne (pour réserver la place du libellé).
unsafe fn ctl_w(f: &Frame, c: &Ctl) -> f32 {
    match c {
        Ctl::None => 0.0,
        Ctl::Switch(_) => SWITCH_W as f32,
        Ctl::Seg(l, _) => f.seg_w(l),
        Ctl::Slider(..) => 168.0 + 48.0 + 8.0,
        Ctl::Buttons(b) => b.iter().map(|(l, ..)| f.btn_w(l, false) + 8.0).sum::<f32>() - 8.0,
        Ctl::Value(v) => f.ui.text_w(v, BODY).min(320.0),
    }
}

unsafe fn row_h(f: &Frame, r: &Row, w: f32) -> f32 {
    if r.hint.is_empty() {
        return ROW_H;
    }
    let avail = w - 2.0 * CARD_PAD - ctl_w(f, &r.ctl) - 16.0;
    let lines = (f.ui.measure(&r.hint, CAPTION, avail) / 15.0).round().max(1.0);
    ROW_HINT_H + (lines - 1.0) * 15.0
}

/// Une carte à lignes : titre `SECTION`, lignes séparées par un filet. Renvoie le `y` sous la carte (+ 12 d'écart).
pub(crate) unsafe fn card(f: &mut Frame, x0: f32, x1: f32, y: f32, title: &str, rows: Vec<Row>) -> f32 {
    let w = x1 - x0;
    let hs: Vec<f32> = rows.iter().map(|r| row_h(f, r, w)).collect();
    let head = if title.is_empty() { 8.0 } else { CARD_HEAD };
    let h = head + hs.iter().sum::<f32>() + 8.0;
    let ui = f.ui;
    if y + h >= f.vp[1] && y <= f.vp[3] {
        f.card_bg([x0, y, x1, y + h]);
        if !title.is_empty() {
            ui.text(title, [x0 + CARD_PAD, y + 8.0, x1 - CARD_PAD, y + head - 4.0], design::SECTION, design::texte(), T_L);
        }
        let mut ry = y + head;
        for (i, (r, rh)) in rows.into_iter().zip(&hs).enumerate() {
            if i > 0 {
                ui.hair(x0 + CARD_PAD, x1 - CARD_PAD, ry, design::bord());
            }
            draw_row(f, [x0, ry, x1, ry + rh], r);
            ry += rh;
        }
    }
    y + h + 12.0
}

/// Une carte-liste (TYP-9) : lignes de 32, texte 12/400, valeur à droite en `atone()`, aucun filet : comme les listes de Fichiers.
pub(crate) unsafe fn list_card(f: &mut Frame, x0: f32, x1: f32, y: f32, title: &str, rows: &[(&str, &str)]) -> f32 {
    let ui = f.ui;
    let h = CARD_HEAD + rows.len() as f32 * H_CONTROL as f32 + 8.0;
    if y + h >= f.vp[1] && y <= f.vp[3] {
        f.card_bg([x0, y, x1, y + h]);
        ui.text(title, [x0 + CARD_PAD, y + 8.0, x1 - CARD_PAD, y + CARD_HEAD - 4.0], design::SECTION, design::texte(), T_L);
        for (i, (label, value)) in rows.iter().enumerate() {
            let ry = y + CARD_HEAD + i as f32 * H_CONTROL as f32;
            let vw = ui.text_w(value, design::FILE_TEXT).min(320.0);
            ui.text(label, [x0 + CARD_PAD, ry, x1 - CARD_PAD - vw - 16.0, ry + H_CONTROL as f32], design::FILE_TEXT, design::texte(), T_L);
            ui.text(value, [x1 - CARD_PAD - vw, ry, x1 - CARD_PAD, ry + H_CONTROL as f32], design::FILE_TEXT, design::atone(), T_R);
        }
    }
    y + h + 12.0
}

unsafe fn draw_row(f: &mut Frame, b: Box4, r: Row) {
    let ui = f.ui;
    let mid = b[1] + (b[3] - b[1]) / 2.0;
    let right = b[2] - CARD_PAD;
    let lx = b[0] + CARD_PAD;
    let cw = ctl_w(f, &r.ctl);
    let lw = right - cw - 16.0;
    let en = r.enabled;
    let bgc = f.surface();
    let (fg, sub) = if en { (if r.danger { design::erreur() } else { design::texte() }, design::atone()) } else { (faded(design::texte(), bgc), faded(design::atone(), bgc)) };
    if r.hint.is_empty() {
        ui.text(&r.label, [lx, b[1], lw, b[3]], BODY, fg, T_L);
    } else {
        let hh = ui.measure(&r.hint, CAPTION, lw - lx).max(15.0);
        let top = mid - (16.0 + 2.0 + hh) / 2.0;
        ui.text(&r.label, [lx, top, lw, top + 16.0], BODY, fg, T_L);
        ui.text(&r.hint, [lx, top + 18.0, lw, top + 18.0 + hh], CAPTION, sub, T_WRAP);
    }
    let act = r.act.clone();
    match r.ctl {
        Ctl::None => {}
        Ctl::Switch(on) => f.switch(right - SWITCH_W as f32, mid, on, en, act),
        Ctl::Seg(l, cur) => f.segments(right, mid, &l, cur, en, act),
        Ctl::Slider(range, v, unit) => f.slider(right, mid, range, v, unit, en, act),
        Ctl::Buttons(btns) => {
            let mut x = right;
            for (label, kind, a) in btns.into_iter().rev() {
                let w = f.btn_w(&label, false);
                f.button([x - w, mid - H_CONTROL as f32 / 2.0, x, mid + H_CONTROL as f32 / 2.0], &label, kind, false, en, a);
                x -= w + 8.0;
            }
        }
        Ctl::Value(v) => ui.text(&v, [right - cw, b[1], right, b[3]], BODY, design::texte_2(), T_R),
    }
}

// ---------- fil d'Ariane, bandeau, puces ----------

/// Le fil d'Ariane en pilule : « Accueil / Page » ; « Accueil » est cliquable, la dernière étape non (600). Renvoie le `y` sous le fil.
pub(crate) unsafe fn breadcrumb(f: &mut Frame, x: f32, y: f32, last: &str, home: Act) -> f32 {
    let ui = f.ui;
    let h = H_CONTROL as f32;
    let (w1, w2) = (ui.text_w("Accueil", BODY), ui.text_w(last, BODY));
    let w = 14.0 + w1 + 10.0 + 12.0 + 10.0 + w2 + 14.0;
    let b = [x, y, x + w, y + h];
    ui.round(b, R_PILL as f32, f.surface(), design::bord());
    let hb = [x + 8.0, y + 4.0, x + 14.0 + w1 + 6.0, y + h - 4.0];
    let hot = f.add(hb, R_PILL as f32, home);
    f.mark_nav();
    if hot {
        ui.round(hb, R_PILL as f32, design::fond_3(), design::fond_3());
    }
    ui.text("Accueil", [x + 14.0, y, x + 14.0 + w1, y + h], BODY, design::texte_2(), T_L);
    let sx = x + 14.0 + w1 + 10.0;
    ui.glyph(icon::CHEVRON_RIGHT, [sx, y, sx + 12.0, y + h], 10, design::discret());
    ui.text(last, [sx + 22.0, y, sx + 22.0 + w2 + 2.0, y + h], BODY, design::texte(), T_L);
    y + h
}

/// Un bandeau d'état (succès ou erreur) : fond doux, icône et mot. Renvoie le `y` dessous (+ 12).
pub(crate) unsafe fn banner(f: &Frame, x0: f32, x1: f32, y: f32, text: &str, tone: Tone) -> f32 {
    let ui = f.ui;
    let h = (ui.measure(text, BODY, x1 - x0 - 52.0) + 20.0).max(40.0);
    let b = [x0, y, x1, y + h];
    ui.round(b, R_CARD as f32, tone.bg(), tone.bg());
    let g = match tone {
        Tone::Erreur => icon::WARNING,
        Tone::Succes => icon::CHECK,
        Tone::Alerte => icon::WARNING,
        _ => icon::INFO,
    };
    ui.glyph(g, [x0 + 12.0, y, x0 + 36.0, y + h], 16, tone.fg());
    ui.text(text, [x0 + 44.0, y + 10.0, x1 - 12.0, y + h - 10.0], BODY, design::texte(), T_WRAP | DT_VCENTER);
    y + h + 12.0
}

/// Une puce de liste (point de 4 px) et son texte ; renvoie la hauteur utilisée.
pub(crate) unsafe fn bullet(f: &Frame, x: f32, y: f32, w: f32, text: &str, t: Type, dot: u32, color: u32) -> f32 {
    let h = f.ui.measure(text, t, w - 16.0).max(16.0);
    f.ui.disc(x + 3.0, y + 8.0, 2.0, dot);
    f.ui.text(text, [x + 16.0, y, x + w, y + h], t, color, T_WRAP);
    h
}

/// L'état d'un module, mot et ton (COU-6) : jamais la couleur seule.
pub(crate) fn state_tone(on: bool) -> (&'static str, Tone) {
    if on { ("Activé", Tone::Succes) } else { ("Désactivé", Tone::Neutral) }
}

