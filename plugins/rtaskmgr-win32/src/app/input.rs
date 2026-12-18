//! Événements souris et clavier.
use super::*;

impl App {
    pub fn on_mouse_move(&self, hwnd: HWND, x: i32, y: i32) {
        let mut ui = self.ui.borrow_mut();
        ui.mouse = (x, y);
        GMOUSE.set((x, y));
        let hit = self.hit_test(&ui, x, y);
        let mut redraw = hit != ui.hit || ui.page == Page::Performance; // the graphs follow the pointer
        ui.hit = hit;
        if let Some((i, x0, w0)) = ui.col_drag {
            let key = format!("{:?}", ui.page);
            let w = (w0 + (x - x0) as f64 / self.scale).clamp(40.0, 900.0).round() as u32;
            let mut d = self.data.borrow_mut();
            d.cfg.colw.retain(|c| !(c.0 == key && c.1 == i));
            d.cfg.colw.push((key, i, w));
            drop(d);
            drop(ui);
            self.invalidate();
            return;
        }
        if let Some((sy, s0)) = ui.drag
            && let Some(lay) = ui.lay.clone() {
                let content = ui.rows.len() as f64 * (ROW_H * self.scale).round();
                let area = lay.rows_area.h() as f64;
                if content > area {
                    let thumb = ((area / content) * area).max(24.0 * self.scale);
                    ui.scroll = (s0 + (y - sy) as f64 * (content - area) / (area - thumb)).clamp(0.0, content - area);
                    redraw = true;
                }
            }
        // info-bulle sur la cellule « Suspect » : après une courte pause
        let mut want_tip: Option<(String, (i32, i32))> = None;
        if let (Hit::Row(i), Some(lay)) = (hit, &ui.lay)
            && ui.page == Page::Processes {
                let last = lay.col_x.len() - 2;
                if x >= lay.col_x[last] && x < lay.col_x[last + 1]
                    && let Some(r) = ui.rows.get(i)
                        && !r.tip.is_empty() {
                            want_tip = Some((r.tip.clone(), (x, y)));
                        }
            }
        // icon-only controls say what they do after the same short pause
        if want_tip.is_none() {
            let txt = match (hit, &ui.lay) {
                (Hit::NavToggle, _) => Some(if ui.nav_open { "Réduire le menu".to_string() } else { "Développer le menu".to_string() }),
                (Hit::Nav(i), _) if !ui.nav_open => NAV.get(i).map(|n| n.2.to_string()),
                (Hit::Button(b), Some(lay)) => lay.buttons.iter().find(|x| x.1 == b).map(|x| x.2.to_string()),
                (Hit::CoresBtn, _) => Some("Afficher les cœurs logiques ou le graphique global".to_string()),
                _ => None,
            };
            if let Some(t) = txt.filter(|t| !t.is_empty()) { want_tip = Some((t, (x, y))); }
        }
        if want_tip.is_none() && ui.tip.is_some() {
            ui.tip = None;
            redraw = true;
        }
        let pending = want_tip.is_some();
        drop(ui);
        unsafe {
            if pending {
                *self.pending_tip().borrow_mut() = want_tip;
                SetTimer(hwnd, 77, 350, None);
            } else {
                KillTimer(hwnd, 77);
            }
            let mut t = TRACKMOUSEEVENT { cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        if redraw {
            self.invalidate();
        }
    }

    pub(super) fn pending_tip(&self) -> &'static RefCell<Option<(String, (i32, i32))>> {
        thread_local! { static P: &'static RefCell<Option<(String, (i32, i32))>> = Box::leak(Box::new(RefCell::new(None))); }
        P.with(|p| *p)
    }

    pub fn on_tip_timer(&self, hwnd: HWND) {
        unsafe { KillTimer(hwnd, 77) };
        let Some(tip) = self.pending_tip().borrow_mut().take() else { return };
        if let Some(log) = std::env::var_os("RTASKMGR_TIP_LOG") {
            let _ = std::fs::write(log, &tip.0); // tests automatiques : texte que l'info-bulle afficherait
        }
        self.ui.borrow_mut().tip = Some(tip);
        self.invalidate();
    }

    pub fn on_mouse_leave(&self) {
        GMOUSE.set((-1, -1));
        let mut ui = self.ui.borrow_mut();
        ui.hit = Hit::None;
        ui.tip = None;
        drop(ui);
        self.invalidate();
    }

    pub fn on_lbutton_down(&self, hwnd: HWND, x: i32, y: i32) {
        unsafe { SetFocus(hwnd) };
        let in_search = self.ui.borrow().page_has_search() && self.ui.borrow().lay.as_ref().is_some_and(|l| l.search.contains(x, y));
        if in_search && let Some(h) = self.search.handle.hwnd() {
            unsafe {
                SetFocus(h);
                SendMessageW(h, EM_SETSEL as u32, usize::MAX >> 1, -1isize as _);
            }
            self.invalidate();
            return;
        }
        let hit = {
            let mut ui = self.ui.borrow_mut();
            ui.tip = None;
            self.hit_test(&ui, x, y)
        };
        match hit {
            Hit::NavToggle => {
                let mut ui = self.ui.borrow_mut();
                ui.nav_open = !ui.nav_open;
            }
            Hit::Nav(i) => self.go_page(NAV[i].0),
            Hit::Button(b) => self.on_button(hwnd, b),
            Hit::Header(i) => {
                {
                    let mut ui = self.ui.borrow_mut();
                    let cols = columns(ui.page);
                    let cur = ui.sort_of(ui.page);
                    // « Ralentit le démarrage » est une phrase alignée à gauche, mais se trie comme un coût : le plus lourd d'abord
                    let numeric = cols[i].align == Align::Right || cols[i].metric.is_some() || (ui.page == Page::Startup && i == 3);
                    let ns = if cur.0 == i { (i, !cur.1) } else { (i, numeric) };
                    let p = ui.page;
                    ui.sorts.insert(p, ns);
                }
                self.rebuild();
            }
            Hit::Chevron(i) => {
                let key = self.ui.borrow().rows.get(i).map(|r| r.key.clone());
                if let Some(k) = key {
                    self.toggle_expand(&k);
                }
            }
            Hit::Row(i) => {
                let mut dbl: Option<String> = None;
                {
                    let mut ui = self.ui.borrow_mut();
                    if let Some(r) = ui.rows.get(i) {
                        let key = r.key.clone();
                        let now = Instant::now();
                        if let Some((t, k)) = &ui.last_click
                            && *k == key && now.duration_since(*t) < Duration::from_millis(450) {
                                dbl = Some(key.clone());
                            }
                        ui.last_click = Some((now, key.clone()));
                        ui.sel = Some(key);
                    }
                }
                if let Some(k) = dbl {
                    self.toggle_expand(&k);
                }
            }
            Hit::Resize(i) => {
                let mut ui = self.ui.borrow_mut();
                if let Some(l) = ui.lay.as_ref() {
                    let w0 = (l.col_x[i + 1] - l.col_x[i]) as f64 / self.scale;
                    ui.col_drag = Some((i, x, w0));
                    unsafe { SetCapture(hwnd) };
                }
            }
            Hit::VBar => {
                let mut ui = self.ui.borrow_mut();
                ui.drag = Some((y, ui.scroll));
                unsafe { SetCapture(hwnd) };
            }
            Hit::PerfItem(i) => {
                let kind = perf_kinds(&self.data.borrow()).get(i).copied();
                if let Some(k) = kind {
                    self.ui.borrow_mut().perf_sel = k;
                    self.data.borrow_mut().want_gpu_temp = matches!(k, PerfKind::Gpu(_)); // température tout de suite, sans attendre le prochain tick
                }
            }
            Hit::CoresBtn => self.do_act(Act::ToggleCores),
            Hit::None => {}
        }
        self.invalidate();
    }

    pub fn on_lbutton_up(&self) {
        if self.ui.borrow_mut().col_drag.take().is_some() {
            unsafe { ReleaseCapture() };
            self.save_settings();
            self.rebuild();
            return;
        }
        let mut ui = self.ui.borrow_mut();
        if ui.drag.take().is_some() {
            unsafe { ReleaseCapture() };
        }
    }

    pub fn on_wheel(&self, delta: i16) {
        let mut ui = self.ui.borrow_mut();
        if ui.page == Page::Performance && self.data.borrow().cfg.cores && ui.lay.as_ref().is_some_and(|l| l.cores_area.contains(ui.mouse.0, ui.mouse.1)) {
            let v = ui.cores_scroll.get() - delta as f64 / 120.0 * 64.0 * self.scale;
            ui.cores_scroll.set(v.max(0.0));
            drop(ui);
            self.invalidate();
            return;
        }
        ui.scroll -= delta as f64 / 120.0 * 3.0 * (ROW_H * self.scale).round();
        ui.tip = None;
        drop(ui);
        self.invalidate();
    }

    pub fn on_rbutton_up(&self, hwnd: HWND, x: i32, y: i32) {
        let hit = {
            let ui = self.ui.borrow();
            self.hit_test(&ui, x, y)
        };
        let cpu_graph = {
            let ui = self.ui.borrow();
            ui.page == Page::Performance && ui.perf_sel == PerfKind::Cpu && ui.lay.as_ref().is_some_and(|l| l.cpu_block.contains(x, y))
        };
        if cpu_graph {
            let items = [MI::Check("Afficher les cœurs logiques", Act::ToggleCores, self.data.borrow().cfg.cores)];
            let (px, py) = self.to_screen(hwnd, x, y);
            if let Some(a) = self.show_menu(hwnd, &items, px, py) {
                self.do_act(a);
            }
            return;
        }
        if let Hit::Row(i) | Hit::Chevron(i) = hit {
            {
                let mut ui = self.ui.borrow_mut();
                if let Some(r) = ui.rows.get(i) {
                    ui.sel = Some(r.key.clone());
                }
            }
            self.invalidate();
            let items = self.row_menu();
            let (px, py) = self.to_screen(hwnd, x, y);
            if let Some(a) = self.show_menu(hwnd, &items, px, py) {
                self.do_act(a);
            }
        }
    }

    pub(super) fn to_screen(&self, hwnd: HWND, x: i32, y: i32) -> (i32, i32) {
        let mut p = winapi::shared::windef::POINT { x, y };
        unsafe { ClientToScreen(hwnd, &mut p) };
        (p.x, p.y)
    }

    pub fn on_key(&self, hwnd: HWND, vk: u32) {
        let ctrl = unsafe { GetKeyState(VK_CONTROL) } < 0;
        let (page, n) = {
            let ui = self.ui.borrow();
            (ui.page, ui.rows.len())
        };
        if ctrl && vk == 'F' as u32 && self.ui.borrow().page_has_search() {
            unsafe { SetFocus(self.search.handle.hwnd().unwrap_or(hwnd)) };
            return;
        }
        if !self.ui.borrow().has_table() || n == 0 {
            return;
        }
        let cur = {
            let ui = self.ui.borrow();
            ui.sel.as_ref().and_then(|k| ui.rows.iter().position(|r| &r.key == k))
        };
        let step = ((self.ui.borrow().lay.as_ref().map_or(10, |l| l.rows_area.h()) as f64 / (ROW_H * self.scale).round()) as usize).max(1);
        let target = match vk as i32 {
            VK_DOWN => Some(cur.map_or(0, |c| (c + 1).min(n - 1))),
            VK_UP => Some(cur.map_or(0, |c| c.saturating_sub(1))),
            VK_NEXT => Some(cur.map_or(0, |c| (c + step).min(n - 1))),
            VK_PRIOR => Some(cur.map_or(0, |c| c.saturating_sub(step))),
            VK_HOME => Some(0),
            VK_END => Some(n - 1),
            VK_RIGHT | VK_LEFT => {
                let key = self.ui.borrow().sel.clone();
                if let Some(k) = key {
                    let want_open = vk as i32 == VK_RIGHT;
                    let open = self.ui.borrow().expanded.contains(&k);
                    if want_open != open && matches!(page, Page::Processes | Page::Users) {
                        self.toggle_expand(&k);
                    }
                }
                None
            }
            VK_DELETE => {
                self.do_act(Act::EndTask);
                None
            }
            VK_F5 => {
                self.tick();
                None
            }
            _ => None,
        };
        if let Some(mut t) = target {
            let mut ui = self.ui.borrow_mut();
            // un en-tête de groupe n'est pas sélectionnable : on passe à la ligne voisine dans le sens du déplacement
            if ui.rows[t].aux == "section" {
                let up = cur.is_some_and(|c| t < c);
                let ok = |k: &usize| ui.rows[*k].aux != "section";
                let found = if up { (0..t).rev().find(ok).or_else(|| (t..n).find(ok)) } else { (t..n).find(ok).or_else(|| (0..t).rev().find(ok)) };
                match found {
                    Some(k) => t = k,
                    None => return,
                }
            }
            ui.sel = Some(ui.rows[t].key.clone());
            // garde la ligne sélectionnée visible
            if let Some(lay) = ui.lay.clone() {
                let rh = (ROW_H * self.scale).round();
                let (top, bot) = (t as f64 * rh, (t as f64 + 1.0) * rh);
                if top < ui.scroll {
                    ui.scroll = top;
                } else if bot > ui.scroll + lay.rows_area.h() as f64 {
                    ui.scroll = bot - lay.rows_area.h() as f64;
                }
            }
        }
        self.invalidate();
    }
}
