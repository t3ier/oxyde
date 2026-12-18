//! Dessin des pages du gestionnaire (impl App).
use super::*;

impl App {
    // ---------------- volet latéral ----------------
    pub fn draw_nav(&self, g: &G, ui: &Ui, lay: &Lay) {
        let th = g.th;
        g.fill(lay.nav, th.nav);
        g.vline(lay.nav.r - 1, lay.nav.t, lay.nav.b, th.border);
        let pad = g.sp(SP_2);
        if ui.hit == Hit::NavToggle {
            g.round(R::new(lay.nav_toggle.l + pad, lay.nav_toggle.t, lay.nav_toggle.r - pad, lay.nav_toggle.t + g.sp(ds::H_CONTROL)), g.sp(R_CONTROL), Some(th.bg_hover), None);
        }
        g.glyph(R::new(lay.nav_toggle.l, lay.nav_toggle.t, lay.nav_toggle.r, lay.nav_toggle.t + g.sp(ds::H_CONTROL)), icon::MENU, th.text, true);
        for (i, r) in lay.nav_items.iter().enumerate() {
            let (page, glyph, label) = NAV[i];
            let sel = page == ui.page;
            let hov = ui.hit == Hit::Nav(i);
            let row = R::new(r.l + pad, r.t, r.r - pad - 1, r.b);
            if sel || hov {
                g.round(row, g.sp(R_CONTROL), Some(if sel { th.nav_sel } else { th.bg_hover }), None);
            }
            let ir = R::new(r.l, r.t, r.l + g.px(NAV_W), r.b);
            g.glyph(ir, glyph, ds::glyphe_teinte(glyph).map_or(th.text, crate::ui::Rgb::from_c), true);
            if ui.nav_open {
                g.text(R::new(r.l + g.px(NAV_W), r.t, r.r - g.sp(SP_2), r.b), label, Font::Ui, th.text);
            }
        }
    }

    // ---------------- bandeau de page ----------------
    pub fn draw_band(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        g.fill(lay.band, th.bg);
        g.text(lay.title, page_title(ui.page), Font::Title, th.text);
        if ui.page_has_search() {
            // champ de recherche en pilule : la loupe à gauche (atone), focus clavier orange avec son halo
            let focused = std::env::var_os("OXYDE_PREVIEW_QUERY").is_some() || self.search.handle.hwnd().is_some_and(|h| unsafe { winapi::um::winuser::GetFocus() == h }); // aperçu : focus simulé
            if focused {
                g.round(lay.search.inset(-g.sp(G2)), g.sp(R_PILL), None, Some(th.halo));
                g.round(lay.search.inset(-1), g.sp(R_PILL), None, Some(th.halo));
            }
            g.round(lay.search, g.sp(R_PILL), Some(th.panel), Some(if focused { th.orange } else { th.border }));
            g.glyph(R::new(lay.search.l + g.sp(SP_2), lay.search.t, lay.search.l + g.sp(SP_2 + G24), lay.search.b), icon::SEARCH, th.dim, true);
            // le texte vient du champ Win32 (invisible) : texte, sélection et curseur sont dessinés ici
            let area = R::new(lay.search.l + g.sp(SP_2 + G24 + SP_1), lay.search.t, lay.search.r - g.sp(SP_3), lay.search.b);
            let text: Vec<u16> = ui.search.encode_utf16().collect();
            if text.is_empty() {
                g.text(area, "Rechercher", Font::Ui, th.dim);
                if focused {
                    g.fill(R::new(area.l, area.t + g.sp(SP_2 + G2), area.l + g.sp(G1).max(1), area.b - g.sp(SP_2 + G2)), th.text);
                }
            } else {
                let w_of = |n: usize| g.text_w(&String::from_utf16_lossy(&text[..n.min(text.len())]), Font::Ui);
                let (mut s0, mut s1) = (0u32, 0u32);
                if let Some(h) = self.search.handle.hwnd().filter(|_| focused) {
                    unsafe { winapi::um::winuser::SendMessageW(h, winapi::um::winuser::EM_GETSEL as u32, &mut s0 as *mut u32 as usize, &mut s1 as *mut u32 as isize) };
                }
                let total = w_of(text.len());
                let off = (total - (area.w() - g.sp(SP_1))).max(0); // la fin du texte reste visible
                g.clip(area);
                if s1 > s0 {
                    let (x0, x1) = (area.l - off + w_of(s0 as usize), area.l - off + w_of(s1 as usize));
                    g.fill(R::new(x0, area.t + g.sp(SP_2 + G2), x1, area.b - g.sp(SP_2 + G2)), th.accent);
                    g.text(R::new(area.l - off, area.t, area.r + off, area.b), &ui.search, Font::Ui, th.text);
                    g.clip(R::new(x0, area.t, x1, area.b));
                    g.text(R::new(area.l - off, area.t, area.r + off, area.b), &ui.search, Font::Ui, th.on_accent);
                } else {
                    g.text_in(R::new(area.l - off, area.t, area.r + off + g.sp(SP_5), area.b), &ui.search, Font::Ui, th.text, winapi::um::winuser::DT_LEFT | winapi::um::winuser::DT_VCENTER | winapi::um::winuser::DT_SINGLELINE | winapi::um::winuser::DT_NOCLIP);
                    if focused {
                        let cx = area.l - off + w_of(s0 as usize);
                        g.fill(R::new(cx, area.t + g.sp(SP_2 + G2), cx + 1, area.b - g.sp(SP_2 + G2)), th.text);
                    }
                }
                g.unclip();
            }
        }
        for (r, btn, label, glyph) in &lay.buttons {
            let enabled = self.btn_enabled(ui, d, *btn);
            draw_button(g, *r, label, glyph, btn_kind(*btn), enabled, enabled && ui.hit == Hit::Button(*btn));
        }
        g.hline(lay.band.l, lay.band.r, lay.band.b - 1, th.border);
    }

    // ---------------- tableau ----------------
    pub fn draw_table(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let page = ui.page;
        let cols = columns(page);
        let xs = &lay.col_x;
        let area = lay.rows_area;
        let end = xs[cols.len()].min(area.r);
        // cadre = carte : bordure 1 px, rayon 10, sans ombre ; le contenu est découpé dans le cadre
        g.round(lay.table, g.sp(R_CARD), Some(th.panel), Some(th.border));
        g.clip_round(lay.table.inset(1), R_CARD - 1);

        // en-tête : fond_2, capitales espacées atone (en-têtes de colonnes seulement)
        let sort = ui.sort_of(page);
        g.fill(lay.header, th.head);
        for (i, c) in cols.iter().enumerate() {
            let cell = R::new(xs[i], lay.header.t, xs[i + 1].min(lay.header.r), lay.header.b);
            let mut fill = None;
            if let Some(m) = c.metric {
                fill = Some(heat(&th, agg_value(d, m), 100.0));
            }
            if ui.hit == Hit::Header(i) || sort.0 == i {
                fill = Some(fill.unwrap_or(th.head).lerp(th.text, ds::MIX_HOVER));
            }
            if let Some(f) = fill {
                g.fill(cell, f);
            }
            let inner = cell.inset(g.sp(SP_2));
            let metric_head = c.metric.is_some() && page == Page::Processes;
            if let Some(m) = c.metric {
                let val = agg_text(d, m);
                if page == Page::Processes {
                    g.text_right(R::new(inner.l, cell.t + g.sp(SP_1), inner.r, cell.t + g.sp(G32)), &val, Font::Big, th.text);
                    g.head(R::new(inner.l, cell.t + g.sp(G32), inner.r, cell.b - g.sp(SP_1)), c.title, th.dim, true);
                } else {
                    g.head(inner, c.title, th.dim, true);
                }
            } else if c.align == Align::Right {
                g.head(R::new(inner.l, cell.t, inner.r, cell.b), c.title, th.dim, true);
            } else {
                let lr = R::new(inner.l + if i == 0 { g.sp(SP_3) } else { 0 }, cell.t, inner.r, cell.b);
                g.head(lr, c.title, th.dim, false);
            }
            if sort.0 == i {
                let ch = if sort.1 { icon::CHEVRON_DOWN } else { icon::CHEVRON_UP };
                if metric_head {
                    g.glyph(R::new(cell.l, cell.t, cell.l + g.sp(SP_5), cell.t + g.sp(SP_5)), ch, th.text, true);
                } else if c.align == Align::Right {
                    // un chiffre aligné à droite : la flèche passe devant le titre, qui garde son bord droit
                    let tw = g.text_w(c.title, Font::Head);
                    g.glyph(R::new(inner.r - tw - g.sp(SP_5 + SP_2), cell.t, inner.r - tw - g.sp(SP_2), cell.b), ch, th.dim, true);
                } else {
                    let tw = g.text_w(c.title, Font::Head);
                    let x = inner.l + if i == 0 { g.sp(SP_3) } else { 0 } + tw + g.sp(SP_2 + G4);
                    g.glyph(R::new(x, cell.t, x + g.sp(SP_4), cell.b), ch, th.dim, true);
                }
            }
        }
        g.hline(lay.header.l, lay.header.r, lay.header.b - 1, th.border);

        // lignes
        let row_h = g.px(ROW_H);
        g.clip_round(lay.table.inset(1), R_CARD - 1); // l'en-tête n'a pas bougé la découpe ; on la rétablit pour les lignes
        unsafe { winapi::um::wingdi::IntersectClipRect(g.dc, area.l, area.t, area.r, area.b) };
        let first = (ui.scroll / row_h as f64).floor().max(0.0) as usize;
        let last = ((ui.scroll + area.h() as f64) / row_h as f64).ceil() as usize + 1;
        for (i, row) in ui.rows.iter().enumerate().skip(first).take(last.saturating_sub(first)) {
            let y = area.t + i as i32 * row_h - ui.scroll as i32;
            if row.aux == "section" {
                g.fill(R::new(area.l, y, end, y + row_h), th.panel);
                g.text(R::new(xs[0] + g.sp(SP_3), y, end, y + row_h), &row.cells[0], Font::Head, th.dim);
                continue;
            }
            let selected = ui.sel.as_deref() == Some(row.key.as_str());
            let hovered = matches!(ui.hit, Hit::Row(j) | Hit::Chevron(j) if j == i);
            let base = if selected { if hovered { th.sel_hover } else { th.sel } } else if hovered { th.hover } else { th.panel };
            g.fill(R::new(area.l, y, end, y + row_h), base);
            let fg = if selected { th.on_sel } else { th.text };
            let dim = if selected { th.on_sel } else { th.dim };
            for (ci, c) in cols.iter().enumerate() {
                let cell = R::new(xs[ci], y, xs[ci + 1], y + row_h);
                let mut tc = fg;
                if let Some(Some((v, scale))) = row.heat.get(ci) {
                    if !selected {
                        let h = heat(&th, *v, *scale);
                        g.fill(cell, if hovered { h.lerp(th.text, ds::MIX_HEAT_HOVER) } else { h });
                    }
                    if *v < 0.05 {
                        tc = dim;
                    }
                }
                let text = row.cells.get(ci).map(String::as_str).unwrap_or("");
                let inner = R::new(cell.l + g.sp(SP_2), cell.t, cell.r - g.sp(SP_2), cell.b);
                if ci == 0 {
                    let mut x = inner.l + g.sp(SP_2) + row.depth as i32 * g.sp(SP_5);
                    if matches!(page, Page::Processes | Page::Users | Page::Boost) {
                        if row.expandable {
                            g.glyph(R::new(x - g.sp(SP_1), y, x + g.sp(SP_4), y + row_h), if row.expanded { icon::CHEVRON_DOWN } else { icon::CHEVRON_RIGHT }, dim, true);
                        }
                        x += g.sp(SP_5);
                    }
                    if row.icon_path.is_some() || page == Page::Processes || (page == Page::Users && row.depth > 0) {
                        let sz = g.sp(ICON_S);
                        let ico = row.icon_path.as_deref().and_then(|p| d.res.get(p)).map_or(0, |r| r.icon);
                        g.icon(if ico != 0 { ico } else { d.res.generic_icon }, x, y + (row_h - sz) / 2, sz);
                        x += sz + g.sp(SP_2);
                    }
                    g.text(R::new(x, y, inner.r, y + row_h), text, Font::Ui, fg);
                } else if c.align == Align::Right {
                    g.text_right(inner, text, Font::Ui, tc);
                } else {
                    g.text(inner, text, Font::Ui, tc);
                }
            }
        }
        g.unclip();

        if ui.rows.is_empty() {
            // état vide : icône discrète, titre, une phrase
            let (title, sub) = if ui.search.is_empty() { ("Aucune donnée", "Rien à afficher pour le moment") } else { ("Aucun résultat", "Modifiez ou effacez la recherche") };
            let cy = area.t + g.sp(SP_5 * G2);
            g.glyph_in(R::new(area.l, cy, area.r, cy + g.sp(ds::ICON_L)), if ui.search.is_empty() { icon::INFO } else { icon::SEARCH }, Font::IconsL, th.discret);
            g.text_center(R::new(area.l, cy + g.sp(ds::ICON_L + SP_2), area.r, cy + g.sp(ds::ICON_L + SP_2 + G24)), title, Font::Heading, th.text);
            g.text_center(R::new(area.l, cy + g.sp(ds::ICON_L + SP_2 + G24), area.r, cy + g.sp(ds::ICON_L + SP_2 + G44)), sub, Font::Small, th.dim);
        }

        // barre de défilement
        let content = ui.rows.len() as f64 * row_h as f64;
        if content > area.h() as f64 {
            let track = lay.vbar;
            let thumb_h = ((area.h() as f64 / content) * track.h() as f64).max(g.sp(SP_5) as f64);
            let max_scroll = content - area.h() as f64;
            let ty = track.t as f64 + (ui.scroll / max_scroll) * (track.h() as f64 - thumb_h);
            let active = ui.drag.is_some() || ui.hit == Hit::VBar;
            let w = if active { g.sp(SP_1 + G2) } else { g.sp(SP_1) };
            g.round(R::new(track.r - w - g.sp(G2), ty as i32, track.r - g.sp(G2), (ty + thumb_h) as i32), g.sp(R_PILL), Some(if active { th.dim } else { th.discret }), None);
        }
        g.unclip();
        g.round(lay.table, g.sp(R_CARD), None, Some(th.border));
    }

    // ---------------- « Ce qui ralentit » ----------------
    pub fn draw_insights(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let mut y = lay.body.t + g.sp(SP_4) - ui.scroll as i32;
        let w = (lay.body.w() - g.sp(SP_5 * G2)).min(g.px(G900 as f64));
        g.clip(lay.body);
        for h in d.hints() {
            let (tone, title, detail) = split_hint(&h);
            let badge = g.sp(G32);
            let tx = g.sp(SP_4) + badge + g.sp(SP_3); // text column, right of the icon
            let tw = w - tx - g.sp(SP_4);
            let (th_title, th_detail) = (g.wrap_h(title, Font::Heading, tw), if detail.is_empty() { 0 } else { g.wrap_h(detail, Font::Ui, tw) + g.sp(G4) });
            let card_h = (th_title + th_detail + g.sp(SP_3 * G2)).max(badge + g.sp(SP_3 * G2));
            let r = R::new(lay.body.l + g.sp(SP_5), y, lay.body.l + g.sp(SP_5) + w, y + card_h);
            g.round(r, g.sp(R_CARD), Some(th.panel), Some(th.border));
            let (glyph, color) = match tone {
                Tone::Ok => (icon::CHECK, th.good),
                Tone::Warn => (icon::WARNING, th.warn),
            };
            let b = R::new(r.l + g.sp(SP_4), r.t + g.sp(SP_3), r.l + g.sp(SP_4) + badge, r.t + g.sp(SP_3) + badge);
            g.round(b, g.sp(R_PILL), Some(th.hover), None);
            g.glyph(b, glyph, color, false);
            g.text_wrapped(R::new(r.l + tx, r.t + g.sp(SP_3), r.r - g.sp(SP_4), r.t + g.sp(SP_3) + th_title), title, Font::Heading, th.text);
            if !detail.is_empty() {
                g.text_wrapped(R::new(r.l + tx, r.t + g.sp(SP_3) + th_title + g.sp(G4), r.r - g.sp(SP_4), r.b - g.sp(SP_3)), detail, Font::Ui, th.dim);
            }
            y += card_h + g.sp(SP_3);
        }
        if let Some(v) = d.boot_view() {
            let r = R::new(lay.body.l + g.sp(SP_5), y, lay.body.l + g.sp(SP_5) + w, y + boot_card_h(g, &v, w));
            draw_boot_card(g, &v, r);
        }
        g.unclip();
    }

    // ---------------- « Performances » ----------------
    pub fn draw_performance(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let items = perf_items(d);
        let sel_idx = items.iter().position(|i| i.kind == ui.perf_sel).unwrap_or(0);
        g.fill(lay.perf_list, th.bg);
        for (i, r) in lay.perf_items.iter().enumerate() {
            let it = &items[i];
            let sel = sel_idx == i;
            let hov = ui.hit == Hit::PerfItem(i);
            if sel || hov {
                g.round(r.inset(g.sp(ESP_2)), g.sp(R_CONTROL), Some(if sel { th.nav_sel } else { th.bg_hover }), None);
            }
            let thumb = R::new(r.l + g.sp(SP_3), r.t + g.sp(SP_3), r.l + g.sp(SP_3 + G72), r.b - g.sp(SP_3));
            draw_graph(g, thumb, &it.graphs[0].series, it.graphs[0].ymax, false, None);
            let tx = thumb.r + g.sp(SP_3);
            g.text(R::new(tx, r.t + g.sp(SP_2), r.r - g.sp(SP_2), r.t + g.sp(G28)), &it.title, Font::Semibold, th.text);
            g.text(R::new(tx, r.t + g.sp(G28), r.r - g.sp(SP_2), r.t + g.sp(G44)), &it.line1, Font::Small, th.dim);
            g.text(R::new(tx, r.t + g.sp(G44), r.r - g.sp(SP_2), r.t + g.sp(G60)), &it.line2, Font::Small, th.dim);
        }
        g.vline(lay.perf_list.r, lay.perf_list.t, lay.perf_list.b, th.border);

        let m = lay.perf_main;
        let it = &items[sel_idx];
        g.text(R::new(m.l, m.t, m.r - g.px(G420 as f64), m.t + g.sp(G40)), &it.big_title, Font::Title, th.text);
        g.text_right(R::new(m.r - g.px(G420 as f64), m.t, m.r, m.t + g.sp(G40)), &it.device, Font::Heading, th.texte_2);

        let cpu = it.kind == PerfKind::Cpu;
        let geo = cpu_geo(g, m, d.cfg.cores);
        let frac = match it.layout {
            GLayout::Single => 0.40,
            GLayout::Stack => 0.40,
            GLayout::Grid => 0.46,
        };
        let block_h = ((m.h() as f64 * frac) as i32).max(g.sp(G180));
        let block = if cpu { geo.block } else { R::new(m.l, m.t + g.sp(G48), m.r, m.t + g.sp(G48) + block_h) };
        if cpu {
            self.draw_cpu_block(g, ui, d, it, &geo);
        } else {
            self.draw_graph_block(g, it, block);
        }
        g.text(R::new(m.l, block.b + g.sp(SP_1), m.l + g.px(G200 as f64), block.b + g.sp(SP_1 + G16)), "60 secondes", Font::Small, th.dim);
        let mut y = block.b + g.sp(SP_1 + G16 + SP_3);
        if cpu {
            let b = geo.btn;
            let hov = ui.hit == Hit::CoresBtn;
            g.round(b, g.sp(R_CONTROL), Some(if hov { th.bg_hover } else { th.panel }), Some(th.border));
            let label = if d.cfg.cores { "Afficher le graphique global" } else { "Afficher les cœurs logiques" };
            g.glyph(R::new(b.l + g.sp(SP_3), b.t, b.l + g.sp(SP_3 + ICON_S), b.b), icon::GRID, th.text, true);
            g.text(R::new(b.l + g.sp(SP_3 + ICON_S + SP_2), b.t, b.r - g.sp(SP_3), b.b), label, Font::Semibold, th.text);
            y = b.b + g.sp(SP_3);
        } else {
            g.text_right(R::new(m.r - g.px(G100 as f64), block.b + g.sp(SP_1), m.r, block.b + g.sp(SP_1 + G16)), "0", Font::Small, th.dim);
        }
        if let Some((cap, segs)) = &it.composition {
            g.text(R::new(m.l, y, m.r, y + g.sp(G16)), cap, Font::Small, th.dim);
            let br = R::new(m.l, y + g.sp(SP_5), m.r, y + g.sp(SP_5 + SP_2));
            g.round(br, g.sp(R_PILL), Some(th.border), None);
            g.clip_round(R::new(br.l, br.t, br.r - 1, br.b - 1), R_PILL);
            let mut x = br.l;
            for (frac, color) in segs {
                let w = (br.w() as f32 * frac) as i32;
                g.fill(R::new(x, br.t, (x + w).min(br.r), br.b), *color);
                x += w;
            }
            g.unclip();
            y = br.b + g.sp(SP_4);
        }
        // chiffres clés à gauche, détails à droite
        let colw = g.px(G170 as f64);
        let cols = it.stat_cols.max(1).min(((m.w() + g.sp(SP_5)) / (colw + g.sp(SP_5))).max(1) as usize);
        let stride = g.sp(G56);
        let (mut bx, mut by) = (m.l, y);
        for (i, (label, value)) in it.stats.iter().enumerate() {
            if i > 0 && i % cols == 0 {
                bx = m.l;
                by += stride;
            }
            g.text(R::new(bx, by, bx + colw, by + g.sp(SP_4)), label, Font::Small, th.dim);
            g.text(R::new(bx, by + g.sp(SP_4), bx + colw + g.sp(SP_3), by + g.sp(SP_4 + G28)), value, Font::Title, th.text);
            bx += colw + g.sp(SP_5);
        }
        // les détails vont à droite des chiffres quand la place suffit, sinon dessous : dans une fenêtre étroite la colonne
        // des valeurs commençait au-delà du bord droit et n'affichait rien (#170)
        let stats_r = m.l + cols as i32 * (colw + g.sp(SP_5)) + g.sp(SP_5);
        let (rx, mut ry) = if m.r - stats_r >= g.px(G380 as f64) { (stats_r.max(m.r - g.px(G520 as f64)), y) } else { (m.l, by + stride) };
        if rx == m.l && it.facts.len() > 3 {
            // sous les chiffres : deux colonnes de détails, pour tenir dans la fenêtre
            let half = it.facts.len().div_ceil(2);
            let cw = (m.r - m.l) / 2;
            let kw = g.px(G150 as f64).min(cw * 3 / 5);
            for (i, (k, v)) in it.facts.iter().enumerate() {
                let (cx, cy) = (m.l + (i / half) as i32 * cw, ry + (i % half) as i32 * g.sp(G24));
                g.text(R::new(cx, cy, cx + kw, cy + g.sp(G24)), k, Font::Small, th.dim);
                g.text(R::new(cx + kw, cy, cx + cw - g.sp(SP_2), cy + g.sp(G24)), v, Font::Small, th.text);
            }
            return;
        }
        let kw = g.px(G230 as f64).min((m.r - rx) * 3 / 5);
        for (k, v) in &it.facts {
            g.text(R::new(rx, ry, rx + kw, ry + g.sp(G24)), k, Font::Small, th.dim);
            g.text(R::new(rx + kw, ry, m.r, ry + g.sp(G24)), v, Font::Small, th.text);
            ry += g.sp(G24);
        }
    }

    /// Page CPU : la courbe globale, puis (si activé) la grille d'un mini-graphique par cœur logique.
    pub(super) fn draw_cpu_block(&self, g: &G, ui: &Ui, d: &Data, it: &PerfItem, geo: &CpuGeo) {
        let th = g.th;
        let one = |gs: &GraphSpec, rr: R| {
            let lab = g.sp(G20);
            g.text(R::new(rr.l, rr.t, rr.r - g.px(G72 as f64), rr.t + lab), &gs.label, Font::Small, th.dim);
            g.text_right(R::new(rr.r - g.px(G72 as f64), rr.t, rr.r, rr.t + lab), &gs.right, Font::Small, th.dim);
            draw_graph(g, R::new(rr.l, rr.t + lab + g.sp(G2), rr.r, rr.b), &gs.series, gs.ymax, true, Some(unit_of(&gs.right)));
        };
        if !d.cfg.cores {
            one(&it.graphs[0], geo.graph);
            return;
        }
        let a = geo.cores;
        let n = d.series.cores.len();
        let gap = g.sp(SP_2);
        let lab = g.sp(G20);
        g.text(R::new(a.l, a.t, a.r, a.t + lab), &format!("Utilisation par cœur logique ({n})"), Font::Small, th.dim);
        let area = R::new(a.l, a.t + lab + g.sp(G2), a.r, a.b);
        let dims = grid_dims(n, area.w(), area.h(), gap, g.sp(G104), g.sp(G56));
        // défilement par lignes entières : un graphique n'est dessiné que s'il est entièrement visible
        let stride = dims.ch + gap;
        let visible = ((area.h() + gap) / stride).max(1);
        let max_first = (dims.rows - visible).max(0);
        let first = ((ui.cores_scroll.get() / stride as f64).round() as i32).clamp(0, max_first);
        ui.cores_scroll.set((first * stride) as f64);
        for i in 0..n {
            let row = i as i32 / dims.cols;
            if row < first || row >= first + visible {
                continue;
            }
            let (cx, cy) = (area.l + (i as i32 % dims.cols) * (dims.cw + gap), area.t + (row - first) * stride);
            let cell = R::new(cx, cy, cx + dims.cw, cy + dims.ch);
            let q = &d.series.cores[i];
            draw_graph(g, cell, &[(q, series_main(&th))], 100.0, false, Some("%"));
            g.text(R::new(cell.l + g.sp(SP_2), cell.t + g.sp(SP_1), cell.r, cell.t + g.sp(G20)), &i.to_string(), Font::Small, th.dim);
            g.text_right(R::new(cell.l, cell.t + g.sp(SP_1), cell.r - g.sp(SP_2), cell.t + g.sp(G20)), &format!("{:.0} %", q.back().copied().unwrap_or(0.0)), Font::Small, th.text);
        }
        if max_first > 0 {
            // filet de défilement discret à droite de la grille
            let total = dims.rows;
            let (tw, hh) = (g.sp(SP_1), (area.h() * visible / total).max(g.sp(SP_5)));
            let ty = area.t + (area.h() - hh) * first / max_first;
            g.round(R::new(area.r + g.sp(G2), ty, area.r + g.sp(G2) + tw, ty + hh), g.sp(R_PILL), Some(th.discret), None);
        }
    }

    /// Graphiques de la page : un grand, deux l'un sous l'autre ou une grille 2×N.
    pub(super) fn draw_graph_block(&self, g: &G, it: &PerfItem, r: R) {
        let gap = g.sp(SP_3);
        let one = |gs: &GraphSpec, rr: R| {
            let lab = g.sp(G20);
            g.text(R::new(rr.l, rr.t, rr.r - g.px(G72 as f64), rr.t + lab), &gs.label, Font::Small, g.th.dim);
            g.text_right(R::new(rr.r - g.px(G72 as f64), rr.t, rr.r, rr.t + lab), &gs.right, Font::Small, g.th.dim);
            draw_graph(g, R::new(rr.l, rr.t + lab + g.sp(G2), rr.r, rr.b), &gs.series, gs.ymax, true, Some(unit_of(&gs.right)));
        };
        match it.layout {
            GLayout::Single => one(&it.graphs[0], r),
            GLayout::Stack => {
                let h1 = (r.h() as f32 * 0.62) as i32;
                one(&it.graphs[0], R::new(r.l, r.t, r.r, r.t + h1 - gap / 2));
                if let Some(g2) = it.graphs.get(1) {
                    one(g2, R::new(r.l, r.t + h1 + gap / 2, r.r, r.b));
                }
            }
            GLayout::Grid => {
                let n = it.graphs.len() as i32;
                let rows = (n + 1) / 2;
                let (cw, ch) = ((r.w() - gap) / 2, (r.h() - gap * (rows - 1)) / rows);
                for (i, gs) in it.graphs.iter().enumerate() {
                    let (cx, cy) = (r.l + (i as i32 % 2) * (cw + gap), r.t + (i as i32 / 2) * (ch + gap));
                    one(gs, R::new(cx, cy, cx + cw, cy + ch));
                }
            }
        }
    }

    // ---------------- info-bulle et notification ----------------
    pub fn draw_overlay(&self, g: &G, ui: &Ui, client: R) {
        let th = g.th;
        if let Some((text, (mx, my))) = &ui.tip {
            let w = (g.text_w(text, Font::Small) + g.sp(SP_5 + SP_2)).min(g.px(G430 as f64));
            let h = g.wrap_h(text, Font::Small, w - g.sp(SP_5)) + g.sp(SP_5);
            let mut x = mx + g.sp(SP_3);
            let mut y = my + g.sp(G20);
            if x + w > client.r {
                x = client.r - w - g.sp(SP_2);
            }
            if y + h > client.b {
                y = my - h - g.sp(SP_2);
            }
            let r = R::new(x, y, x + w, y + h);
            g.shadow(r, R_CONTROL);
            g.round(r, g.sp(R_CONTROL), Some(th.panel), Some(th.border));
            g.text_wrapped(R::new(r.l + g.sp(SP_3), r.t + g.sp(SP_3), r.r - g.sp(SP_3), r.b - g.sp(SP_3)), text, Font::Small, th.text);
        }
        if let Some((text, (px, py))) = GTIP.with_borrow_mut(|t| t.take()) {
            let (w, h) = (g.text_w(&text, Font::Small) + g.sp(SP_5), g.sp(G28));
            let x = (px - w / 2).clamp(client.l + g.sp(SP_2), (client.r - w - g.sp(SP_2)).max(client.l));
            let y = (py - h - g.sp(SP_2)).max(client.t + g.sp(SP_2));
            let r = R::new(x, y, x + w, y + h);
            g.shadow(r, R_CONTROL);
            g.round(r, g.sp(R_CONTROL), Some(th.panel), Some(th.border));
            g.text_center(r, &text, Font::Small, th.text);
        }
        if let Some((msg, _)) = &ui.toast {
            let tw = g.text_w(msg, Font::Ui).min(client.w() - g.sp(G160)) + g.sp(G40);
            let r = R::new(client.l + (client.w() - tw) / 2 + g.sp(SP_5), client.b - g.sp(G64), client.l + (client.w() + tw) / 2 + g.sp(SP_5), client.b - g.sp(SP_4 + SP_2 + G4));
            g.shadow(r, R_CARD);
            g.round(r, g.sp(R_CARD), Some(th.panel), Some(th.border));
            g.text_center(r.inset(g.sp(SP_2)), msg, Font::Ui, th.text);
        }
    }
}
