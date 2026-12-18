//! Le dessin de la sélection : voile, cadre, barres d'outils, rendu final.
use super::*;
use super::icons::{small_icon, tool_icon};
use oxyde_common::design::icon as ic;

pub(super) unsafe fn round_path(r: RECT, rad: i32) -> *mut GpPath {
    let mut p: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut p);
    let d = (rad * 2).min(r.right - r.left).min(r.bottom - r.top).max(2);
    let (l, t, rr, b) = (r.left, r.top, r.right - 1, r.bottom - 1);
    GdipAddPathArcI(p, l, t, d, d, 180.0, 90.0);
    GdipAddPathArcI(p, rr - d, t, d, d, 270.0, 90.0);
    GdipAddPathArcI(p, rr - d, b - d, d, d, 0.0, 90.0);
    GdipAddPathArcI(p, l, b - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(p);
    p
}

/// Un rectangle arrondi lissé (GDI+), rempli et cerclé.
pub(super) unsafe fn pill(dc: HDC, r: RECT, rad: i32, fill: Option<u32>, line: Option<u32>) {
    let mut g: *mut GpGraphics = null_mut();
    GdipCreateFromHDC(dc, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let p = round_path(r, rad);
    if let Some(c) = fill {
        let mut b: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(edit::argb(c, 255), &mut b);
        GdipFillPath(g, b as *mut GpBrush, p);
        GdipDeleteBrush(b as *mut GpBrush);
    }
    if let Some(c) = line {
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(edit::argb(c, 255), 1.0, UnitPixel, &mut pen);
        GdipDrawPath(g, pen, p);
        GdipDeletePen(pen);
    }
    GdipDeletePath(p);
    GdipDeleteGraphics(g);
}

pub(super) unsafe fn put_text(dc: HDC, f: HFONT, t: &str, r: RECT, c: u32, flags: u32) {
    let old = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, c);
    let mut r = r;
    DrawTextW(dc, w(t).as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX);
    SelectObject(dc, old);
}

pub(super) unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    OV.with(|c| {
        let Some(o) = c.borrow().as_ref().map(|o| o as *const Ov) else { return };
        let o = &*o;
        let (s, b) = (o.s, o.back);
        let ctx = Ctx { s };
        // seule la zone invalide est refaite : sur un grand écran, tout redessiner à chaque mouvement de souris saccade
        let rcp = ps.rcPaint;
        IntersectClipRect(b, rcp.left, rcp.top, rcp.right, rcp.bottom);
        BitBlt(b, rcp.left, rcp.top, rcp.right - rcp.left, rcp.bottom - rcp.top, o.dim, rcp.left, rcp.top, SRCCOPY);
        if o.st == St::Idle {
            let t = "Faites glisser pour choisir une zone. Échap pour annuler.";
            let tw = text_w(b, o.f_txt, t) + px(s, dz::ESP_16) * 2;
            let sw = GetSystemMetrics(SM_CXSCREEN);
            let x = (-o.scr.x + sw / 2 - tw / 2).max(0);
            let top = px(s, dz::ESP_24) - o.scr.y.min(0);
            let r = RECT { left: x, top, right: x + tw, bottom: top + px(s, dz::H_CONTROL + dz::ESP_4) };
            pill(b, r, px(s, dz::R_CONTROL), Some(oxyde_common::style::card()), Some(dz::bord()));
            put_text(b, o.f_txt, t, r, dz::texte(), DT_CENTER);
        } else {
            let r = o.sel;
            let (sw, sh) = (r.right - r.left, r.bottom - r.top);
            if sw > 0 && sh > 0 {
                let vis = RECT { left: r.left.max(rcp.left), top: r.top.max(rcp.top), right: r.right.min(rcp.right), bottom: r.bottom.min(rcp.bottom) };
                if vis.right > vis.left && vis.bottom > vis.top {
                    BitBlt(b, vis.left, vis.top, vis.right - vis.left, vis.bottom - vis.top, o.scr.dc, vis.left, vis.top, SRCCOPY);
                    edit::paint(b, &o.shapes, (0, 0), vis, o.chosen, &ctx, o.cur.as_ref().or(None));
                }
                if let Some((p, t)) = &o.text {
                    let sh_ = Shape { kind: Kind::Text(*p, t.clone()), color: o.palette[o.color], width: o.width, fill: false, size: o.size };
                    edit::paint(b, &[], (0, 0), RECT { left: r.left.max(rcp.left), top: r.top.max(rcp.top), right: r.right.min(rcp.right), bottom: r.bottom.min(rcp.bottom) }, None, &ctx, Some(&sh_));
                }
                // le cadre : un trait sombre et un trait clair, lisible sur n'importe quelle image
                for (c, grow) in [(dz::anthracite(), 1), (dz::sur_anthracite(), 0)] {
                    let br = CreateSolidBrush(c);
                    let fr = RECT { left: r.left - 1 - grow, top: r.top - 1 - grow, right: r.right + 1 + grow, bottom: r.bottom + 1 + grow };
                    FrameRect(b, &fr, br);
                    DeleteObject(br);
                }
                // la taille
                let t = format!("{sw} × {sh}");
                let tw = text_w(b, o.f_txt, &t) + px(s, dz::ESP_16);
                let th = px(s, dz::ESP_24);
                let ty = if r.top - th - px(s, dz::ESP_8) >= 0 { r.top - th - px(s, dz::ESP_8) } else { r.top + px(s, dz::ESP_8) };
                let lr = RECT { left: r.left, top: ty, right: r.left + tw, bottom: ty + th };
                pill(b, lr, px(s, dz::R_CONTROL).min(th / 2), Some(dz::anthracite()), None);
                put_text(b, o.f_txt, &t, lr, dz::sur_anthracite(), DT_CENTER);
            }
            if o.st == St::Done {
                draw_bars(b, o);
            }
        }
        SelectClipRgn(b, null_mut());
        let rc = ps.rcPaint;
        BitBlt(wdc, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, b, rc.left, rc.top, SRCCOPY);
    });
    EndPaint(h, &ps);
}

pub(super) unsafe fn draw_bars(b: HDC, o: &Ov) {
    let s = o.s;
    let (bar, items, obar) = layout(o);
    let rad = px(s, dz::R_CONTROL) + px(s, dz::ESP_2);
    for r in [bar, obar].into_iter().flatten() {
        pill(b, r, rad, Some(oxyde_common::style::card()), Some(dz::bord()));
    }
    let active = current_tool(o);
    let can_undo = !o.shapes.is_empty();
    for (id, r) in &items {
        let hot = o.hot == Some(*id);
        let on = matches!(id, Id::Tool(t) if Some(*t) == active) || matches!(id, Id::Select if o.tool.is_none());
        let primary = *id == Id::Copy;
        let off = matches!(id, Id::Undo) && !can_undo || matches!(id, Id::Redo) && o.redo.is_empty();
        let (fill, fg) = if primary { (Some(if hot { dz::anthracite_2() } else { dz::anthracite() }), dz::sur_anthracite()) } else if on { (Some(dz::anthracite()), dz::sur_anthracite()) } else { ((hot && !off).then(dz::row_hover), if off { dz::discret() } else { dz::texte() }) };
        match id {
            Id::Color(i) => {
                let d = r.right - r.left;
                let mut g: *mut GpGraphics = null_mut();
                GdipCreateFromHDC(b, &mut g);
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                let inset = px(s, dz::ESP_4);
                let mut br: *mut GpSolidFill = null_mut();
                GdipCreateSolidFill(edit::argb(o.palette[*i], 255), &mut br);
                GdipFillEllipseI(g, br as *mut GpBrush, r.left + inset, r.top + inset, d - inset * 2, d - inset * 2);
                GdipDeleteBrush(br as *mut GpBrush);
                if o.color == *i {
                    let mut pen: *mut GpPen = null_mut();
                    GdipCreatePen1(edit::argb(dz::texte(), 255), 1.5, UnitPixel, &mut pen);
                    GdipDrawEllipseI(g, pen, r.left + 1, r.top + 1, d - 2, d - 2);
                    GdipDeletePen(pen);
                }
                GdipDeleteGraphics(g);
            }
            Id::Tool(t) => {
                if fill.is_some() { pill(b, *r, px(s, dz::R_CONTROL), fill, None); }
                tool_icon(b, Some(*t), *r, fg, o);
            }
            Id::Select => {
                if fill.is_some() { pill(b, *r, px(s, dz::R_CONTROL), fill, None); }
                tool_icon(b, None, *r, fg, o);
            }
            Id::Undo | Id::Redo | Id::WMinus | Id::WPlus => {
                if fill.is_some() { pill(b, *r, px(s, dz::R_CONTROL), fill, None); }
                small_icon(b, *id, *r, fg, o);
                if *id == Id::WMinus {
                    // l'épaisseur entre « − » et « + »
                    let lr = RECT { left: r.right, top: r.top, right: r.right + px(s, dz::ESP_8) * 6, bottom: r.bottom };
                    let v = if active == Some(Tool::Text) { o.size } else { o.width };
                    put_text(b, o.f_txt, &format!("{v} px"), lr, dz::texte(), DT_CENTER);
                }
            }
            Id::Del => {} // la touche Suppr seulement : pas de bouton
            Id::Fill => {
                if fill.is_some() { pill(b, *r, px(s, dz::R_CONTROL), fill, None); }
                let q = px(s, dz::ESP_8);
                let (cx, cy) = ((r.left + r.right) / 2, (r.top + r.bottom) / 2);
                let sq = RECT { left: cx - q, top: cy - q, right: cx + q, bottom: cy + q };
                pill(b, sq, px(s, dz::ESP_2), o.fill.then_some(fg), Some(fg));
            }
            Id::Copy | Id::Save | Id::Close => {
                if fill.is_some() { pill(b, *r, px(s, dz::R_CONTROL), fill, None); }
                let (glyph, label) = match id { Id::Copy => (ic::COPY, "Copier"), Id::Save => (ic::SAVE, "Enregistrer"), _ => (ic::CLOSE, "Fermer") };
                let ir = RECT { left: r.left + px(s, dz::ESP_12), top: r.top, right: r.left + px(s, dz::ESP_12 + dz::ESP_16), bottom: r.bottom };
                put_text(b, o.f_ico, glyph, ir, fg, DT_CENTER);
                let tr = RECT { left: ir.right + px(s, dz::ESP_6), top: r.top, right: r.right, bottom: r.bottom };
                put_text(b, o.f_txt, label, tr, fg, DT_LEFT);
            }
        }
    }
}

/// Les annotations dessinées sur l'image découpée, puis ce qu'on en fait.
pub(super) unsafe fn render(o: &Ov) -> HBITMAP {
    let r = o.sel;
    let bmp = shot::crop(&o.scr, r);
    let dc = CreateCompatibleDC(o.scr.dc);
    let old = SelectObject(dc, bmp);
    let (w_, h_) = (r.right - r.left, r.bottom - r.top);
    edit::paint(dc, &o.shapes, (-r.left, -r.top), RECT { left: 0, top: 0, right: w_, bottom: h_ }, None, &Ctx { s: o.s }, None);
    SelectObject(dc, old);
    DeleteDC(dc);
    bmp
}

