//! Le dessin de la fenêtre (page, barre d'application, défilement).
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
        let vp = [0.0, BAR_H, w, h];
        let mut f = Frame::new(&ui, HOVER.get(), FOCUS.get(), KEYS.get(), vp);
        f.mouse = MOUSE.get();
        let scroll = SCROLL.get();
        let (x0, x1) = (PAD, w - PAD);
        let top = BAR_H + PAD - scroll;
        ui.clip(vp);
        let end = match page {
            Page::Home => page_home(&mut f, x0, x1, top),
            Page::Module(i) => page_module(&mut f, i, x0, x1, top),
            Page::Settings => page_settings(&mut f, x0, x1, top),
            Page::Working => page_working(&mut f, x0, x1, w, h),
            Page::Done => page_done(&mut f, x0, x1, w, h),
            Page::Setup => page_setup(&mut f, w, h),
        };
        debloat_ui::draw_tip(&f, w, h);
        nettoyage_ui::draw_tip(&f, w, h);
        ui.unclip();
        let content = end - (BAR_H - scroll) + PAD;
        let max = if matches!(page, Page::Home | Page::Module(_) | Page::Settings) { (content - (h - BAR_H)).max(0.0) } else { 0.0 };
        SMAX.set(max);
        if scroll > max {
            SCROLL.set(max);
            invalidate();
        }
        if max > 0.0 {
            scrollbar(&ui, [w - 8.0, BAR_H, w, h], scroll, max);
        }
        appbar(&mut f, w, page);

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

/// Une analyse a été demandée pendant une autre.
pub(crate) static MISSED: AtomicBool = AtomicBool::new(false);

/// Lance une analyse hors du fil de l'interface, sans rien verrouiller : la navigation reste libre, la page se redessine à la fin.
pub(crate) unsafe fn scan_job(hwnd: HWND, work: impl FnOnce() + Send + 'static) {
    if SCANNING.swap(true, Relaxed) {
        MISSED.store(true, Relaxed); // la page demandée sera lue à la fin de l'analyse en cours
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

/// Côté d'un bouton de la rangée du haut.
const BAR_BTN: f32 = H_CONTROL as f32;
/// Côté du logo, à gauche du titre.
const LOGO: f32 = 20.0;

/// La rangée du haut : « retour » sur une sous-page, le titre de la page, « Réglages » à gauche des boutons de Windows.
pub(super) unsafe fn appbar(f: &mut Frame, w: f32, page: Page) {
    let ui = f.ui;
    ui.shape([0.0, 0.0, w, BAR_H], 0.0, argb(design::titre(), 255));
    ui.hair(0.0, w, BAR_H - 1.0, design::bord());
    let title = match page {
        Page::Module(i) => PLUGINS[i].label,
        Page::Settings => "Réglages",
        _ => "Oxyde",
    };
    let page_vp = f.vp;
    f.vp = [0.0, 0.0, w, BAR_H];
    let mut left = PAD;
    if matches!(page, Page::Module(_) | Page::Settings) {
        bar_button(f, 8.0, icon::BACK, false, go_act(Page::Home));
        left = 8.0 + BAR_BTN + 8.0;
    }
    // les boutons de Windows sont dessinés à l'échelle réelle de l'écran, pas à celle, parfois réduite, de la page
    let right = w - oxyde_common::frame::buttons_w(main_hwnd()) as f32 / SCALE.get() - BAR_BTN;
    if matches!(page, Page::Home | Page::Module(_) | Page::Settings) {
        bar_button(f, right, icon::SETTINGS, page == Page::Settings, go_act(Page::Settings));
    }
    f.vp = page_vp;
    ui.logo(left, (BAR_H - LOGO) / 2.0, LOGO, !oxyde_common::style::style().light());
    left += LOGO + 8.0;
    ui.text(title, [left, 0.0, right - 8.0, BAR_H], BODY_STRONG, design::texte(), T_L);
}

unsafe fn bar_button(f: &mut Frame, x: f32, glyph: &str, active: bool, act: Act) {
    let b = [x, (BAR_H - BAR_BTN) / 2.0, x + BAR_BTN, (BAR_H + BAR_BTN) / 2.0];
    let hot = f.add(b, R_CONTROL as f32, act);
    f.mark_nav();
    if active {
        f.ui.round(b, R_CONTROL as f32, design::selected(), design::selected());
    } else if hot {
        f.ui.round(b, R_CONTROL as f32, design::fond_3(), design::fond_3());
    }
    f.ui.glyph(glyph, b, 16, design::texte());
}

/// Le message du dernier travail (réussi ou en erreur), en bandeau en haut de la page ; renvoie le `y` dessous.
pub(super) unsafe fn msg_banner(f: &Frame, x0: f32, x1: f32, y: f32) -> f32 {
    let (m, ok) = MSG.lock_safe().clone();
    if m.is_empty() { y } else { banner(f, x0, x1, y, &m, if ok { Tone::Succes } else { Tone::Erreur }) }
}
