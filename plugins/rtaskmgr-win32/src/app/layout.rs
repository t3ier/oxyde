//! Mise en page, dessin et test de survol.
use super::*;

impl App {
    pub fn compute_layout(&self, g: &G, ui: &Ui, d: &Data, w: i32, h: i32) -> Lay {
        let s = g.s;
        let px = |v: f64| (v * s).round() as i32;
        let nav_w = px(if ui.nav_open { NAV_W_OPEN } else { NAV_W });
        let nav = R::new(0, 0, nav_w, h);
        // lignes de 32 px, 2 px entre elles (charte NAV-1) ; « Paramètres » épinglé en bas
        let (row, gap) = (g.sp(ds::H_CONTROL), g.sp(ESP_2));
        let nav_toggle = R::new(0, g.sp(SP_2), px(NAV_W), g.sp(SP_2) + row + gap + g.sp(SP_1));
        let mut top = nav_toggle.b + g.sp(SP_2);
        let nav_items: Vec<R> = NAV
            .iter()
            .map(|_| {
                let r = R::new(0, top, nav_w, top + row);
                top += row + gap;
                r
            })
            .collect();
        let band = R::new(nav_w, 0, w, px(BAND_H));
        let title = R::new(band.l + g.sp(SP_5), 0, band.l + px(G320 as f64), band.b);
        // boutons de droite à gauche ; si la barre de recherche n'a plus la place (fenêtre étroite), ils passent en icônes seules
        let place = |compact: bool| {
            let mut buttons = vec![];
            let mut right = band.r - g.sp(SP_3) - self.win.handle.hwnd().map_or(0, |h| unsafe { oxyde_common::frame::buttons_w(h as _) });
            for (btn, label, glyph) in page_buttons(ui.page).into_iter().rev() {
                let label = if compact { "" } else { label };
                let bw = if label.is_empty() { g.sp(H_BUTTON) } else { g.text_w(label, Font::Semibold) + g.sp(SP_3 * G2 + ds::ICON_S + SP_2) };
                let r = R::new(right - bw, g.sp(SP_2), right, g.sp(SP_2 + H_BUTTON)); // centré dans la barre de commandes de 48
                buttons.push((r, btn, label, glyph));
                right -= bw + g.sp(SP_2);
            }
            buttons.reverse();
            buttons
        };
        let start = title.l + px(G190 as f64).max(g.text_w(page_title(ui.page), Font::Title) + g.sp(SP_5));
        let mut buttons = place(false);
        if buttons.first().is_some_and(|b| b.0.l - start - g.sp(SP_3) < px(G160 as f64)) {
            buttons = place(true);
        }
        let btn_left = buttons.first().map_or(band.r, |b| b.0.l);
        let avail = (btn_left - start - g.sp(SP_3)).max(0);
        // jamais sous les boutons ; une prise de G60 reste libre à côté pour déplacer la fenêtre
        let sw = (avail - px(G60 as f64)).max(avail.min(px(G160 as f64))).min(px(G320 as f64));
        let sx = (((band.l + btn_left) / 2 - sw / 2 + px(G60 as f64)).max(start)).min(btn_left - sw - g.sp(SP_3)).max(start);
        let search = R::new(sx, g.sp(SP_2), sx + sw, g.sp(SP_2 + H_FIELD));
        let body = R::new(nav_w, band.b, w, h);
        let mut lay = Lay {
            client: R::new(0, 0, w, h),
            nav,
            nav_toggle,
            nav_items,
            band,
            title,
            search,
            buttons,
            body,
            table: R::new(0, 0, 0, 0),
            header: R::new(0, 0, 0, 0),
            rows_area: R::new(0, 0, 0, 0),
            col_x: vec![],
            vbar: R::new(0, 0, 0, 0),
            perf_list: R::new(0, 0, 0, 0),
            perf_items: vec![],
            perf_main: R::new(0, 0, 0, 0),
            cores_btn: R::new(0, 0, 0, 0),
            cpu_block: R::new(0, 0, 0, 0),
            cores_area: R::new(0, 0, 0, 0),
        };
        if ui.has_table() {
            let cols = columns(ui.page);
            // le tableau est une carte : marge de 20 sur les côtés, 16 dessus et dessous ; 1 px de bordure
            let card = R::new(body.l + g.sp(SP_5 - G4), body.t + g.sp(SP_4), body.r - g.sp(SP_5 - G4), body.b - g.sp(SP_4));
            let inner = card.inset(1);
            let hh = g.sp(if ui.page == Page::Processes { H_HEADER_METRICS } else { ds::H_HEADER });
            lay.table = card;
            lay.header = R::new(inner.l, inner.t, inner.r, inner.t + hh);
            lay.rows_area = R::new(inner.l, inner.t + hh, inner.r, inner.b);
            // largeur de chaque colonne : celle du modèle, ou plus si l'en-tête ne tient pas
            let page_key = format!("{:?}", ui.page);
            let chosen = |i: usize| d.cfg.colw.iter().find(|c| c.0 == page_key && c.1 == i).map(|c| c.2 as f64);
            let flex = |i: usize| cols[i].w.abs() < f64::EPSILON && chosen(i).is_none(); // the column that takes what is left, unless the user fixed it
            let widths: Vec<i32> = cols.iter().enumerate().map(|(i, c)| if flex(i) { 0 } else { px(chosen(i).unwrap_or(c.w)).max(g.text_w(c.title, Font::Head) + g.sp(SP_2 * G2 + SP_4)) }).collect();
            let fixed: i32 = widths.iter().sum();
            let rest = (inner.w() - fixed).max(px(G140 as f64));
            // sans colonne extensible, la plus large des colonnes de texte prend la place restante (le tableau remplit la carte)
            let grow = if (0..cols.len()).any(flex) { None } else { (0..cols.len()).filter(|&i| cols[i].align == Align::Left).max_by_key(|&i| widths[i]) };
            let extra = if grow.is_some() { (inner.w() - fixed).max(0) } else { 0 };
            let mut x = inner.l;
            lay.col_x.push(x);
            for i in 0..cols.len() {
                x += if flex(i) { rest } else { widths[i] + if grow == Some(i) { extra } else { 0 } };
                lay.col_x.push(x);
            }
            lay.vbar = lay.rows_area;
        }
        if ui.page == Page::Performance {
            lay.perf_list = R::new(body.l, body.t, body.l + px(G268 as f64), body.b);
            let n = perf_kinds(d).len().max(1) as i32;
            let item_h = px(G76 as f64).min((body.h() - px(G16 as f64)) / n); // beaucoup d'appareils : les éléments se compressent
            lay.perf_items = (0..n).map(|i| R::new(lay.perf_list.l + g.sp(SP_2), body.t + g.sp(SP_2) + i * item_h, lay.perf_list.r - g.sp(SP_2), body.t + g.sp(SP_2) + (i + 1) * item_h)).collect();
            lay.perf_main = R::new(lay.perf_list.r + g.sp(SP_5), body.t + g.sp(SP_4), body.r - g.sp(SP_5), body.b - g.sp(SP_3));
            if ui.perf_sel == PerfKind::Cpu {
                let geo = cpu_geo(g, lay.perf_main, d.cfg.cores);
                (lay.cores_btn, lay.cpu_block, lay.cores_area) = (geo.btn, geo.block, geo.cores);
            }
        }
        let _ = d;
        lay
    }

    pub(super) fn content_height(&self, g: &G, ui: &Ui, lay: &Lay, d: &Data) -> f64 {
        match ui.page {
            Page::Insights => {
                let w = (lay.body.w() - g.sp(SP_5 * G2)).min(g.px(G900 as f64));
                d.hints().iter().map(|h| { let (_, t, de) = split_hint(h); let tw = w - g.sp(SP_4 * G2 + G32 + SP_3); let badge = g.sp(G32); ((g.wrap_h(t, Font::Heading, tw) + if de.is_empty() { 0 } else { g.wrap_h(de, Font::Ui, tw) + g.sp(G4) } + g.sp(SP_3 * G2)).max(badge + g.sp(SP_3 * G2)) + g.sp(SP_3)) as f64 }).sum::<f64>() + d.boot_view().map_or(0.0, |v| crate::draw::boot_card_h(g, &v, w) as f64) + g.sp(G32) as f64
            }
            _ => ui.rows.len() as f64 * g.px(ROW_H) as f64,
        }
    }

    pub fn paint(&self, hwnd: HWND) {
        let (Ok(d), Ok(mut ui)) = (self.data.try_borrow(), self.ui.try_borrow_mut()) else {
            unsafe { InvalidateRect(hwnd, null(), 0) };
            return;
        };
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            if w > 0 && h > 0 {
                let mem = winapi::um::wingdi::CreateCompatibleDC(hdc);
                let bmp = winapi::um::wingdi::CreateCompatibleBitmap(hdc, w, h);
                let old = winapi::um::wingdi::SelectObject(mem, bmp as *mut _);
                let g = G { dc: mem, s: self.scale, th: ui.th, fonts: &self.fonts };
                let lay = self.compute_layout(&g, &ui, &d, w, h);
                // le défilement ne dépasse pas le contenu
                let area_h = if ui.has_table() { lay.rows_area.h() } else { lay.body.h() } as f64;
                let max_scroll = (self.content_height(&g, &ui, &lay, &d) - area_h).max(0.0);
                ui.scroll = ui.scroll.clamp(0.0, max_scroll);
                g.fill(lay.client, ui.th.bg);
                match ui.page {
                    Page::Performance => self.draw_performance(&g, &ui, &d, &lay),
                    Page::Insights => self.draw_insights(&g, &ui, &d, &lay),
                    _ => self.draw_table(&g, &ui, &d, &lay),
                }
                self.draw_band(&g, &ui, &d, &lay);
                self.draw_nav(&g, &ui, &lay);
                self.draw_overlay(&g, &ui, lay.client);
                oxyde_common::frame::paint_buttons(hwnd as _, mem as _);
                winapi::um::wingdi::BitBlt(hdc, 0, 0, w, h, mem, 0, 0, winapi::um::wingdi::SRCCOPY);
                winapi::um::wingdi::SelectObject(mem, old);
                winapi::um::wingdi::DeleteObject(bmp as *mut _);
                winapi::um::wingdi::DeleteDC(mem);
                if let Some(path) = layout_log_path() {
                    // tests automatiques : position des boutons, de l'en-tête et de la première ligne (pixels physiques)
                    let mut t = format!("scale={}\nrow0={:?}\nheader={:?}\n", self.scale, (lay.rows_area.l, lay.rows_area.t, lay.rows_area.r, lay.rows_area.b), (lay.header.l, lay.header.t, lay.header.r, lay.header.b));
                    for (r, b, _, _) in &lay.buttons {
                        t += &format!("{:?}={},{},{},{}\n", b, r.l, r.t, r.r, r.b);
                    }
                    for (i, r) in lay.nav_items.iter().enumerate() {
                        t += &format!("nav{i}={},{},{},{}\n", r.l, r.t, r.r, r.b);
                    }
                    t += &format!("toggle={},{},{},{}\ncols={:?}\n", lay.nav_toggle.l, lay.nav_toggle.t, lay.nav_toggle.r, lay.nav_toggle.b, lay.col_x);
                    let _ = std::fs::write(path, t);
                }
                ui.lay = Some(lay);
            }
            EndPaint(hwnd, &ps);
        }
        drop(ui);
        self.place_search();
    }

    /// Place le champ de recherche dans l'en-tête (champ réel, cadre dessiné).
    pub fn place_search(&self) {
        let ui = self.ui.borrow();
        let Some(lay) = &ui.lay else { return };
        let show = ui.page_has_search();
        let s = self.scale;
        let r = lay.search;
        if self.search_rect.get() != r || self.search.visible() != show {
            self.search_rect.set(r);
            let lg = |v: i32| (v as f64 / s).round() as i32;
            // le champ Win32 reçoit le clavier (saisie, IME, presse-papiers) mais reste invisible : le texte, la sélection et le
            // curseur sont dessinés dans la pilule (draw_band)
            self.search.set_position(-4000, -4000); // hors de la fenêtre : il reçoit le clavier sans rien montrer
            self.search.set_size((lg(r.w()) - 32 - 12).max(40) as u32, 24);
            self.search.set_visible(show);
        }
    }

    pub fn invalidate(&self) {
        if let Some(h) = self.win.handle.hwnd() {
            unsafe { InvalidateRect(h, null(), 0) };
        }
    }

    pub(super) fn hit_test(&self, ui: &Ui, x: i32, y: i32) -> Hit {
        let Some(lay) = &ui.lay else { return Hit::None };
        if lay.nav_toggle.contains(x, y) {
            return Hit::NavToggle;
        }
        if let Some(i) = lay.nav_items.iter().position(|r| r.contains(x, y)) {
            return Hit::Nav(i);
        }
        if lay.band.contains(x, y) {
            return lay.buttons.iter().find(|b| b.0.contains(x, y)).map_or(Hit::None, |b| Hit::Button(b.1));
        }
        match ui.page {
            Page::Performance if lay.cores_btn.contains(x, y) => Hit::CoresBtn,
            Page::Performance => lay.perf_items.iter().position(|r| r.contains(x, y)).map_or(Hit::None, Hit::PerfItem),
            _ if ui.has_table() => {
                if lay.header.contains(x, y) {
                    let cols = columns(ui.page);
                    let grip = (4.0 * self.scale).round() as i32;
                    // `lay` date du dernier dessin : après un changement de page il peut avoir moins de colonnes que `cols`
                    let cx = |i: usize| lay.col_x.get(i).copied();
                    if let Some(i) = (0..cols.len()).find(|&i| cx(i + 1).is_some_and(|c| (x - c).abs() <= grip)) { return Hit::Resize(i); }
                    return (0..cols.len()).find(|&i| matches!((cx(i), cx(i + 1)), (Some(a), Some(b)) if x >= a && x < b)).map_or(Hit::None, Hit::Header);
                }
                if lay.rows_area.contains(x, y) {
                    let content = ui.rows.len() as f64 * (ROW_H * self.scale).round();
                    if content > lay.rows_area.h() as f64 && x >= lay.rows_area.r - (10.0 * self.scale) as i32 {
                        return Hit::VBar;
                    }
                    let i = ((y - lay.rows_area.t) as f64 + ui.scroll) / (ROW_H * self.scale).round();
                    let i = i.floor() as usize;
                    if i < ui.rows.len() {
                        let r = &ui.rows[i];
                        if r.aux == "section" {
                            return Hit::None; // a heading: nothing to select
                        }
                        let chev_x = lay.col_x[0] + (12.0 * self.scale) as i32 + r.depth as i32 * (22.0 * self.scale) as i32;
                        if matches!(ui.page, Page::Processes | Page::Users | Page::Boost) && r.expandable && x >= chev_x - (4.0 * self.scale) as i32 && x < chev_x + (22.0 * self.scale) as i32 {
                            return Hit::Chevron(i);
                        }
                        return Hit::Row(i);
                    }
                }
                Hit::None
            }
            _ => Hit::None,
        }
    }

    pub fn btn_enabled(&self, ui: &Ui, d: &Data, b: Btn) -> bool {
        let has_sel = ui.sel.is_some();
        let _ = (d, has_sel);
        match b {
            Btn::RunTask | Btn::More => true,
        }
    }
}
