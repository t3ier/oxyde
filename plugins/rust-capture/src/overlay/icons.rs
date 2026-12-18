//! Les icônes de la barre d'outils, tracées au trait, et le calcul de la zone à redessiner.
use super::*;

/// Les petites icônes (défaire, rétablir, supprimer, moins, plus), tracées comme celles des outils : même carré, même trait.
pub(super) unsafe fn small_icon(dc: HDC, id: Id, b: RECT, fg: u32, o: &Ov) {
    let s = o.s;
    let (cx, cy, h) = ((b.left + b.right) / 2, (b.top + b.bottom) / 2, px(s, dz::ESP_8) - px(s, dz::ESP_2) / 2);
    let q = h / 2;
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(edit::argb(fg, 255), (s * 1.5).max(1.5), UnitPixel, &mut pen);
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    match id {
        Id::WMinus => { GdipDrawLineI(g, pen, cx - q - 1, cy, cx + q + 1, cy); }
        Id::WPlus => {
            GdipDrawLineI(g, pen, cx - q - 1, cy, cx + q + 1, cy);
            GdipDrawLineI(g, pen, cx, cy - q - 1, cx, cy + q + 1);
        }
        Id::Undo | Id::Redo => {
            // une flèche simple vers la gauche (défaire) ou la droite (rétablir), du même trait que les outils
            let (tail, tip) = if id == Id::Undo { (cx + h, cx - h) } else { (cx - h, cx + h) };
            let back = if id == Id::Undo { q } else { -q };
            GdipDrawLineI(g, pen, tail, cy, tip, cy);
            GdipDrawLineI(g, pen, tip, cy, tip + back, cy - q);
            GdipDrawLineI(g, pen, tip, cy, tip + back, cy + q);
        }
        _ => {}
    }
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// L'icône d'un outil, tracée à la main (GDI+) dans le même carré de 16 px et au même trait que les autres : `None` = le curseur
/// de sélection. Les glyphes de police (défaire, supprimer…) ont la même taille, donc la barre reste d'une seule hauteur.
pub(super) unsafe fn tool_icon(dc: HDC, t: Option<Tool>, b: RECT, fg: u32, o: &Ov) {
    let s = o.s;
    let (cx, cy, h) = ((b.left + b.right) / 2, (b.top + b.bottom) / 2, px(s, dz::ESP_8) - px(s, dz::ESP_2) / 2);
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(edit::argb(fg, 255), (s * 1.5).max(1.5), UnitPixel, &mut pen);
    GdipSetPenStartCap(pen, LineCapRound);
    GdipSetPenEndCap(pen, LineCapRound);
    GdipSetPenLineJoin(pen, LineJoinRound);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(edit::argb(fg, 255), &mut br);
    let q = h / 2;
    match t {
        None => {
            // un curseur : le même trait que les autres outils (pointe, flanc incliné)
            let pts = [Point { X: cx - h + q / 2, Y: cy - h }, Point { X: cx - h + q / 2, Y: cy + h - q / 2 }, Point { X: cx - h + q + q / 2, Y: cy + h / 3 }, Point { X: cx + h - q / 2, Y: cy + h / 3 }];
            GdipDrawPolygonI(g, pen, pts.as_ptr(), 4);
        }
        Some(Tool::Line) => { GdipDrawLineI(g, pen, cx - h, cy + h, cx + h, cy - h); }
        Some(Tool::Arrow) => {
            GdipDrawLineI(g, pen, cx - h, cy + h, cx + h, cy - h);
            GdipDrawLineI(g, pen, cx + h, cy - h, cx + h - q - 1, cy - h);
            GdipDrawLineI(g, pen, cx + h, cy - h, cx + h, cy - h + q + 1);
        }
        Some(Tool::Rect) => { GdipDrawRectangleI(g, pen, cx - h, cy - h, 2 * h, 2 * h); }
        Some(Tool::Ellipse) => { GdipDrawEllipseI(g, pen, cx - h, cy - h, 2 * h, 2 * h); }
        Some(Tool::Blur) => {
            // un cadre et des points qui s'estompent de gauche à droite : ce qui est caché derrière un flou
            GdipDrawRectangleI(g, pen, cx - h, cy - h, 2 * h, 2 * h);
            let d = (s * 2.0).max(2.0) as i32;
            for (col, alpha) in [(0, 255u32), (1, 160), (2, 70)] {
                let mut b2: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(edit::argb(fg, alpha as u8), &mut b2);
                for row in 0..3 {
                    GdipFillEllipseI(g, b2 as *mut GpBrush, cx - h + q + col * q + (q - d) / 2 - q / 2 + 1, cy - h + q + row * q - q / 2 + (q - d) / 2 + 1, d, d);
                }
                GdipDeleteBrush(b2 as *mut GpBrush);
            }
        }
        Some(Tool::Highlight) => {
            // un trait de surligneur : une bande translucide, soulignée d'un trait plein
            let mut ink: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(edit::argb(fg, edit::HIGHLIGHT_ALPHA), &mut ink);
            GdipFillRectangleI(g, ink as *mut GpBrush, cx - h, cy - q, 2 * h, 2 * q);
            GdipDeleteBrush(ink as *mut GpBrush);
            GdipDrawLineI(g, pen, cx - h, cy + h, cx + h, cy + h);
        }
        Some(Tool::Text) => {
            // un T tracé : barre du haut et fût
            GdipDrawLineI(g, pen, cx - h, cy - h, cx + h, cy - h);
            GdipDrawLineI(g, pen, cx, cy - h, cx, cy + h);
        }
        Some(Tool::Step) => {
            GdipDrawEllipseI(g, pen, cx - h, cy - h, 2 * h, 2 * h);
            // un « 1 » tracé au trait, centré par construction : un fût et un drapeau, l'ensemble au milieu du rond
            let d = ((s * 2.0) as i32).max(2);
            let x = cx + d / 2;
            GdipDrawLineI(g, pen, x, cy - q, x, cy + q);
            GdipDrawLineI(g, pen, x, cy - q, x - d, cy - q + d);
        }
    }
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// La zone à redessiner quand des formes changent : leurs anciens et nouveaux contours, plus de la marge (poignées, traits) et tout flou qui les touche
/// (un flou relit l'image sous lui : il doit être refait entier). Rien d'autre n'est invalidé.
pub(super) unsafe fn dirty_rect(o: &Ov, parts: [Option<RECT>; 2]) -> Option<RECT> {
    let mut r = dirty_rect_raw(&parts, o.s)?;
    let ctx = Ctx { s: o.s };
    loop {
        let mut grown = false;
        for sh in o.shapes.iter().chain(o.cur.iter()) {
            if let Kind::Blur(_) = sh.kind {
                let b = edit::bounds(sh, &ctx);
                if b.left < r.right && b.right > r.left && b.top < r.bottom && b.bottom > r.top && (b.left < r.left || b.top < r.top || b.right > r.right || b.bottom > r.bottom) {
                    r = RECT { left: r.left.min(b.left), top: r.top.min(b.top), right: r.right.max(b.right), bottom: r.bottom.max(b.bottom) };
                    grown = true;
                }
            }
        }
        if !grown { break; }
    }
    Some(r)
}

pub(super) fn dirty_rect_raw(parts: &[Option<RECT>], s: f32) -> Option<RECT> {
    let m = px(s, dz::ESP_16);
    parts.iter().flatten().fold(None, |acc: Option<RECT>, r| {
        let r = RECT { left: r.left - m, top: r.top - m, right: r.right + m, bottom: r.bottom + m };
        Some(match acc { None => r, Some(a) => RECT { left: a.left.min(r.left), top: a.top.min(r.top), right: a.right.max(r.right), bottom: a.bottom.max(r.bottom) } })
    })
}

