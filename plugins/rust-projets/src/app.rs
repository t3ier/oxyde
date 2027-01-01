//! L'état du programme et la fenêtre : mise en page, champs de saisie, dessin.
use crate::{canvas::{self, Canvas}, model::{Data, Day}, note::Editor, scene::*, status::Mark, store::{self, Settings}, system, views, web};
use oxyde_common::{design::{self, gab::*}, guard::ResultExt, style, ui_post, wstr::wide};
use std::{cell::RefCell, collections::{HashMap, HashSet}, path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{Controls::SetWindowTheme, HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::{GetFocus, SetFocus}, WindowsAndMessaging::*},
};

pub const WM_PIECES: u32 = WM_APP + 4;
pub const WM_ICON: u32 = WM_APP + 5;
pub const WM_SAVE_FAILED: u32 = WM_APP + 6;
pub const WM_BACKUP: u32 = WM_APP + 7;
pub const WM_BLUR: u32 = WM_APP + 8;
pub const WM_FIELD_LEFT: u32 = WM_APP + 9;
pub const T_TICK: usize = 1;
pub const T_NOTE: usize = 2;
pub const T_TOAST: usize = 3;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum View {
    List,
    Tasks,
    Reminders,
    Home,
    Trash,
    Project(u64),
}

/// La saisie ouverte dans l'écran (une seule à la fois).
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Form {
    NewTask,
    NewCheck,
    NewProject,
    Rename,
    Link(Option<u64>),
    Check(u64),
    Task(u64),
    Reminder(Option<u64>),
    /// Le même, hors de tout projet.
    OwnReminder(Option<u64>),
}

pub struct App {
    pub hwnd: HWND,
    pub dir: PathBuf,
    /// Aperçu pour les captures : données inventées, ni icône, ni notification, ni réseau.
    pub preview: bool,
    pub data: Data,
    pub settings: Settings,
    pub view: View,
    /// La page d'où la fiche a été ouverte : « retour » y ramène.
    pub origin: View,
    /// Le menu de gauche est ouvert.
    pub menu: bool,
    pub form: Option<Form>,
    pub query: String,
    /// Les groupes repliés, page par page.
    pub collapsed: HashSet<(Page, Mark)>,
    pub scroll: i32,
    pub toast: Option<crate::toast::Toast>,
    pub today: Day,
    pub month: Day,
    pub picked: Option<Day>,
    pub scene: Scene,
    pub fields: HashMap<&'static str, HWND>,
    /// Le champ à prendre le clavier après la prochaine mise en page.
    pub want_focus: Option<&'static str>,
    pub editor: Option<Editor>,
    /// La note montrée dans la fiche du projet ouvert.
    pub note: Option<u64>,
    /// Les sections de la fiche repliées (toutes dépliées au départ).
    pub folded: HashSet<&'static str>,
    pub note_dirty: bool,
    pub hover: Option<usize>,
    pub focus: Option<usize>,
    /// Bouton enfoncé : élément et point de départ.
    pub press: Option<(usize, i32, i32)>,
    pub dragging: bool,
    /// Pendant un glisser : la hauteur de la souris.
    pub drag_y: i32,
    /// Projet à ouvrir au clic sur la dernière notification.
    pub notified: Option<u64>,
    pub tried_icons: HashSet<PathBuf>,
    pub backup_day: String,
    pub backup_running: bool,
    /// Un échec d'enregistrement n'est annoncé qu'une fois tant qu'il dure.
    pub save_failed: bool,
    /// Quand un clic ailleurs a fermé la fenêtre : le clic sur l'icône qui l'a provoqué ne la rouvre pas.
    pub blurred: Option<std::time::Instant>,
}

/// Le projet ouvert.
pub fn current(a: &App) -> Option<u64> {
    match a.view {
        View::Project(id) => Some(id),
        _ => None,
    }
}

thread_local! {
    static APP: RefCell<Option<App>> = const { RefCell::new(None) };
}

pub fn install(app: App) {
    APP.set(Some(app));
}

/// Accès à l'état ; `None` pendant qu'il est déjà emprunté (message reçu au milieu d'un autre traitement). Jamais de menu ni de
/// boîte de dialogue à l'intérieur : leur boucle de messages a besoin de l'état.
pub fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

pub fn window_text(h: HWND) -> String {
    // SAFETY: le tampon a la longueur annoncée plus le zéro final.
    unsafe {
        let n = GetWindowTextLengthW(h);
        let mut b = vec![0u16; n as usize + 1];
        let got = GetWindowTextW(h, b.as_mut_ptr(), b.len() as i32);
        String::from_utf16_lossy(&b[..got as usize])
    }
}

impl App {
    pub fn dpi(&self) -> i32 {
        // SAFETY: fenêtre du fil.
        match unsafe { GetDpiForWindow(self.hwnd) } {
            0 => 96,
            d => d as i32,
        }
    }

    pub fn sc(&self, v: i32) -> i32 {
        v * self.dpi() / 96
    }

    pub fn client(&self) -> RECT {
        // SAFETY: `r` est rempli par l'appel.
        unsafe {
            let mut r = std::mem::zeroed();
            GetClientRect(self.hwnd, &mut r);
            r
        }
    }

    pub fn header(&self) -> i32 {
        self.sc(views::header_height(&self.view))
    }

    pub fn save(&mut self) {
        if self.preview {
            return;
        }
        self.badge();
        match store::save(&self.dir, &self.data) {
            Ok(()) => self.save_failed = false,
            Err(e) => {
                oxyde_common::guard::crash_log("projets", &format!("enregistrement des projets : {e}"));
                // l'alerte attend que l'état soit relâché
                if !std::mem::replace(&mut self.save_failed, true) {
                    ui_post::post_lp(self.hwnd, WM_SAVE_FAILED, e.to_string());
                }
            }
        }
    }

    /// La pastille de l'icône : quelque chose attend pour aujourd'hui.
    pub fn badge(&self) {
        if !self.preview {
            let (today, time) = system::now();
            system::tray_badge(self.hwnd, crate::agenda::waiting(&self.data, today, &time));
        }
    }

    pub fn field_text(&self, key: &str) -> String {
        self.fields.get(key).map_or_else(String::new, |h| window_text(*h))
    }

    pub fn set_field(&self, key: &str, text: &str) {
        if let Some(h) = self.fields.get(key) {
            // SAFETY: champ enfant vivant.
            unsafe { SetWindowTextW(*h, wide(text).as_ptr()) };
        }
    }

    pub fn close_fields(&mut self) {
        for (_, h) in self.fields.drain() {
            // SAFETY: champ enfant créé par `sync`.
            unsafe { DestroyWindow(h) };
        }
    }

    /// Change d'écran : la note en cours est enregistrée, les champs et la saisie disparaissent.
    pub fn go(&mut self, view: View) {
        self.flush_note();
        crate::actions::save_date(self);
        self.drop_empty_notes();
        self.close_fields();
        self.editor = None;
        if matches!(view, View::Project(_)) {
            self.toast = None;
            // une fiche s'ouvre toujours entièrement dépliée
            if view != self.view {
                self.folded.clear();
            }
        } else if view != current(self).map_or(self.view, |_| self.origin) {
            // une recherche ne suit pas d'une page à l'autre ; elle est gardée au retour d'une fiche
            self.query.clear();
        }
        if matches!(view, View::Project(_)) && !matches!(self.view, View::Project(_)) {
            self.origin = self.view;
        }
        self.menu = false;
        self.view = view;
        self.form = None;
        self.scroll = 0;
        self.focus = None;
        self.hover = None;
        self.note = current(self).and_then(|id| self.data.project(id)?.notes.first().map(|n| n.id));
        if matches!(view, View::List | View::Tasks | View::Reminders | View::Home) {
            self.want_focus = Some("search");
        }
        self.relayout();
        if let View::Project(p) = view {
            self.refresh_icons(p);
        }
    }

    /// Montre une autre note de la fiche et lui donne le clavier.
    pub fn show_note(&mut self, note: Option<u64>) {
        self.editor = None;
        self.note = note;
        self.relayout();
        if let Some(e) = &self.editor {
            // SAFETY: fenêtre enfant vivante.
            unsafe { SetFocus(e.hwnd) };
        }
    }

    /// En quittant une fiche : les notes restées vides ne sont pas gardées.
    fn drop_empty_notes(&mut self) {
        let Some(p) = current(self).and_then(|id| self.data.project_mut(id)) else { return };
        let before = p.notes.len();
        p.notes.retain(|n| !n.text.trim().is_empty() || !n.title.trim().is_empty());
        if p.notes.len() != before {
            self.save();
        }
    }

    /// Crée, place ou retire l'éditeur selon la page.
    fn sync_editor(&mut self) {
        if self.scene.editor.is_none() {
            self.editor = None;
            return;
        }
        if self.editor.is_none() {
            let rtf = current(self).and_then(|id| self.data.project(id)?.notes.iter().find(|n| Some(n.id) == self.note)).map_or(String::new(), |n| n.rtf.clone());
            self.editor = Editor::new(self.hwnd, &rtf);
        }
        self.place_editor();
    }

    pub fn open_form(&mut self, form: Option<Form>, focus: Option<&'static str>) {
        self.close_fields();
        self.form = form;
        self.want_focus = focus;
        self.relayout();
    }

    /// Le champ d'une nouvelle tâche, quitté sans rien y écrire, disparaît.
    pub fn drop_empty_field(&mut self) {
        let key = match self.form {
            Some(Form::NewTask) => "task",
            Some(Form::NewCheck) => "check",
            _ => return,
        };
        if self.field_text(key).trim().is_empty() {
            self.open_form(None, None);
        }
    }

    /// Un champ a perdu le clavier. Pendant un clic, c'est le relâchement qui conclut : la page ne doit pas bouger sous la souris.
    /// Le clavier parti dans une autre fenêtre (pour y copier un texte) ne ferme rien.
    pub fn field_left(&mut self) {
        // SAFETY: simple lecture du focus du fil.
        let now = unsafe { GetFocus() };
        if self.press.is_none() && !now.is_null() && !self.fields.iter().any(|(k, h)| matches!(*k, "task" | "check") && *h == now) {
            self.drop_empty_field();
        }
        if self.press.is_none() && !now.is_null() && self.fields.get("date") != Some(&now) {
            self.leave_date();
        }
    }

    /// La date de l'état, quittée sans Entrée, est enregistrée elle aussi.
    pub fn leave_date(&mut self) {
        if crate::actions::save_date(self) == Some(true) {
            let date = current(self).and_then(|id| Day::parse_iso(&self.data.project(id)?.date));
            self.set_field("date", &date.map_or_else(String::new, Day::fr));
            self.relayout();
        }
    }

    /// Le programme ou la session se ferme : dernière occasion d'écrire.
    pub fn finish(&mut self) {
        self.flush_note();
        crate::actions::save_date(self);
        if self.save_failed {
            self.save();
        }
    }

    pub fn relayout(&mut self) {
        // les éléments changent : l'indice survolé et l'infobulle ne valent plus
        self.hover = None;
        let width = self.client().right;
        self.scene = views::build(self, self.dpi(), width);
        let max = (self.scene.height - self.client().bottom).max(0);
        self.scroll = self.scroll.clamp(0, max);
        self.sync_fields();
        self.sync_editor();
        if let Some(key) = self.want_focus.take()
            && let Some(h) = self.fields.get(key).copied()
        {
            self.reveal_field(key);
            // SAFETY: champ enfant vivant.
            unsafe { SetFocus(h) };
        }
        self.repaint();
    }

    /// Montre l'infobulle de l'élément survolé, ou la retire.
    fn sync_tip(&self) {
        let found = self.hover.filter(|_| !self.dragging).and_then(|n| self.scene.items.get(n)).and_then(|i| {
            let (_, text) = self.scene.tips.iter().find(|(act, _)| Some(act) == i.act.as_ref())?;
            Some((self.on_screen(i), text))
        });
        let Some((mut r, text)) = found else { return crate::tip::hide() };
        let mut pt = POINT { x: r.left, y: r.top };
        // SAFETY: fenêtre du fil ; `pt` est converti sur place.
        unsafe { ClientToScreen(self.hwnd, &mut pt) };
        r = RECT { left: pt.x, top: pt.y, right: pt.x + (r.right - r.left), bottom: pt.y + (r.bottom - r.top) };
        crate::tip::show(self.hwnd, r, text, self.dpi());
    }

    pub fn repaint(&self) {
        self.sync_tip();
        // SAFETY: fenêtre du fil.
        unsafe { InvalidateRect(self.hwnd, null(), 0) };
    }

    fn reveal_field(&mut self, key: &str) {
        let Some(f) = self.scene.fields.iter().find(|f| f.key == key && f.scroll) else { return };
        let (bottom, view, header) = (f.r.bottom, self.client().bottom, self.header());
        // un formulaire à plusieurs champs monte en haut, pour montrer aussi ses boutons
        let tall = matches!(key, "rem_text" | "link_name");
        let wanted = if tall { f.outer.top - header - self.sc(G48) } else { bottom + self.sc(G60 + if self.toast.is_some() { crate::toast::SPACE } else { 0 }) - view };
        if wanted > self.scroll {
            self.scroll = wanted.min((self.scene.height - view).max(0));
            self.sync_fields();
            self.place_editor();
        }
    }

    fn sync_fields(&mut self) {
        let wanted: HashSet<&str> = self.scene.fields.iter().map(|f| f.key).collect();
        self.fields.retain(|k, h| {
            let keep = wanted.contains(k);
            if !keep {
                // SAFETY: champ enfant créé ici.
                unsafe { DestroyWindow(*h) };
            }
            keep
        });
        let font = canvas::font(self.sc(design::BODY.px), design::BODY.weight, false);
        let header = self.header();
        let toast = self.toast_rect();
        for f in &self.scene.fields {
            let h = *self.fields.entry(f.key).or_insert_with(|| {
                // SAFETY: les chaînes vivent pendant les appels ; le champ appartient à la fenêtre.
                unsafe {
                    let h = CreateWindowExW(0, wide("EDIT").as_ptr(), wide(&f.initial).as_ptr(), WS_CHILD | ES_AUTOHSCROLL as u32, 0, 0, 0, 0, self.hwnd, null_mut(), GetModuleHandleW(null()), null());
                    SendMessageW(h, WM_SETFONT, font as usize, 0);
                    // en sombre : un fond et une indication lisibles
                    if !style::style().light() {
                        SetWindowTheme(h, wide("DarkMode_CFD").as_ptr(), null());
                    }
                    crate::hint::set(h, f.hint);
                    h
                }
            });
            let y = f.r.top - if f.scroll { self.scroll } else { 0 };
            // un champ est une fenêtre : il passerait par-dessus le bandeau
            let covered = toast.is_some_and(|t| y + f.r.bottom - f.r.top > t.top);
            let show = !self.menu && (!f.scroll || (y >= header && !covered));
            // SAFETY: champ enfant vivant.
            unsafe {
                SetWindowPos(h, null_mut(), f.r.left, y, f.r.right - f.r.left, f.r.bottom - f.r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                ShowWindow(h, if show { SW_SHOWNA } else { SW_HIDE });
            }
        }
    }

    /// Après un changement d'échelle : les champs et l'éditeur reprennent une police à la bonne taille.
    pub fn rescale(&mut self) {
        let font = canvas::font(self.sc(design::BODY.px), design::BODY.weight, false);
        for h in self.fields.values() {
            // SAFETY: champ enfant vivant.
            unsafe { SendMessageW(*h, WM_SETFONT, font as usize, 1) };
        }
        if let Some(e) = &self.editor {
            e.theme();
        }
        self.relayout();
        self.place_editor();
    }

    pub fn place_editor(&self) {
        if let (Some(e), Some(r)) = (&self.editor, self.scene.editor) {
            let r = RECT { top: r.top - self.scroll, bottom: r.bottom - self.scroll, ..r };
            // la part passée sous la rangée du haut est rognée
            e.place(r, self.header() - r.top);
            if self.menu {
                // SAFETY: fenêtre enfant vivante.
                unsafe { ShowWindow(e.hwnd, SW_HIDE) };
            }
        }
    }

    pub fn note_changed(&mut self) {
        self.note_dirty = true;
        // SAFETY: minuterie de la fenêtre.
        unsafe { SetTimer(self.hwnd, T_NOTE, 400, None) };
    }

    pub fn flush_note(&mut self) {
        if !std::mem::take(&mut self.note_dirty) {
            return;
        }
        let (Some(id), Some((rtf, text))) = (current(self), self.editor.as_ref().map(|e| (e.rtf(), e.text()))) else { return };
        // la première frappe dans une fiche sans note en crée une
        if self.note.is_none() && !text.trim().is_empty() {
            let new = self.data.new_id();
            if let Some(p) = self.data.project_mut(id) {
                p.notes.push(crate::model::Note { id: new, ..Default::default() });
                self.note = Some(new);
            }
        }
        let note = self.note;
        if let Some(n) = self.data.project_mut(id).and_then(|p| p.notes.iter_mut().find(|n| Some(n.id) == note)) {
            (n.rtf, n.text) = (rtf, text);
            self.save();
        }
    }

    pub fn refresh_icons(&mut self, project: u64) {
        if self.preview {
            return;
        }
        let urls: Vec<String> = self.data.project(project).map_or(vec![], |p| p.links.iter().map(|l| l.url.clone()).collect());
        for url in urls {
            let path = web::icon_path(&self.dir, &url);
            if !web::is_stale(&path) || !self.tried_icons.insert(path) {
                continue;
            }
            let (dir, hwnd) = (self.dir.clone(), self.hwnd as isize);
            oxyde_common::guard::spawn("projets", "icone", move || {
                if let Some(tmp) = web::fetch(&dir, &url) {
                    ui_post::post_lp(hwnd as HWND, WM_ICON, tmp);
                }
            })
            .log_err("projets", "fil d'icône");
        }
    }

    pub fn attach(&mut self, project: u64, files: Vec<PathBuf>, remove_after: bool) {
        let (dir, hwnd) = (self.dir.clone(), self.hwnd as isize);
        oxyde_common::guard::spawn("projets", "pieces", move || {
            let errors: Vec<String> = files.iter().filter_map(|f| store::add_piece(&dir, project, f).err()).collect();
            if remove_after {
                for f in &files {
                    let _ = std::fs::remove_file(f);
                }
            }
            ui_post::post_lp(hwnd as HWND, WM_PIECES, errors);
        })
        .log_err("projets", "fil des pièces jointes");
    }

    /// Notifie les rappels arrivés et fait la sauvegarde du jour.
    pub fn tick(&mut self) {
        let (today, time) = system::now();
        let new_day = std::mem::replace(&mut self.today, today) != today;
        if self.preview {
            return;
        }
        // le dernier enregistrement a échoué : on réessaie, sans attendre une autre modification
        if self.save_failed {
            self.save();
        }
        if crate::model::start_due(&mut self.data, today) {
            self.save();
            self.relayout();
        }
        let due = crate::model::take_due(&mut self.data, &format!("{} {time}", today.iso()));
        if !due.is_empty() {
            // une notification par rappel, chacune jusqu'à sa croix ; la bulle de la zone de notification à défaut
            for d in &due {
                if !crate::alert::show(&d.name, &d.text, d.project) {
                    self.notified = d.project;
                    if !system::notify(self.hwnd, &d.name, &d.text) {
                        crate::model::announce_again(&mut self.data, d);
                    }
                }
            }
            self.save();
            self.relayout();
        }
        if crate::model::finish_reminders(&mut self.data, &format!("{} {time}", today.iso()), system::now_ms()) {
            self.save();
            self.relayout();
        }
        self.badge();
        if new_day {
            self.relayout();
            // les icônes des sites sont revérifiées chaque jour, même sans relancer le programme
            self.tried_icons.clear();
            if let View::Project(p) = self.view {
                self.refresh_icons(p);
            }
        }
        if self.backup_day != today.iso() && !self.backup_running {
            self.backup_running = true;
            let (dir, day, hwnd) = (self.dir.clone(), today.iso(), self.hwnd as isize);
            oxyde_common::guard::spawn("projets", "sauvegarde", move || {
                let done = store::backup(&dir, &day);
                let ok = done.is_ok();
                done.log_err("projets", "sauvegarde quotidienne");
                if !ok {
                    // retentée plus tard : à chaque minuterie, toutes les pièces jointes seraient recopiées
                    std::thread::sleep(std::time::Duration::from_secs(600));
                }
                ui_post::post_lp(hwnd as HWND, WM_BACKUP, ok.then_some(day));
            })
            .log_err("projets", "fil de sauvegarde");
        }
    }

    pub fn paint(&self) {
        // SAFETY: paire BeginPaint / EndPaint ; le tampon et son bitmap sont libérés.
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let dc = BeginPaint(self.hwnd, &mut ps);
            let c = self.client();
            let mem = CreateCompatibleDC(dc);
            let bmp = CreateCompatibleBitmap(dc, c.right, c.bottom);
            let old = SelectObject(mem, bmp as _);
            self.draw(&Canvas { dc: mem, dpi: self.dpi() }, c);
            oxyde_common::frame::paint_buttons(self.hwnd, mem);
            BitBlt(dc, 0, 0, c.right, c.bottom, mem, 0, 0, SRCCOPY);
            SelectObject(mem, old);
            DeleteObject(bmp as _);
            DeleteDC(mem);
            EndPaint(self.hwnd, &ps);
        }
    }

    /// Pendant le glisser d'une tâche ou d'une case : le trait d'insertion et la ligne devant laquelle elle irait (`None` : en
    /// dernier).
    pub fn drop_target(&self) -> Option<(RECT, Option<u64>)> {
        if !self.dragging {
            return None;
        }
        let held = self.scene.items.get(self.press?.0)?.act.clone()?;
        let task = matches!(held, Act::ToggleTask(_));
        let mut last = None;
        for i in &self.scene.items {
            let id = match i.act {
                Some(Act::ToggleTask(id)) if task && self.is_active(id) => id,
                Some(Act::ToggleCheck(id)) if matches!(held, Act::ToggleCheck(_)) => id,
                _ => continue,
            };
            let r = self.on_screen(i);
            if self.drag_y < (r.top + r.bottom) / 2 {
                return Some((r, Some(id)));
            }
            last = Some(r);
        }
        last.map(|r| (RECT { top: r.bottom, ..r }, None))
    }

    /// Les tâches terminées, triées par date, ne se déplacent pas.
    pub fn is_active(&self, task: u64) -> bool {
        self.data.tasks.iter().any(|t| t.id == task && !t.done)
    }

    /// La cible au relâchement, `press` venant d'être repris.
    pub fn press_drop(&mut self, held: usize) -> Option<u64> {
        self.press = Some((held, 0, 0));
        let target = self.drop_target().and_then(|(_, before)| before);
        self.press = None;
        target
    }

    /// Le rectangle à l'écran d'un élément, défilement compris.
    pub fn on_screen(&self, i: &Item) -> RECT {
        let dy = if i.scroll { self.scroll } else { 0 };
        RECT { top: i.r.top - dy, bottom: i.r.bottom - dy, ..i.r }
    }

    fn draw(&self, g: &Canvas, c: RECT) {
        g.fill(RECT { left: -G4, top: -G4, right: c.right + G4, bottom: c.bottom + G4 }, style::pal().bg, 0, None);
        let header = self.header();
        // deux passes : le corps (rogné sous l'en-tête), puis l'en-tête
        for scroll in [true, false] {
            // SAFETY: rognage du tampon courant.
            unsafe {
                SelectClipRgn(g.dc, null_mut());
                if scroll {
                    IntersectClipRect(g.dc, 0, header, c.right, c.bottom);
                }
            }
            // le fond au survol couvre le fond de l'élément, pas le texte posé dessus
            for (n, i) in self.scene.items.iter().enumerate().filter(|(_, i)| i.scroll == scroll) {
                let r = self.on_screen(i);
                let hovered = self.scene.lit(n, self.hover);
                match &i.draw {
                    Draw::Fill { color, radius, border } => g.fill(r, if hovered { i.hover.unwrap_or(*color) } else { *color }, *radius, border.map(|b| (b, 1))),
                    Draw::Nothing if hovered => g.fill(r, i.hover.unwrap_or_else(design::fond_3), design::R_CONTROL, None),
                    Draw::Nothing => {}
                    Draw::Scrim => canvas::scrim(g.dc, r),
                    Draw::Text { s, t, color, flags } => g.text(s, r, *t, *color, *flags),
                    Draw::Glyph { g: glyph, px, color } => g.glyph(glyph, r, *px, *color),
                    Draw::Countdown(since) => {
                        g.fill(r, design::bord(), design::R_TRACK, None);
                        let done = ((r.right - r.left) as f64 * crate::toast::elapsed(*since)) as i32;
                        g.fill(RECT { right: r.left + done.max(self.sc(G4)), ..r }, design::repere(), design::R_TRACK, None);
                    }
                    Draw::Mark(mark) => crate::status::draw(g.dc, *mark, r, self.sc(design::ICON_S + G2)),
                    Draw::SiteIcon(path) => {
                        if !g.image(path, r) {
                            g.glyph(design::icon::LINK, r, design::ICON_S, design::atone());
                        }
                    }
                }
                if self.focus == Some(n) {
                    g.outline(r, design::repere(), design::R_CONTROL);
                }
            }
        }
        // SAFETY: rognage du tampon courant.
        unsafe { SelectClipRgn(g.dc, null_mut()) };
        if self.menu {
            return;
        }
        // la bordure du champ qui a le clavier
        // SAFETY: simple lecture du focus du fil.
        let focused = unsafe { GetFocus() };
        let toast = self.toast_rect();
        for f in &self.scene.fields {
            let dy = if f.scroll { self.scroll } else { 0 };
            if self.fields.get(f.key) == Some(&focused) && (!f.scroll || (f.outer.top - dy >= header && toast.is_none_or(|t| f.outer.bottom - dy <= t.top))) {
                g.outline(RECT { top: f.outer.top - dy, bottom: f.outer.bottom - dy, ..f.outer }, design::repere(), design::R_CONTROL);
            }
        }
        // la barre de défilement : un repère fin, quand la page dépasse
        let (view, content) = (c.bottom - header, self.scene.height - header);
        if content > view && view > 0 {
            let track = view - self.sc(G8);
            let thumb = (track * view / content).max(self.sc(G32));
            let top = header + self.sc(G4) + (track - thumb) * self.scroll / (content - view);
            g.fill(RECT { left: c.right - self.sc(G6), top, right: c.right - self.sc(G2), bottom: top + thumb }, design::discret(), 0, None);
        }
        // le trait d'insertion pendant qu'on déplace une tâche ou une case
        if let Some((r, _)) = self.drop_target() {
            g.fill(RECT { top: r.top - self.sc(G2) / 2, bottom: r.top + self.sc(G2), ..r }, design::principal(), 0, None);
        }
    }
}
