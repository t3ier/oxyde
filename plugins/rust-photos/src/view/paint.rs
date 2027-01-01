//! Le dessin de la fenêtre : fond, image, barre d'outils, confirmation.
use super::*;

unsafe fn fill(dc: HDC, r: &RECT, c: u32) {
    let b = CreateSolidBrush(c);
    FillRect(dc, r, b);
    DeleteObject(b as _);
}

unsafe fn round(dc: HDC, r: &RECT, rad: i32, fill_c: u32, line: u32) {
    let (b, p) = (CreateSolidBrush(fill_c), CreatePen(PS_SOLID, 1, line));
    let (ob, op) = (SelectObject(dc, b as _), SelectObject(dc, p as _));
    RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad * 2, rad * 2);
    SelectObject(dc, ob);
    SelectObject(dc, op);
    DeleteObject(b as _);
    DeleteObject(p as _);
}

unsafe fn text(dc: HDC, s: &str, r: &RECT, font: HFONT, color: u32, flags: u32) {
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut rr = *r;
    let t = w(s);
    DrawTextW(dc, t.as_ptr(), -1, &mut rr, flags | DT_NOPREFIX | DT_SINGLELINE | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}

fn glyph_for(c: Cmd) -> &'static str {
    match c {
        Cmd::Prev => ic::CHEVRON_LEFT,
        Cmd::Next => ic::CHEVRON_RIGHT,
        Cmd::ZoomOut => ic::ZOOM_OUT,
        Cmd::ZoomIn => ic::ZOOM_IN,
        Cmd::Rotate => ic::ROTATE,
        Cmd::Fullscreen => ic::FULLSCREEN,
        Cmd::Folder => ic::FOLDER_OPEN,
        Cmd::Delete => ic::DELETE,
        Cmd::ZoomLabel | Cmd::Open => "",
    }
}

pub(crate) fn paint(h: HWND, wdc: HDC) {
    with(|a| unsafe {
        let r = rect(h);
        let (cw, ch) = (r.right - r.left, r.bottom - r.top);
        if cw <= 0 || ch <= 0 {
            return;
        }
        // les polices sont créées au premier redimensionnement : avant, rien à dessiner
        let Some((body, strong, caption, icon, big)) = a.fonts.as_ref().map(|f| (f.body, f.strong, f.caption, f.icon, f.big)) else { return };
        let dc = CreateCompatibleDC(wdc);
        let bmp = CreateCompatibleBitmap(wdc, cw, ch);
        let old = SelectObject(dc, bmp as _);
        let pal = style::pal();
        fill(dc, &r, pal.bg);

        if let Some(img) = &a.img {
            let z = zoom_now(a, &r);
            let dz = z * unit(a);
            let (cx, cy) = (cw as f32 / 2.0 + a.pan.0, ch as f32 / 2.0 + a.pan.1);
            let (rw, rh) = src_dims(a);
            let (hw, hh) = (rw * z / 2.0, rh * z / 2.0);
            if a.alpha {
                let area = RECT { left: ((cx - hw).round() as i32).max(0), top: ((cy - hh).round() as i32).max(0), right: ((cx + hw).round() as i32).min(cw), bottom: ((cy + hh).round() as i32).min(ch) };
                fill(dc, &area, design::blend(pal.bg, design::texte(), 0.05));
                let sq = sc(a, G8);
                let alt = design::blend(pal.bg, design::texte(), 0.11);
                let b = CreateSolidBrush(alt);
                let (ox, oy) = ((cx - hw).round() as i32, (cy - hh).round() as i32);
                let mut y = area.top - (area.top - oy).rem_euclid(sq * 2);
                while y < area.bottom {
                    let mut x = area.left - (area.left - ox).rem_euclid(sq * 2);
                    while x < area.right {
                        for (dx, dy) in [(0, 0), (sq, sq)] {
                            let q = RECT { left: (x + dx).max(area.left), top: (y + dy).max(area.top), right: (x + dx + sq).min(area.right), bottom: (y + dy + sq).min(area.bottom) };
                            if q.right > q.left && q.bottom > q.top {
                                FillRect(dc, &q, b);
                            }
                        }
                        x += sq * 2;
                    }
                    y += sq * 2;
                }
                DeleteObject(b as _);
            }
            img.paint(dc, a.frame, cx, cy, dz, a.rot, dz < 2.0);
        } else if let Some(e) = &a.err {
            let mid = ch / 2;
            text(dc, ic::WARNING, &RECT { left: 0, top: mid - sc(a, G90), right: cw, bottom: mid - sc(a, G30) }, big, design::alerte(), DT_CENTER | DT_VCENTER);
            text(dc, e, &RECT { left: sc(a, G40), top: mid - sc(a, G14), right: cw - sc(a, G40), bottom: mid + sc(a, G18) }, body, design::texte_2(), DT_CENTER | DT_VCENTER);
            text(dc, &a.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), &RECT { left: sc(a, G40), top: mid + sc(a, G20), right: cw - sc(a, G40), bottom: mid + sc(a, G44) }, caption, design::atone(), DT_CENTER | DT_VCENTER);
        } else if let Some(b) = open_rect(a, &r) {
            let mid = ch / 2;
            text(dc, ic::PICTURE, &RECT { left: 0, top: mid - sc(a, G80), right: cw, bottom: mid - sc(a, G20) }, big, design::discret(), DT_CENTER | DT_VCENTER);
            text(dc, "Glissez une image ici, ou ouvrez-en une (Ctrl + O).", &RECT { left: sc(a, G40), top: mid - sc(a, G8), right: cw - sc(a, G40), bottom: mid + sc(a, G20) }, body, design::atone(), DT_CENTER | DT_VCENTER);
            let hot = a.hover == bar_layout(a, &r).1.len() as i32;
            let c = if hot { design::principal_2() } else { design::principal() };
            round(dc, &b, sc(a, design::R_CONTROL), c, c);
            text(dc, "Ouvrir une image", &b, body, design::sur_principal(), DT_CENTER | DT_VCENTER);
        }
        if a.loading && now().saturating_sub(a.shown_at) > 0 && a.img.is_none() && a.err.is_none() {
            text(dc, "Chargement...", &r, body, design::atone(), DT_CENTER | DT_VCENTER);
        }

        // informations (12 atone) en haut à gauche, rang dans le dossier en haut à droite
        let pad = sc(a, G16);
        if !a.info.is_empty() {
            text(dc, &a.info, &RECT { left: pad, top: sc(a, G8), right: cw - sc(a, G110) - oxyde_common::frame::buttons_w(h), bottom: sc(a, G32) }, caption, design::atone(), DT_LEFT | DT_VCENTER);
        }
        if a.list.len() > 1 {
            text(dc, &format!("{} / {}", a.at + 1, a.list.len()), &RECT { left: cw - sc(a, G110) - oxyde_common::frame::buttons_w(h), top: sc(a, G8), right: cw - oxyde_common::frame::buttons_w(h), bottom: sc(a, G32) }, caption, design::atone(), DT_RIGHT | DT_VCENTER);
        }

        let (bar, btns) = bar_layout(a, &r);
        if a.bar_shown && !a.confirm {
            round(dc, &bar, sc(a, design::R_CARD), style::card(), design::bord());
            let zl = (zoom_now(a, &r) * 100.0).round() as i32;
            for (i, (c, b)) in btns.iter().enumerate() {
                let on = enabled(a, *c);
                if a.hover == i as i32 && on {
                    round(dc, b, sc(a, design::R_CONTROL), design::fond_3(), design::fond_3());
                }
                let col = if on { design::texte() } else { design::discret() };
                if *c == Cmd::ZoomLabel {
                    text(dc, &format!("{zl} %"), b, body, col, DT_CENTER | DT_VCENTER);
                } else {
                    text(dc, glyph_for(*c), b, icon, col, DT_CENTER | DT_VCENTER);
                }
            }
            for pair in btns.windows(2) {
                let (l, n) = (pair[0].1, pair[1].1);
                if n.left - l.right > sc(a, G6) {
                    let x = (l.right + n.left) / 2;
                    fill(dc, &RECT { left: x, top: bar.top + sc(a, G12), right: x + 1, bottom: bar.bottom - sc(a, G12) }, design::divider());
                }
            }
        }
        if let Some((t, _)) = &a.toast {
            let tw = sc(a, G200);
            let tr = RECT { left: (cw - tw) / 2, top: bar.top - sc(a, G52), right: (cw + tw) / 2, bottom: bar.top - sc(a, G14) };
            round(dc, &tr, sc(a, design::R_CARD), style::card(), design::bord());
            text(dc, t, &tr, body, design::texte(), DT_CENTER | DT_VCENTER);
        }
        if a.confirm {
            let (card, ok, no) = confirm_rects(a, &r);
            round(dc, &card, sc(a, design::R_CARD), style::card(), design::bord());
            let name = a.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            text(dc, "Mettre cette image à la corbeille ?", &RECT { left: card.left + sc(a, G18), top: card.top + sc(a, G16), right: card.right - sc(a, G18), bottom: card.top + sc(a, G42) }, strong, design::texte(), DT_LEFT | DT_VCENTER);
            text(dc, &name, &RECT { left: card.left + sc(a, G18), top: card.top + sc(a, G46), right: card.right - sc(a, G18), bottom: card.top + sc(a, G68) }, caption, design::atone(), DT_LEFT | DT_VCENTER);
            round(dc, &no, sc(a, design::R_CONTROL), style::card(), design::bord());
            text(dc, "Annuler", &no, body, design::texte(), DT_CENTER | DT_VCENTER);
            round(dc, &ok, sc(a, design::R_CONTROL), design::principal(), design::principal());
            text(dc, "Supprimer", &ok, body, design::sur_principal(), DT_CENTER | DT_VCENTER);
        }
        if a.fullscreen.is_none() { oxyde_common::frame::paint_buttons(h, dc); }
        BitBlt(wdc, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
    });
}
