//! Le dessin de la fenêtre (page, barre d'application, menu latéral, défilement).
use super::*;

pub(super) fn page_bg() -> u32 {
    oxyde_common::style::pal().bg
}

/// Vrai quand le dernier dessin dépend de la position exacte du pointeur (une infobulle qui le suit, un survol testé à la main) :
/// sinon un mouvement qui ne change pas la zone survolée ne redessine rien.
pub(crate) static MOUSE_DEPENDENT: AtomicBool = AtomicBool::new(false);

thread_local! {
    /// Le tampon de dessin, gardé d'un dessin à l'autre : le recréer (DC + bitmap de toute la fenêtre) à chaque survol coûtait cher.
    pub(super) static BACK: Cell<(HDC, HBITMAP, i32, i32)> = const { Cell::new((null_mut(), null_mut(), 0, 0)) };
}

pub(super) unsafe fn back_buffer(hdc: HDC, w: i32, h: i32) -> HDC {
    let (dc, bmp, bw, bh) = BACK.get();
    if !dc.is_null() && bw == w && bh == h {
        return dc;
    }
    if !dc.is_null() {
        DeleteDC(dc);
        DeleteObject(bmp);
    }
    let dc = CreateCompatibleDC(hdc);
    let bmp = CreateCompatibleBitmap(hdc, w, h);
    SelectObject(dc, bmp);
    BACK.set((dc, bmp, w, h));
    dc
}

pub(crate) unsafe fn paint(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    let (cw, ch) = (rc.right, rc.bottom);
    let mem = back_buffer(hdc, cw, ch);
    MOUSE_DEPENDENT.store(false, Relaxed);
    let s = SCALE.get();
    let bgb = CreateSolidBrush(page_bg());
    FillRect(mem, &rc, bgb);
    DeleteObject(bgb);
    let mut g = null_mut::<GpGraphics>();
    GdipCreateFromHDC(mem, &mut g);
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    // sans cela GDI+ décale les formes d'un demi-pixel : la première rangée du client (barre d'application) sortait à moitié couverte, un liseré clair sous la légende
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    {
        let ui = Ui::new(mem, g, s);
        let (w, h) = (cw as f32 / s, ch as f32 / s);
        CLIENT_H.set(h);
        let page = PAGE.get();
        let vp = if page == Page::Setup { [0.0, BAR_H, w, h] } else { [SIDE_W, BAR_H, w, h] };
        let mut f = Frame::new(&ui, HOVER.get(), FOCUS.get(), KEYS.get(), vp);
        f.mouse = MOUSE.get();
        let scroll = SCROLL.get();
        let (x0, x1) = (if page == Page::Setup { 0.0 } else { SIDE_W } + PAD, w - PAD);
        let top = BAR_H + PAD - scroll;
        ui.clip(vp);
        let end = match page {
            Page::Home => page_home(&mut f, x0, x1, top),
            Page::Module(i) => page_module(&mut f, i, x0, x1, top),
            Page::Settings => page_settings(&mut f, x0, x1, top),
            Page::Restore => restauration_ui::page(&mut f, x0, x1, top),
            Page::Working => page_working(&mut f, x0, x1, w, h),
            Page::Done => page_done(&mut f, x0, x1, w, h),
            Page::Setup => page_setup(&mut f, w, h),
        };
        debloat_ui::draw_tip(&f, w, h);
        nettoyage_ui::draw_tip(&f, w, h);
        ui.unclip();
        let content = end - (BAR_H - scroll) + PAD;
        let max = if matches!(page, Page::Home | Page::Module(_) | Page::Settings | Page::Restore) { (content - (h - BAR_H)).max(0.0) } else { 0.0 };
        SMAX.set(max);
        if scroll > max {
            SCROLL.set(max);
            invalidate();
        }
        if max > 0.0 {
            scrollbar(&ui, [w - 8.0, BAR_H, w, h], scroll, max);
        }
        if page != Page::Setup {
            sidebar(&mut f, h, page);
        }
        appbar(&f, w);

        // la couche du premier plan : la boîte de confirmation
        let dialog = DIALOG.with_borrow(|d| d.clone());
        if let Some(d) = dialog {
            draw_dialog(&mut f, w, h, &d);
        }

        // le focus clavier : contour orange de 2 px, jamais une autre couleur (ETA-1)
        if let (true, Some(i)) = (f.keys, f.focus)
            && let Some(hit) = f.hits.get(i).filter(|hh| hh.hand && hh.r[2] > hh.r[0]) {
                ui.ring(inflate(hit.r, 1.0), hit.rad + 1.0, design::repere(), 2.0);
            }
        MODAL.set(f.modal_from);
        let hits = std::mem::take(&mut f.hits);
        HITS.set(hits);
    }
    GdipDeleteGraphics(g);
    oxyde_common::frame::paint_buttons(hwnd, mem);
    // seule la zone à repeindre est copiée à l'écran
    let r = ps.rcPaint;
    BitBlt(hdc, r.left, r.top, r.right - r.left, r.bottom - r.top, mem, r.left, r.top, SRCCOPY);
    EndPaint(hwnd, &ps);
}

/// Vrai pendant une analyse (lecture seule) : la page affiche une barre qui avance, et on peut aller ailleurs.
pub(crate) static SCANNING: AtomicBool = AtomicBool::new(false);

/// Lance une analyse hors du fil de l'interface, sans rien verrouiller : la navigation reste libre, la page se redessine à la fin.
pub(crate) unsafe fn scan_job(hwnd: HWND, work: impl FnOnce() + Send + 'static) {
    if SCANNING.swap(true, Relaxed) {
        return;
    }
    SetTimer(hwnd, 1, TIMER_MS, None); // l'animation de la barre
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "ui#1", move || {
        work();
        SCANNING.store(false, Relaxed);
        unsafe { PostMessageW(h as HWND, WM_DB, 0, 0) };
    });
}

/// La barre d'une analyse dont on ne connaît pas la durée : un segment parcourt la piste. Renvoie le `y` dessous.
pub(crate) unsafe fn scan_bar(ui: &Ui, x0: f32, x1: f32, y: f32, label: &str) -> f32 {
    ui.text(label, [x0, y, x1, y + 22.0], BODY, design::texte(), T_L);
    let bar = [x0, y + 30.0, x1, y + 36.0];
    ui.round(bar, design::R_TRACK as f32, design::bord(), design::bord());
    let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 1400) as f32 / 1400.0;
    let (a, b) = ((-0.3 + 1.3 * t).max(0.0), (1.3 * t).min(1.0));
    let bw = bar[2] - bar[0];
    ui.round([bar[0] + bw * a, bar[1], bar[0] + bw * b, bar[3]], design::R_TRACK as f32, design::repere(), design::repere());
    y + 36.0 + 16.0
}

/// Le défilement suit la souris tenue sur la barre : le milieu du curseur sous le pointeur.
pub(super) unsafe fn sb_set(hwnd: HWND, y: f32) {
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    let vh = r.bottom as f32 / SCALE.get() - BAR_H;
    let max = SMAX.get();
    if max <= 0.0 || vh <= 0.0 {
        return;
    }
    let thumb = (vh * vh / (vh + max)).max(24.0);
    let t = ((y - BAR_H - thumb / 2.0) / (vh - thumb).max(1.0)).clamp(0.0, 1.0);
    SCROLL.set(t * max);
    InvalidateRect(hwnd, null(), 0);
}

/// La bande de la barre de défilement, au bord droit de la page.
pub(super) unsafe fn on_scrollbar(hwnd: HWND, x: f32, y: f32) -> bool {
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    SMAX.get() > 0.0 && y > BAR_H && x >= r.right as f32 / SCALE.get() - 14.0 && DIALOG.with_borrow(|d| d.is_none())
}

/// Un indicateur de défilement fin au bord droit (rien quand tout tient).
pub(super) unsafe fn scrollbar(ui: &Ui, area: Box4, sc: f32, max: f32) {
    if max <= 0.0 {
        return;
    }
    let h = area[3] - area[1];
    let thumb = (h * h / (h + max)).max(24.0);
    let y = area[1] + (h - thumb) * (sc / max);
    ui.round([area[2] - 6.0, y, area[2] - 2.0, y + thumb], 2.0, design::discret(), design::discret());
}

/// La barre d'application : 52 px, suit le thème comme la barre de l'application Fichiers ; le logo et le nom (APPNAME).
pub(super) unsafe fn appbar(f: &Frame, w: f32) {
    let ui = f.ui;
    ui.shape([0.0, 0.0, w, BAR_H], 0.0, argb(design::titre(), 255));
    ui.hair(0.0, w, BAR_H - 1.0, design::bord());
    ui.text("Oxyde", [PAD, 0.0, PAD + 200.0, BAR_H], design::APPNAME, design::sur_titre(), T_L);
}

/// Ligne du menu latéral : 32 et 12/400, comme le volet de navigation de l'application Fichiers (TYP-9).
pub(super) const NAV_H: f32 = H_CONTROL as f32;

pub(super) unsafe fn nav_row(f: &mut Frame, b: Box4, glyph: &str, label: &str, active: bool, on: Option<bool>, act: Act) {
    let ui = f.ui;
    let y = b[1];
    let hot = f.add(b, R_CONTROL as f32, act);
    f.mark_nav();
    if active {
        ui.round(b, R_CONTROL as f32, design::selected(), design::selected());
    } else if hot {
        ui.round(b, R_CONTROL as f32, design::fond_3(), design::fond_3());
    }
    let fg = if active || hot { design::texte() } else { design::texte_2() };
    ui.glyph(glyph, [b[0] + 10.0, y, b[0] + 30.0, y + NAV_H], 16, if active { design::texte() } else { design::atone() });
    ui.text(label, [b[0] + 36.0, y, b[2] - 6.0, y + NAV_H], FILE_TEXT, fg, T_L);
    if on == Some(true) {
        // module activé : un point d'état sur l'icône (le mot « Activé » est sur sa page)
        let (cx, cy) = (b[0] + 28.0, y + NAV_H / 2.0 - 7.0);
        ui.disc(cx, cy, 5.5, if active { design::selected() } else if hot { design::fond_3() } else { design::side() });
        ui.disc(cx, cy, 3.5, design::succes());
    }
}

/// Les lignes du menu latéral, de haut en bas : (page visée, rectangle en px logiques de la fenêtre). Une seule définition pour le
/// dessin et pour le clic : `h` est la hauteur logique de la zone cliente (la barre d'application est dans cette zone, pas au-dessus).
pub(super) fn nav_layout(h: f32, modules: &[usize]) -> Vec<(Page, Box4)> {
    let step = NAV_H + 2.0;
    let row = |y: f32| [8.0, y, SIDE_W - 9.0, y + NAV_H];
    let mut y = BAR_H + 12.0;
    let mut v = vec![(Page::Home, row(y))];
    y += step + 12.0 + 22.0; // puis l'intitulé « Modules »
    for &i in modules {
        v.push((Page::Module(i), row(y)));
        y += step;
    }
    v.push((Page::Restore, row(h - 12.0 - NAV_H - step)));
    v.push((Page::Settings, row(h - 12.0 - NAV_H)));
    v
}

/// Le menu latéral : fond `side()`, bordure droite `bord()` ; Accueil, un lien par module, « Points de restauration » et « Réglages » épinglés en bas.
pub(super) unsafe fn sidebar(f: &mut Frame, h: f32, page: Page) {
    let ui = f.ui;
    ui.shape([0.0, BAR_H, SIDE_W, h], 0.0, argb(design::side(), 255));
    ui.shape([SIDE_W - 1.0 / ui.s, BAR_H, SIDE_W, h], 0.0, argb(design::bord(), 255));
    let cy = BAR_H + 12.0 + NAV_H + 2.0 + 12.0;
    ui.text("Modules", [20.0, cy, SIDE_W - 12.0, cy + 20.0], CAPTION, design::atone(), T_L);
    let by = h - 12.0 - 2.0 * NAV_H - 2.0;
    ui.hair(8.0, SIDE_W - 9.0, by - 8.0, design::bord());
    // les zones du menu se rognent à la colonne du menu, pas à la zone des pages (sinon elles seraient vides : x < SIDE_W)
    let page_vp = f.vp;
    f.vp = [0.0, BAR_H, SIDE_W, h];
    for (p, b) in nav_layout(h, &menu()) {
        match p {
            Page::Home => nav_row(f, b, icon::HOME, "Accueil", page == p, None, go_act(p)),
            Page::Module(i) => nav_row(f, b, PLUGINS[i].glyph, PLUGINS[i].label, page == p, Some(INSTALLED[i].load(Relaxed)), go_act(p)),
            Page::Restore => nav_row(f, b, icon::HISTORY, "Points de restauration", page == p, None, go_act(p)),
            _ => nav_row(f, b, icon::SETTINGS, "Réglages", page == p, None, go_act(p)),
        }
    }
    f.vp = page_vp;
}

/// Le message du dernier travail (réussi ou en erreur), en bandeau en haut de la page ; renvoie le `y` dessous.
pub(super) unsafe fn msg_banner(f: &Frame, x0: f32, x1: f32, y: f32) -> f32 {
    let (m, ok) = MSG.lock_safe().clone();
    if m.is_empty() { y } else { banner(f, x0, x1, y, &m, if ok { Tone::Succes } else { Tone::Erreur }) }
}

pub(super) unsafe fn title_row(f: &Frame, x0: f32, x1: f32, y: f32, t: &str) {
    f.ui.text(t, [x0, y, x1, y + 28.0], design::TITLE, design::texte(), T_L); // titre de page : TITLE 16/600 (TYP-6), même poids visuel que Fichiers
}
