//! Fenêtre, thème, réglages.
use super::*;

impl App {
    pub fn apply_theme(&self) {
        // clair ou sombre, comme Windows (ou OXYDE_THEME) : un seul thème pour tous les programmes Oxyde
        let th = theme();
        self.ui.borrow_mut().th = th;
        if let Some(h) = self.win.handle.hwnd() {
            unsafe { ds::theme_window(h as _); oxyde_common::frame::extend(h as _) }; // la barre de titre Windows est remplacée par la bande du haut
        }
        unsafe {
            let old = self.edit_brush.replace(winapi::um::wingdi::CreateSolidBrush(th.panel.c()) as isize);
            if old != 0 {
                winapi::um::wingdi::DeleteObject(old as _);
            }
        }
        self.invalidate();
        if let Some(h) = self.search.handle.hwnd() {
            unsafe { InvalidateRect(h, null(), 1) };
        }
    }

    pub fn save_settings(&self) {
        let ui = self.ui.borrow();
        let mut d = self.data.borrow_mut();
        d.cfg.view = NAV.iter().position(|n| n.0 == ui.page).unwrap_or(0);
        let (sc, sd) = ui.sort_of(Page::Processes);
        d.cfg.sort = sc;
        d.cfg.desc = sd;
        d.cfg.rules = d.rules.clone();
        let (p, s) = (self.win.position(), self.win.size());
        if p.0 > -10000 && s.0 > 100 {
            d.cfg.pos = p;
            d.cfg.size = s;
        }
        store::refresh_external(&mut d.cfg);
        store::save(&d.cfg);
    }

    pub fn show_window(&self) {
        self.win.set_visible(true);
        if let Some(h) = self.win.handle.hwnd() {
            unsafe {
                ShowWindow(h, SW_RESTORE);
                oxyde_common::fg::force(h as _);
            }
        }
        // up to 5 s old from the tray: fresh numbers right away
        self.pace();
        self.last_tick.set(Instant::now());
        self.tick();
    }

    pub fn quit(&self) {
        self.save_settings();
        self.tray.set_visibility(false);
        nwg::stop_thread_dispatch();
    }
}
