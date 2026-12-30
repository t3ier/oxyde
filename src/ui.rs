//! La fenêtre d'Oxyde, à la charte (docs/CHARTE.md § 4) : barre d'application sombre, menu latéral de 216 px (Accueil, un lien
//! par module dans l'ordre alphabétique, « Réglages » épinglé en bas), une page à la fois. Les réglages d'un module sont dans
//! la page du module (`pages.rs`) ; les composants sont ceux de `widgets.rs`.
use oxyde_common::guard::LockExt;
use crate::pages::module_cards;
use crate::widgets::*;
use crate::*;
use oxyde_common::design::{self, FILE_TEXT, BODY, CAPTION, CAPTION_STRONG, H_BUTTON, H_CONTROL, H_ROW_S, BODY_LARGE, HEADING, SWITCH_W, R_CARD, R_CONTROL, R_WINDOW, SECTION, TITLE, W_SIDEBAR_APP, icon};
use oxyde_common::style::ThemeMode;
use progress::{ModRec, St, StepRec};
use std::{cell::RefCell, rc::Rc};

pub(crate) use crate::widgets::wide;
#[path = "debloat_ui.rs"]
pub(crate) mod debloat_ui;
#[path = "nettoyage_ui.rs"]
pub(crate) mod nettoyage_ui;
#[path = "restauration_ui.rs"]
pub(crate) mod restauration_ui;
#[path = "update_ui.rs"]
pub(crate) mod update_ui;

// ---------- géométrie, en px logiques ----------

pub(crate) const WIN_W: f32 = 960.0;
pub(crate) const MIN_W: f32 = 820.0;
pub(crate) const MIN_H: f32 = 560.0;
pub(crate) const WIN_H: f32 = 748.0; // l'accueil (4 lignes de cartes à 2 lignes de texte) tient sans défilement
const BAR_H: f32 = oxyde_common::frame::H_CAPTION as f32; // la rangée du haut : nom d'Oxyde à gauche, boutons de Windows à droite
const SIDE_W: f32 = W_SIDEBAR_APP as f32;
const PAD: f32 = 20.0; // marge de page (ESP-20)
const BTN_H: f32 = H_BUTTON as f32;

pub(crate) const WM_DB: u32 = WM_APP + 2; // un travail du débloat est fini : redessiner
const WM_UPDATE: u32 = WM_APP + 5; // une version plus récente est publiée : la proposer
const WM_SETUP: u32 = WM_APP + 3; // l'installation de l'écran d'accueil est finie (wparam 1 = réussie)
pub(crate) const STARTING: usize = usize::MAX - 1; // JOB avant que apply() prenne sa première étape
const TIMER_MS: u32 = 16; // redessin des barres de progression (60 images/s : une barre à 12 images/s saccade)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Page {
    Home,
    Module(usize),
    Settings,
    Restore,
    Working,
    Done,
    Setup,
}

thread_local! {
    static PAGE: Cell<Page> = const { Cell::new(Page::Home) };
    static REMOVING_ALL: Cell<bool> = const { Cell::new(false) }; // le travail est « supprimer Oxyde »
    static OFFER: Cell<Offer> = const { Cell::new(Offer::Install) }; // le bouton de l'écran d'installation
    static OLD_VERSION: RefCell<String> = const { RefCell::new(String::new()) }; // la version installée, en cas de mise à jour
    static THEME: Cell<ThemeMode> = const { Cell::new(ThemeMode::System) };
    static HWND_MAIN: Cell<isize> = const { Cell::new(0) };
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static CLIENT_H: Cell<f32> = const { Cell::new(WIN_H) }; // la hauteur logique de la zone cliente au dernier dessin
    static SCROLL: Cell<f32> = const { Cell::new(0.0) }; // défilement de la page
    static SMAX: Cell<f32> = const { Cell::new(0.0) };
    static SBDRAG: Cell<bool> = const { Cell::new(false) }; // le curseur de défilement est tenu
    static JSCROLL: Cell<f32> = const { Cell::new(0.0) }; // défilement du journal (progression et résultat)
    static JMAX: Cell<f32> = const { Cell::new(0.0) };
    static JFAIL: Cell<bool> = const { Cell::new(false) }; // le résultat s'ouvre sur le premier module en échec
    static DSCROLL: Cell<f32> = const { Cell::new(0.0) }; // défilement de la boîte de confirmation
    static DMAX: Cell<f32> = const { Cell::new(0.0) };
    static DH: Cell<f32> = const { Cell::new(520.0) }; // hauteur de la boîte : son contenu
    static HITS: RefCell<Vec<Hit>> = const { RefCell::new(Vec::new()) };
    static MODAL: Cell<Option<usize>> = const { Cell::new(None) };
    static HOVER: Cell<Option<usize>> = const { Cell::new(None) };
    static FOCUS: Cell<Option<usize>> = const { Cell::new(None) };
    static KEYS: Cell<bool> = const { Cell::new(false) }; // la dernière entrée était une touche : l'anneau de focus se voit
    static MOUSE: Cell<(f32, f32)> = const { Cell::new((-1.0, -1.0)) };
    static DOWN: Cell<Option<usize>> = const { Cell::new(None) };
}

/// Aperçu (OXYDE_PREVIEW_APP) : le mode application avec des données simulées. Rien dans la fenêtre n'agit.
pub(crate) static PREVIEW: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub(crate) fn set_hwnd(h: HWND) {
    HWND_MAIN.set(h as isize);
    SCALE.set(scale());
}
pub(crate) fn main_hwnd() -> HWND {
    HWND_MAIN.get() as HWND
}
pub(crate) fn invalidate() {
    unsafe { InvalidateRect(main_hwnd(), null(), 0) };
}

/// Un réglage a changé : les pages relisent leurs fichiers en se redessinant.
pub(crate) fn changed() {
    invalidate();
}

/// La première page : l'écran d'installation hors de Program Files, l'accueil dans.
pub(crate) fn set_mode(m: Mode, offer: (Offer, Option<String>)) {
    PAGE.set(if m == Mode::Setup { Page::Setup } else { Page::Home });
    OFFER.set(offer.0);
    OLD_VERSION.set(offer.1.unwrap_or_default());
    THEME.set(oxyde_common::style::theme_mode());
}

/// `--page accueil|reglages|<module>` : l'application s'ouvre sur cette page (l'écran d'installation l'ignore).
pub(crate) fn set_start_page(p: StartPage) {
    if PAGE.get() == Page::Setup {
        return;
    }
    PAGE.set(match p {
        StartPage::Home => Page::Home,
        StartPage::Settings => Page::Settings,
        StartPage::Module(slug) => PLUGINS.iter().position(|x| x.slug == slug).map_or(Page::Home, Page::Module),
    });
}

/// Les modules avec un interrupteur.
pub(crate) fn rows() -> impl Iterator<Item = usize> {
    (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some())
}

/// Les modules du menu : l'ordre alphabétique des noms affichés.
fn menu() -> Vec<usize> {
    let all: Vec<usize> = rows().collect();
    let labels: Vec<&str> = all.iter().map(|&i| PLUGINS[i].label).collect();
    alphabetical(&labels).into_iter().map(|k| all[k]).collect()
}

/// Ce qu'un clic ferait maintenant : (à désactiver, à activer), d'après l'état voulu (SELECTED) et l'état réel.
pub(crate) fn diff() -> (Vec<usize>, Vec<usize>) {
    plan(&rows().collect::<Vec<_>>(), |i| INSTALLED[i].load(Relaxed), |i| SELECTED[i].load(Relaxed))
}

/// L'état voulu part de l'état réel ; un clic ne change que ce qu'il vise.
fn sync_selection() {
    for i in rows() {
        SELECTED[i].store(INSTALLED[i].load(Relaxed), Relaxed);
    }
}

/// Pixels par px logique : le DPI de l'écran, réduit pour que la fenêtre tienne dans la zone de travail.
pub(crate) fn scale() -> f32 {
    unsafe {
        let mut s = oxyde_common::dpi::system_scale();
        let mut wa: RECT = zeroed();
        if SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut wa as *mut _ as *mut _, 0) != 0 {
            let frame = GetSystemMetrics(SM_CYCAPTION) + 2 * GetSystemMetrics(SM_CYFIXEDFRAME) + 8;
            s = s.min(((wa.bottom - wa.top - frame) as f32 / WIN_H).max(0.5));
        }
        s
    }
}

/// Barre de titre à la charte (`design::theme_window`), sans le titre ni l'icône que DWM y dessine : la barre d'application
/// qui suit porte déjà le logo et le nom (PRI-2). Le titre de la fenêtre reste pour la barre des tâches.
pub(crate) unsafe fn theme_window(hwnd: HWND) {
    use windows_sys::Win32::UI::Controls::{SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON};
    design::theme_window(hwnd);
    let o = WTA_OPTIONS { dwFlags: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON, dwMask: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON };
    SetWindowThemeAttribute(hwnd, WTA_NONCLIENT, &o as *const _ as *const _, size_of::<WTA_OPTIONS>() as u32);
}

fn go(p: Page) {
    PAGE.set(p);
    SCROLL.set(0.0);
    HOVER.set(None);
    FOCUS.set(None);
    MSG.lock_safe().0.clear();
    scan_page();
    invalidate();
}

/// Lit l'état du PC que la page ouverte affiche (rien si elle n'en a pas besoin).
pub(crate) fn scan_page() {
    if PREVIEW.load(Relaxed) || BUSY.load(Relaxed) {
        return;
    }
    let h = main_hwnd();
    // SAFETY: appelé sur le fil de la fenêtre principale.
    unsafe {
        match PAGE.get() {
            Page::Module(i) if INSTALLED[i].load(Relaxed) => match PLUGINS[i].name {
                "debloat" | "acceleration" => debloat_ui::scan(h),
                "rust-cleanup" => nettoyage_ui::scan(h, "Analyse du PC en cours…"),
                _ => {}
            },
            Page::Restore => restauration_ui::scan(h),
            _ => {}
        }
    }
}
fn go_act(p: Page) -> Act {
    Rc::new(move |_| go(p))
}

mod chrome;
pub(crate) use chrome::*;
mod screens;
pub(crate) use screens::*;
mod journal;
use journal::*;
mod dialog;
pub(crate) use dialog::*;
mod jobs;
pub(crate) use jobs::*;
mod keys;
mod input;
use keys::{Key, key_action};
pub(crate) use input::*;
mod preview;
pub(crate) use preview::*;
pub(crate) mod tray;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_install_bar_catches_up_smoothly_and_never_goes_back() {
        let mut shown = 0.0;
        let mut last = 0.0;
        for _ in 0..600 {
            shown = ease_fraction(shown, 0.6);
            assert!(shown >= last && shown <= 0.6);
            assert!(shown - last < 0.08, "pas d'à-coup");
            last = shown;
        }
        assert!((shown - 0.6).abs() < 1e-4);
        assert_eq!(ease_fraction(0.5, 0.2), 0.5);
    }

    fn all_modules() -> Vec<usize> {
        (0..PLUGINS.len()).filter(|&i| PLUGINS[i].actions.is_some()).collect()
    }
    fn centre(b: Box4) -> (f32, f32) {
        ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0)
    }
    fn page_at(rows: &[(Page, Box4)], x: f32, y: f32) -> Option<Page> {
        rows.iter().find(|(_, b)| contains(*b, x, y)).map(|(p, _)| *p)
    }

    #[test]
    fn nav_rows_are_inside_the_sidebar_and_disjoint() {
        let mods = all_modules();
        let rows = nav_layout(WIN_H, &mods);
        assert_eq!(rows.len(), mods.len() + 3);
        for (k, (_, b)) in rows.iter().enumerate() {
            assert!(b[0] >= 0.0 && b[2] <= SIDE_W && b[1] >= BAR_H && b[3] <= WIN_H, "{b:?}");
            for (_, c) in &rows[k + 1..] {
                assert!(b[3] <= c[1] || c[3] <= b[1], "{b:?} chevauche {c:?}");
            }
        }
    }

    #[test]
    fn every_nav_row_hits_its_page() {
        let mods = all_modules();
        for h in [WIN_H, 560.0, 900.0] {
            let rows = nav_layout(h, &mods);
            for (p, b) in &rows {
                for (x, y) in [centre(*b), (b[0], b[1]), (b[2] - 0.5, b[3] - 0.5)] {
                    assert_eq!(page_at(&rows, x, y), Some(*p));
                }
            }
        }
    }

    /// Les zones du menu se rognent à la colonne du menu : rognées à la zone des pages (x >= SIDE_W), elles seraient vides.
    #[test]
    fn sidebar_hits_survive_the_page_viewport() {
        let mods = all_modules();
        let rows = nav_layout(WIN_H, &mods);
        let ui = Ui::new(null_mut(), null_mut(), 1.0);
        let page_vp = [SIDE_W, BAR_H, WIN_W, WIN_H];
        // rognage à la zone des pages : chaque ligne est vide
        let mut f = Frame::new(&ui, None, None, false, page_vp);
        f.add(rows[0].1, 4.0, go_act(Page::Home));
        assert_eq!(f.hits[0].r, [0.0; 4]);
        // rognage à la colonne du menu
        let mut f = Frame::new(&ui, None, None, false, [0.0, BAR_H, SIDE_W, WIN_H]);
        for (p, b) in &rows {
            f.add(*b, 4.0, go_act(*p));
        }
        for (k, (_, b)) in rows.iter().enumerate() {
            let (x, y) = centre(*b);
            let found = f.hits.iter().position(|h| contains(h.r, x, y));
            assert_eq!(found, Some(k));
        }
    }

    #[test]
    fn script_parsing() {
        let v = parse_script("5,6", "20,100;30,40", "tab,enter,bidon", "-2,1");
        assert_eq!(v, vec![Step::Move(5.0, 6.0), Step::Click(20.0, 100.0), Step::Click(30.0, 40.0), Step::Key(VK_TAB), Step::Key(VK_RETURN), Step::Wheel(-2), Step::Wheel(1)]);
    }
}
