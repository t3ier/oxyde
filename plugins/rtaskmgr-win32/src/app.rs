//! Fenêtre : état de l'interface, mise en page, événements, menus et actions.
use oxyde_common::design::gab::*;
use crate::{data::*, draw::*, model::*, startup, store, sys, ui::*};
use native_windows_gui as nwg;
use oxyde_common::design::{self as ds, ESP_2, H_BUTTON, H_FIELD, SP_1, SP_2, SP_3, SP_4, SP_5, icon};
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    ptr::null,
    time::{Duration, Instant},
};
use winapi::shared::windef::{HMENU, HWND};
use winapi::um::winuser::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Btn {
    RunTask,
    More,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit {
    None,
    NavToggle,
    Nav(usize),
    Button(Btn),
    Header(usize),
    Resize(usize), // the right edge of a column header: drag to resize
    Row(usize),
    Chevron(usize),
    VBar,
    PerfItem(usize),
    CoresBtn,
}

#[derive(Clone)]
pub struct Lay {
    pub client: R,
    pub nav: R,
    pub nav_toggle: R,
    pub nav_items: Vec<R>,
    pub band: R,
    pub title: R,
    pub search: R,
    pub buttons: Vec<(R, Btn, &'static str, &'static str)>,
    pub body: R,
    pub table: R, // cadre du tableau (carte arrondie) : en-tête et lignes sont à l'intérieur
    pub header: R,
    pub rows_area: R,
    pub col_x: Vec<i32>,
    pub vbar: R,
    pub perf_list: R,
    pub perf_items: Vec<R>,
    pub perf_main: R,
    pub cores_btn: R,  // bouton « Afficher les cœurs logiques » (page CPU)
    pub cpu_block: R,  // zone des graphiques CPU (clic droit)
    pub cores_area: R, // grille des cœurs (défilement)
}

pub struct Ui {
    pub page: Page,
    pub nav_open: bool,
    pub th: Theme,
    pub rows: Vec<Row>,
    pub sel: Option<String>,
    pub expanded: HashSet<String>,
    pub sorts: HashMap<Page, (usize, bool)>,
    pub search: String,
    pub hit: Hit,
    pub mouse: (i32, i32),
    pub scroll: f64,
    pub drag: Option<(i32, f64)>,
    pub col_drag: Option<(usize, i32, f64)>, // (column, pointer x at the start, its width at the start in logical px)
    pub perf_sel: PerfKind,
    pub toast: Option<(String, Instant)>,
    pub tip: Option<(String, (i32, i32))>,
    pub lay: Option<Lay>,
    pub last_click: Option<(Instant, String)>,
    pub cores_scroll: Cell<f64>,
}

impl Ui {
    pub fn sort_of(&self, p: Page) -> (usize, bool) {
        self.sorts.get(&p).copied().unwrap_or_else(|| default_sort(p))
    }
    pub fn page_has_search(&self) -> bool {
        matches!(self.page, Page::Processes | Page::Users | Page::Details | Page::Services | Page::Startup | Page::History | Page::Rules)
    }
    pub fn has_table(&self) -> bool {
        self.page_has_search() || self.page == Page::Boost
    }
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Act {
    RunTask,
    EndTask,
    Restart,
    EndTree,
    Efficiency,
    Suspend(bool),
    Prio(u32),
    Affinity(bool),
    OpenDir,
    CopyCmd,
    RuleLower,
    RuleNotify,
    RuleDelete,
    SvcStart,
    SvcStop,
    StartEnable,
    StartDisable,
    BoostOn,
    BoostOff,
    Export,
    ToggleCores,
    ShowWindow,
    RelaunchAdmin,
    Exit,
    Toggle,
}

pub enum MI {
    Item(&'static str, Act),
    Check(&'static str, Act, bool),
    Sep,
    Sub(&'static str, Vec<MI>),
}

pub struct App {
    pub win: nwg::Window,
    pub search: nwg::TextInput,
    #[allow(dead_code, deprecated)] // owned only to stay alive: dropping it stops the 1 s refresh
    pub timer: nwg::Timer,
    pub tray: nwg::TrayNotification,
    #[allow(dead_code)] // the tray and the window keep using these handles: they must outlive them
    pub tray_icon: nwg::Icon,
    #[allow(dead_code)]
    pub icon_big: nwg::Icon,
    pub data: RefCell<Data>,
    pub ui: RefCell<Ui>,
    pub fonts: Fonts,
    pub scale: f64,
    pub edit_brush: Cell<isize>,
    pub search_rect: Cell<R>,
    pub last_tick: Cell<Instant>,
    /// Period of the system timer now running (ms): 1 s while the window is shown, 5 s hidden or minimized.
    pub pace_ms: Cell<u32>,
}

fn layout_log_path() -> Option<&'static std::ffi::OsString> {
    static P: std::sync::OnceLock<Option<std::ffi::OsString>> = std::sync::OnceLock::new();
    P.get_or_init(|| std::env::var_os("RTASKMGR_LAYOUT_LOG")).as_ref()
}

use oxyde_common::wstr::wide;

/// Les boutons de la bande du haut : seulement ce que le clic droit ne propose pas (charte : rien en double).
fn page_buttons(p: Page) -> Vec<(Btn, &'static str, &'static str)> {
    match p {
        Page::Processes | Page::Details => vec![(Btn::RunTask, "Exécuter une nouvelle tâche", icon::ADD), (Btn::More, "", icon::MORE)],
        Page::Users | Page::Services | Page::Startup | Page::Rules | Page::History => vec![(Btn::More, "", icon::MORE)],
        _ => vec![],
    }
}

mod layout;
mod input;
mod pages;
mod actions;
mod window;

/// pid et tous ses descendants (table pid -> parent). `is_child(enfant, parent)` écarte un lien devenu faux : Windows réutilise les
/// PID, un orphelin dont le parent est mort pourrait sinon apparaître sous un processus sans rapport.
pub fn descendants(parent_of: &HashMap<u32, u32>, roots: &[u32], is_child: impl Fn(u32, u32) -> bool) -> Vec<u32> {
    let mut kids: HashMap<u32, Vec<u32>> = HashMap::new();
    for (&pid, &par) in parent_of {
        kids.entry(par).or_default().push(pid);
    }
    let mut out: Vec<u32> = roots.to_vec();
    let mut seen: std::collections::HashSet<u32> = roots.iter().copied().collect();
    let mut i = 0;
    while i < out.len() {
        let cur = out[i];
        for &k in kids.get(&cur).into_iter().flatten() {
            if is_child(k, cur) && seen.insert(k) {
                out.push(k);
            }
        }
        i += 1;
    }
    out
}

fn build_menu(items: &[MI], acts: &mut Vec<Act>, glyphs: &mut Vec<(u32, &'static str)>) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        for it in items {
            match it {
                MI::Item(t, a) => {
                    acts.push(*a);
                    if !glyph_of(*a).is_empty() { glyphs.push((acts.len() as u32, glyph_of(*a))); }
                    AppendMenuW(m, MF_STRING, acts.len(), wide(t).as_ptr());
                }
                MI::Check(t, a, on) => {
                    acts.push(*a);
                    AppendMenuW(m, MF_STRING | if *on { MF_CHECKED } else { 0 }, acts.len(), wide(t).as_ptr());
                }
                MI::Sep => {
                    AppendMenuW(m, MF_SEPARATOR, 0, null());
                }
                MI::Sub(t, sub) => {
                    let h = build_menu(sub, acts, glyphs);
                    AppendMenuW(m, MF_POPUP, h as usize, wide(t).as_ptr());
                }
            }
        }
        m
    }
}

fn glyph_of(a: Act) -> &'static str {
    use oxyde_common::design::icon as ic;
    match a {
        Act::ShowWindow => ic::NEW_WINDOW,
        Act::Exit | Act::EndTask | Act::EndTree => ic::CLOSE,
        Act::RelaunchAdmin => ic::ADMIN,
        Act::RunTask => ic::PLAY,
        Act::Export => ic::DOWNLOAD,
        Act::Restart => ic::REFRESH,
        Act::Efficiency => ic::BOOST,
        Act::Suspend(true) => ic::PENDING,
        Act::Suspend(false) => ic::PLAY,
        Act::Toggle => ic::CHEVRON_DOWN,
        Act::OpenDir => ic::FOLDER_OPEN,
        Act::CopyCmd => ic::COPY,
        Act::RuleDelete => ic::DELETE,
        Act::SvcStart | Act::StartEnable | Act::BoostOn => ic::PLAY,
        Act::SvcStop | Act::StartDisable | Act::BoostOff => ic::STOP,
        Act::RuleLower | Act::RuleNotify => ic::DIAGNOSTIC,
        _ => "", // priorities, cores: the icon of their submenu
    }
}

/// The Run box straight from shell32: the shell: link needs Explorer as the shell (#354).
fn run_dialog() {
    #[link(name = "shell32", kind = "raw-dylib")]
    unsafe extern "system" {
        #[link_ordinal(61)]
        fn RunFileDlg(owner: *mut u8, icon: *mut u8, dir: *const u16, title: *const u16, prompt: *const u16, flags: u32);
    }
    use std::ptr::{null, null_mut};
    unsafe { RunFileDlg(null_mut(), null_mut(), null(), null(), null(), 0) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn descendants_collects_all_once() {
        let parents = HashMap::from([(2, 1), (3, 2), (4, 1), (9, 8)]);
        let mut got = descendants(&parents, &[1], |_, _| true);
        got.sort();
        assert_eq!(got, vec![1, 2, 3, 4]);
        assert_eq!(descendants(&parents, &[9], |_, _| true), vec![9]);
        // le PID 3 est plus ancien que son « parent » 2 : un PID réutilisé, pas un enfant
        let mut got = descendants(&parents, &[1], |k, _| k != 3);
        got.sort();
        assert_eq!(got, vec![1, 2, 4]);
    }
}
