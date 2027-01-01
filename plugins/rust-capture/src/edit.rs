//! Les annotations d'une capture : flèche, ligne, carré, rond (fond vide ou plein, épaisseur réglable), texte, zone floutée,
//! zone surlignée et pastille d'étape numérotée. Une forme est dessinée la même façon sur l'écran figé et sur l'image exportée ; les numéros
//! d'étape sont recomptés à chaque dessin, donc supprimer une étape du milieu renumérote les suivantes.
use crate::w;
use oxyde_common::design as dz;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Tool {
    Arrow,
    Text,
    Rect,
    Ellipse,
    Line,
    Blur,
    Highlight,
    Step,
}

pub const TOOLS: [Tool; 8] = [Tool::Arrow, Tool::Text, Tool::Rect, Tool::Ellipse, Tool::Line, Tool::Highlight, Tool::Blur, Tool::Step];

impl Tool {
    /// Le réglage d'épaisseur a un sens pour cet outil.
    pub fn has_width(self) -> bool {
        !matches!(self, Tool::Blur | Tool::Highlight)
    }
    /// Le choix fond vide / plein a un sens pour cet outil.
    pub fn has_fill(self) -> bool {
        matches!(self, Tool::Rect | Tool::Ellipse)
    }
    pub fn has_color(self) -> bool {
        !matches!(self, Tool::Blur)
    }
}

#[derive(Clone)]
pub enum Kind {
    Arrow(POINT, POINT),
    Line(POINT, POINT),
    Rect(RECT),
    Ellipse(RECT),
    Blur(RECT),
    /// Un rectangle de couleur translucide, comme un trait de surligneur : ce qui est dessous reste lisible.
    Highlight(RECT),
    Text(POINT, String),
    Step(POINT),
}

#[derive(Clone)]
pub struct Shape {
    pub kind: Kind,
    pub color: u32,
    /// Épaisseur en px logiques (la taille du texte et de la pastille en dépendent aussi).
    pub width: i32,
    pub fill: bool,
    /// Taille du texte en px logiques.
    pub size: i32,
}

impl Shape {
    pub fn tool(&self) -> Tool {
        match self.kind {
            Kind::Arrow(..) => Tool::Arrow,
            Kind::Line(..) => Tool::Line,
            Kind::Rect(_) => Tool::Rect,
            Kind::Ellipse(_) => Tool::Ellipse,
            Kind::Blur(_) => Tool::Blur,
            Kind::Highlight(_) => Tool::Highlight,
            Kind::Text(..) => Tool::Text,
            Kind::Step(_) => Tool::Step,
        }
    }
}

/// Défaire et rétablir, par états complets : une suppression se défait comme un ajout.
#[derive(Default)]
pub struct History {
    undo: Vec<Vec<Shape>>,
    redo: Vec<Vec<Shape>>,
}

impl History {
    /// À appeler avant un changement.
    pub fn note(&mut self, shapes: &[Shape]) {
        self.undo.push(shapes.to_vec());
        self.redo.clear();
    }

    pub fn undo(&mut self, shapes: &mut Vec<Shape>) {
        if let Some(before) = self.undo.pop() {
            self.redo.push(std::mem::replace(shapes, before));
        }
    }

    pub fn redo(&mut self, shapes: &mut Vec<Shape>) {
        if let Some(after) = self.redo.pop() {
            self.undo.push(std::mem::replace(shapes, after));
        }
    }

    pub fn can_undo(&self) -> bool {
        !self.undo.is_empty()
    }

    pub fn can_redo(&self) -> bool {
        !self.redo.is_empty()
    }
}

/// Ce que le dessin a besoin de savoir : l'échelle de l'écran.
#[derive(Clone, Copy)]
pub struct Ctx {
    pub s: f32,
}

fn px(c: &Ctx, v: i32) -> i32 {
    (v as f32 * c.s).round() as i32
}

pub fn argb(c: u32, a: u8) -> u32 {
    ((a as u32) << 24) | ((c & 0xFF) << 16) | (c & 0xFF00) | ((c >> 16) & 0xFF)
}

/// Opacité du surlignage : assez pour voir la couleur, assez peu pour lire le texte dessous.
pub const HIGHLIGHT_ALPHA: u8 = 96;

pub fn norm(a: POINT, b: POINT) -> RECT {
    RECT { left: a.x.min(b.x), top: a.y.min(b.y), right: a.x.max(b.x), bottom: a.y.max(b.y) }
}

fn text_px(sh: &Shape, c: &Ctx) -> i32 {
    px(c, sh.size)
}

unsafe fn font(px: i32) -> HFONT {
    let f = w(oxyde_common::style::sans_face());
    CreateFontW(-px, 0, 0, 0, dz::CAPTION_STRONG.weight, 0, 0, 0, 1, 0, 0, 4, 0, f.as_ptr())
}

unsafe fn text_size(t: &str, px: i32) -> (i32, i32) {
    let dc = CreateCompatibleDC(null_mut());
    let f = font(px);
    let old = SelectObject(dc, f);
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let mut v = w(if t.is_empty() { " " } else { t });
    DrawTextW(dc, v.as_mut_ptr(), -1, &mut r, DT_CALCRECT | DT_NOPREFIX);
    SelectObject(dc, old);
    DeleteObject(f);
    DeleteDC(dc);
    (r.right - r.left, r.bottom - r.top)
}

fn step_d(sh: &Shape, c: &Ctx) -> i32 {
    px(c, dz::ESP_20) + px(c, sh.width) * 2
}

/// Le rectangle qui entoure la forme, avec l'épaisseur du trait.
pub unsafe fn bounds(sh: &Shape, c: &Ctx) -> RECT {
    let pad = px(c, sh.width) / 2 + 1;
    match &sh.kind {
        Kind::Arrow(a, b) | Kind::Line(a, b) => {
            let r = norm(*a, *b);
            let head = if matches!(sh.kind, Kind::Arrow(..)) { px(c, dz::ESP_8) + px(c, sh.width) * 3 } else { 0 };
            RECT { left: r.left - pad - head / 2, top: r.top - pad - head / 2, right: r.right + pad + head / 2, bottom: r.bottom + pad + head / 2 }
        }
        Kind::Rect(r) | Kind::Ellipse(r) => RECT { left: r.left - pad, top: r.top - pad, right: r.right + pad, bottom: r.bottom + pad },
        Kind::Blur(r) | Kind::Highlight(r) => *r,
        Kind::Text(p, t) => {
            let (tw, th) = text_size(t, text_px(sh, c));
            RECT { left: p.x, top: p.y, right: p.x + tw.max(px(c, dz::ESP_8)), bottom: p.y + th }
        }
        Kind::Step(p) => {
            let r = step_d(sh, c) / 2;
            RECT { left: p.x - r, top: p.y - r, right: p.x + r, bottom: p.y + r }
        }
    }
}

pub fn translate(sh: &mut Shape, dx: i32, dy: i32) {
    let mv = |p: &mut POINT| { p.x += dx; p.y += dy; };
    let mr = |r: &mut RECT| { r.left += dx; r.right += dx; r.top += dy; r.bottom += dy; };
    match &mut sh.kind {
        Kind::Arrow(a, b) | Kind::Line(a, b) => { mv(a); mv(b); }
        Kind::Rect(r) | Kind::Ellipse(r) | Kind::Blur(r) | Kind::Highlight(r) => mr(r),
        Kind::Text(p, _) | Kind::Step(p) => mv(p),
    }
}

fn dist_seg(p: POINT, a: POINT, b: POINT) -> f32 {
    let (px_, py_, ax, ay, bx, by) = (p.x as f32, p.y as f32, a.x as f32, a.y as f32, b.x as f32, b.y as f32);
    let (dx, dy) = (bx - ax, by - ay);
    let l2 = dx * dx + dy * dy;
    let t = if l2 <= 0.0 { 0.0 } else { (((px_ - ax) * dx + (py_ - ay) * dy) / l2).clamp(0.0, 1.0) };
    ((px_ - (ax + t * dx)).powi(2) + (py_ - (ay + t * dy)).powi(2)).sqrt()
}

fn inside(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

pub unsafe fn hit(sh: &Shape, p: POINT, c: &Ctx) -> bool {
    let tol = px(c, dz::ESP_8);
    match &sh.kind {
        Kind::Arrow(a, b) | Kind::Line(a, b) => dist_seg(p, *a, *b) <= (tol + px(c, sh.width) / 2) as f32,
        Kind::Rect(r) | Kind::Ellipse(r) => {
            let out = RECT { left: r.left - tol, top: r.top - tol, right: r.right + tol, bottom: r.bottom + tol };
            let inner = RECT { left: r.left + tol, top: r.top + tol, right: r.right - tol, bottom: r.bottom - tol };
            inside(out, p) && (sh.fill || !inside(inner, p))
        }
        Kind::Blur(r) | Kind::Highlight(r) => inside(*r, p),
        Kind::Text(..) | Kind::Step(_) => inside(bounds(sh, c), p),
    }
}

/// Dessine les formes sur `dc` : `off` est ajouté aux coordonnées (l'export commence à 0, 0), `clip` limite le dessin (déjà en
/// coordonnées de `dc`). `selected` : le cadre en pointillés de la forme choisie.
pub unsafe fn paint(dc: HDC, shapes: &[Shape], off: (i32, i32), clip: RECT, selected: Option<usize>, c: &Ctx, editing: Option<&Shape>) {
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetClipRectI(g, clip.left, clip.top, clip.right - clip.left, clip.bottom - clip.top, 0);
    let mv = |p: POINT| POINT { x: p.x + off.0, y: p.y + off.1 };
    let mvr = |r: RECT| RECT { left: r.left + off.0, top: r.top + off.1, right: r.right + off.0, bottom: r.bottom + off.1 };
    let mut n = 0;
    let all: Vec<&Shape> = shapes.iter().chain(editing).collect();
    for (i, sh) in all.iter().enumerate() {
        let wd = px(c, sh.width).max(1);
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(argb(sh.color, 255), wd as f32, UnitPixel, &mut pen);
        GdipSetPenLineJoin(pen, LineJoinRound);
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let mut brush: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(sh.color, 255), &mut brush);
        match &sh.kind {
            Kind::Line(a, b) => {
                let (a, b) = (mv(*a), mv(*b));
                GdipDrawLineI(g, pen, a.x, a.y, b.x, b.y);
            }
            Kind::Arrow(a, b) => {
                let (a, b) = (mv(*a), mv(*b));
                let (dx, dy) = ((b.x - a.x) as f32, (b.y - a.y) as f32);
                let len = (dx * dx + dy * dy).sqrt().max(1.0);
                let (ux, uy) = (dx / len, dy / len);
                let hs = ((px(c, dz::ESP_8) + wd * 3) as f32).min(len);
                let base = (b.x as f32 - ux * hs * 0.8, b.y as f32 - uy * hs * 0.8);
                GdipDrawLineI(g, pen, a.x, a.y, base.0 as i32, base.1 as i32);
                // la pointe : un triangle plein dont la base est à angle droit de la ligne
                let (nx, ny) = (-uy, ux);
                let wing = hs * 0.5;
                let tri = [
                    Point { X: b.x, Y: b.y },
                    Point { X: (b.x as f32 - ux * hs + nx * wing) as i32, Y: (b.y as f32 - uy * hs + ny * wing) as i32 },
                    Point { X: (b.x as f32 - ux * hs - nx * wing) as i32, Y: (b.y as f32 - uy * hs - ny * wing) as i32 },
                ];
                GdipFillPolygonI(g, brush as *mut GpBrush, tri.as_ptr(), 3, FillModeAlternate);
            }
            Kind::Rect(r) => {
                let r = mvr(*r);
                if sh.fill { GdipFillRectangleI(g, brush as *mut GpBrush, r.left, r.top, r.right - r.left, r.bottom - r.top); }
                GdipDrawRectangleI(g, pen, r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
            Kind::Ellipse(r) => {
                let r = mvr(*r);
                if sh.fill { GdipFillEllipseI(g, brush as *mut GpBrush, r.left, r.top, r.right - r.left, r.bottom - r.top); }
                GdipDrawEllipseI(g, pen, r.left, r.top, r.right - r.left, r.bottom - r.top);
            }
            Kind::Blur(r) => {
                GdipFlush(g, FlushIntentionSync);
                gaussian(dc, mvr(*r), clip, px(c, dz::ESP_8));
            }
            Kind::Highlight(r) => {
                let r = mvr(*r);
                let mut ink: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(argb(sh.color, HIGHLIGHT_ALPHA), &mut ink);
                GdipFillRectangleI(g, ink as *mut GpBrush, r.left, r.top, r.right - r.left, r.bottom - r.top);
                GdipDeleteBrush(ink as *mut GpBrush);
            }
            Kind::Step(p) => {
                let p = mv(*p);
                let d = step_d(sh, c);
                GdipFillEllipseI(g, brush as *mut GpBrush, p.x - d / 2, p.y - d / 2, d, d);
                n += 1;
                GdipFlush(g, FlushIntentionSync);
                let f = font(d * 11 / 20);
                let old = SelectObject(dc, f);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, oxyde_common::style::on_accent());
                centered(dc, &n.to_string(), p.x, p.y);
                SelectObject(dc, old);
                DeleteObject(f);
            }
            Kind::Text(p, t) => {
                let p = mv(*p);
                GdipFlush(g, FlushIntentionSync);
                let f = font(text_px(sh, c));
                let old = SelectObject(dc, f);
                SetBkMode(dc, TRANSPARENT as i32);
                SetTextColor(dc, sh.color);
                let shown = if editing.is_some() && i == all.len() - 1 { format!("{t}|") } else { t.clone() };
                let mut r = RECT { left: p.x, top: p.y, right: p.x + 4000, bottom: p.y + 4000 };
                let mut v = w(&shown);
                DrawTextW(dc, v.as_mut_ptr(), -1, &mut r, DT_NOPREFIX | DT_NOCLIP);
                SelectObject(dc, old);
                DeleteObject(f);
            }
        }
        GdipDeleteBrush(brush as *mut GpBrush);
        GdipDeletePen(pen);
    }
    if let Some(s) = selected.and_then(|i| shapes.get(i)) {
        // le cadre de la forme choisie : un trait sombre sous un trait clair, en pointillés
        let b = mvr(bounds(s, c));
        let b = RECT { left: b.left - px(c, dz::ESP_4), top: b.top - px(c, dz::ESP_4), right: b.right + px(c, dz::ESP_4), bottom: b.bottom + px(c, dz::ESP_4) };
        for (col, dash) in [(dz::principal(), 0), (dz::sur_principal(), 1)] {
            let mut pen: *mut GpPen = null_mut();
            GdipCreatePen1(argb(col, 255), 1.0, UnitPixel, &mut pen);
            GdipSetPenDashStyle(pen, dash);
            GdipDrawRectangleI(g, pen, b.left, b.top, b.right - b.left, b.bottom - b.top);
            GdipDeletePen(pen);
        }
    }
    GdipDeleteGraphics(g);
}

/// Le texte `t` centré sur (cx, cy) d'après l'encre réelle des chiffres (et non la boîte de la police, qui fait paraître le texte trop bas).
unsafe fn centered(dc: HDC, t: &str, cx: i32, cy: i32) {
    let wide: Vec<u16> = t.encode_utf16().collect();
    let mut sz = SIZE { cx: 0, cy: 0 };
    GetTextExtentPoint32W(dc, wide.as_ptr(), wide.len() as i32, &mut sz);
    // l'encre réelle du texte, mesurée : on le dessine noir sur blanc dans un petit bitmap et on cherche les pixels noirs.
    // (Les métriques de la police donnent une boîte plus haute que les chiffres : le texte paraîtrait trop bas.)
    const M: i32 = 4;
    let (bw, bh) = (sz.cx + 2 * M, sz.cy + 2 * M);
    let mem = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, bw, bh);
    let ob = SelectObject(mem, bmp);
    let of = SelectObject(mem, GetCurrentObject(dc, OBJ_FONT as u32));
    let white = CreateSolidBrush(0xFF_FFFF);
    FillRect(mem, &RECT { left: 0, top: 0, right: bw, bottom: bh }, white);
    DeleteObject(white);
    SetBkMode(mem, TRANSPARENT as i32);
    SetTextColor(mem, 0);
    TextOutW(mem, M, M, wide.as_ptr(), wide.len() as i32);
    let (mut l, mut r, mut tp, mut bt) = (bw, -1, bh, -1);
    for y in 0..bh {
        for x in 0..bw {
            if GetPixel(mem, x, y) & 0xFF_FFFF < 0x80_8080 {
                (l, r, tp, bt) = (l.min(x), r.max(x), tp.min(y), bt.max(y));
            }
        }
    }
    SelectObject(mem, of);
    SelectObject(mem, ob);
    DeleteObject(bmp);
    DeleteDC(mem);
    if r < 0 {
        return;
    }
    // le centre de l'encre (en pixels pleins : [l, r] et [tp, bt]) tombe sur (cx, cy)
    let x0 = cx - ((l + r + 1) / 2 - M);
    let y0 = cy - ((tp + bt + 1) / 2 - M);
    SetTextAlign(dc, TA_LEFT | TA_TOP);
    TextOutW(dc, x0, y0, wide.as_ptr(), wide.len() as i32);
}

/// Un flou gaussien (trois passes de flou moyen) sur la zone : ce qui est dessous devient illisible mais reste doux, pas en gros carrés.
unsafe fn gaussian(dc: HDC, r: RECT, clip: RECT, radius: i32) {
    let r = RECT { left: r.left.max(clip.left), top: r.top.max(clip.top), right: r.right.min(clip.right), bottom: r.bottom.min(clip.bottom) };
    let (w_, h_) = (r.right - r.left, r.bottom - r.top);
    if w_ < 2 || h_ < 2 {
        return;
    }
    let mut bi: BITMAPINFO = std::mem::zeroed();
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w_, biHeight: -h_, biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..std::mem::zeroed() };
    let mut bits: *mut std::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() || bits.is_null() {
        return;
    }
    let mem = CreateCompatibleDC(dc);
    let old = SelectObject(mem, bmp);
    BitBlt(mem, 0, 0, w_, h_, dc, r.left, r.top, SRCCOPY);
    let buf = std::slice::from_raw_parts_mut(bits as *mut u8, (w_ * h_ * 4) as usize);
    for _ in 0..3 {
        box_blur(buf, w_ as usize, h_ as usize, radius.max(1) as usize);
    }
    BitBlt(dc, r.left, r.top, w_, h_, mem, 0, 0, SRCCOPY);
    SelectObject(mem, old);
    DeleteDC(mem);
    DeleteObject(bmp);
}

/// Un passage de flou moyen (horizontal puis vertical) de rayon `rad`, bords répétés.
fn box_blur(buf: &mut [u8], w: usize, h: usize, rad: usize) {
    let win = (2 * rad + 1) as u32;
    let mut line = vec![[0u8; 4]; w.max(h)];
    let mut pass = |buf: &mut [u8], n: usize, count: usize, at: &dyn Fn(usize, usize) -> usize| {
        for k in 0..count {
            for (i, px) in line.iter_mut().enumerate().take(n) { let o = at(k, i); px.copy_from_slice(&buf[o..o + 4]); }
            for ch in 0..4 {
                let get = |i: isize| line[i.clamp(0, n as isize - 1) as usize][ch] as u32;
                let mut sum: u32 = (-(rad as isize)..=rad as isize).map(get).sum();
                for i in 0..n {
                    buf[at(k, i) + ch] = (sum / win) as u8;
                    sum = sum + get(i as isize + rad as isize + 1) - get(i as isize - rad as isize);
                }
            }
        }
    };
    pass(buf, w, h, &|row, i| (row * w + i) * 4);
    pass(buf, h, w, &|col, i| (i * w + col) * 4);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_highlight_is_hit_anywhere_inside_and_has_no_stroke_width() {
        let c = Ctx { s: 1.0 };
        let h = Shape { kind: Kind::Highlight(RECT { left: 10, top: 10, right: 110, bottom: 30 }), color: 0, width: 4, fill: false, size: 16 };
        unsafe {
            assert!(hit(&h, POINT { x: 60, y: 20 }, &c));
            assert!(!hit(&h, POINT { x: 60, y: 40 }, &c));
            let b = bounds(&h, &c);
            assert_eq!((b.left, b.right), (10, 110));
        }
        assert!(h.tool() == Tool::Highlight);
        assert!(Tool::Highlight.has_color() && !Tool::Highlight.has_width() && !Tool::Highlight.has_fill());
    }

    #[test]
    fn a_deleted_shape_comes_back_when_undone() {
        let step = |x| Shape { kind: Kind::Step(POINT { x, y: 0 }), color: 0, width: 4, fill: false, size: 16 };
        let xs = |v: &[Shape]| v.iter().map(|s| match s.kind { Kind::Step(p) => p.x, _ => -1 }).collect::<Vec<_>>();
        let (mut h, mut v) = (History::default(), vec![]);
        for x in [1, 2, 3] {
            h.note(&v);
            v.push(step(x));
        }
        h.note(&v);
        v.remove(0);
        h.undo(&mut v);
        assert_eq!(xs(&v), [1, 2, 3]);
        h.undo(&mut v);
        assert_eq!(xs(&v), [1, 2]);
        h.redo(&mut v);
        h.redo(&mut v);
        assert_eq!(xs(&v), [2, 3]);
        assert!(h.can_undo() && !h.can_redo());
        h.note(&v);
        v.clear();
        h.undo(&mut v);
        assert_eq!(xs(&v), [2, 3]);
    }

    #[test]
    fn corners_are_put_in_order() {
        let r = norm(POINT { x: 9, y: 2 }, POINT { x: 3, y: 8 });
        assert_eq!((r.left, r.top, r.right, r.bottom), (3, 2, 9, 8));
    }

    #[test]
    fn a_point_on_a_line_hits_and_one_far_away_does_not() {
        let c = Ctx { s: 1.0 };
        let l = Shape { kind: Kind::Line(POINT { x: 0, y: 0 }, POINT { x: 100, y: 0 }), color: 0, width: 4, fill: false, size: 16 };
        unsafe {
            assert!(hit(&l, POINT { x: 50, y: 3 }, &c));
            assert!(!hit(&l, POINT { x: 50, y: 40 }, &c));
        }
    }
}
