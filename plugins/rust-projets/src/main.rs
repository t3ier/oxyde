//! Pilot Oxyde : un programme résident (icône à côté de l'horloge) qui ouvre, en bas à droite, les projets de
//! l'utilisateur : liens, tâches, notes, rappels et pièces jointes. Tout reste sur le poste.
//!
//!   projets.exe                   ouvre la fenêtre (démarre le programme au besoin)
//!   projets.exe --background      démarre sans fenêtre (ouverture de session)
//!   projets.exe --essai-rappel    envoie une notification d'essai, sans toucher aux projets
//!   projets.exe --import f.json   ajoute les projets d'un fichier au même format que les données (programme arrêté)
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
// les HWND sont des poignées que Windows valide lui-même (même choix que `oxyde-common`)
#![allow(clippy::not_unsafe_ptr_arg_deref)]
mod actions;
mod alert;
mod agenda;
mod app;
mod badge;
mod canvas;
mod hint;
mod input;
mod model;
mod note;
mod preview;
mod scene;
mod status;
mod store;
mod system;
mod tip;
mod toast;
mod trash;
mod views;
mod web;

use app::{App, T_NOTE, T_TICK, T_TOAST, View, WM_BACKUP, WM_BLUR, WM_FIELD_LEFT, WM_ICON, WM_PIECES, WM_SAVE_FAILED};
use oxyde_common::{contract, design::{self, gab::*}, style, ui_post, wstr::wide};
use std::{path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::{Threading::CreateMutexW},
    UI::{Input::KeyboardAndMouse::SetFocus, Shell::{DragAcceptFiles, DragFinish}, WindowsAndMessaging::*},
};

/// Le raccourci Ctrl+H est actif sauf si la page du module l'a coupé.
fn hotkey_wanted(dir: &Path) -> bool {
    std::fs::read_to_string(dir.join("raccourci.txt")).map_or(true, |t| t.trim() != "0")
}

pub fn apply_topmost(h: HWND, pinned: bool) {
    // SAFETY: fenêtre du fil appelant.
    unsafe { SetWindowPos(h, if pinned { HWND_TOPMOST } else { HWND_NOTOPMOST }, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
}

pub fn hide(a: &mut App) {
    a.flush_note();
    actions::save_date(a);
    a.hover = None;
    tip::hide();
    if std::mem::take(&mut a.menu) {
        a.relayout();
    }
    // SAFETY: fenêtre du fil.
    unsafe { ShowWindow(a.hwnd, SW_HIDE) };
}

/// Affiche la fenêtre, sur ce projet s'il existe (0 : là où elle était).
fn open_at(project: u64) {
    show(false);
    app::with(|a| {
        if a.data.project(project).is_some() {
            a.go(View::Project(project));
        }
    });
}

/// La place de la fenêtre (taille `w` x `h` en pixels logiques) : en bas à droite de la zone de travail `area`.
fn corner(area: RECT, dpi: i32, w: i32, h: i32) -> RECT {
    let px = |v: i32| v * dpi / 96;
    let m = px(design::ESP_8);
    let (w, h) = (px(w).min(area.right - area.left - 2 * m), px(h).min(area.bottom - area.top - 2 * m));
    RECT { left: area.right - w - m, top: area.bottom - h - m, right: area.right - m, bottom: area.bottom - m }
}

/// Affiche la fenêtre en bas à droite de l'écran principal et la met devant.
fn show(search: bool) {
    let Some((h, s, visible)) = app::with(|a| (a.hwnd, a.settings, unsafe { IsWindowVisible(a.hwnd) != 0 })) else { return };
    // SAFETY: `area` est rempli par l'appel ; les autres portent sur la fenêtre du fil. L'état n'est pas emprunté : ces appels
    // envoient des messages à la fenêtre.
    unsafe {
        if !visible {
            let mut area: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as *mut _, 0);
            // deux fois : venue d'un écran d'une autre échelle, la fenêtre ne prend celle-ci qu'une fois déplacée
            for _ in 0..2 {
                let r = corner(area, windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96) as i32, s.w, s.h);
                SetWindowPos(h, if s.pinned { HWND_TOPMOST } else { HWND_NOTOPMOST }, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOACTIVATE);
            }
        }
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        SetForegroundWindow(h);
    }
    app::with(|a| {
        if search {
            a.go(View::Home);
        } else {
            a.relayout();
            if let Some(e) = &a.editor {
                unsafe { SetFocus(e.hwnd) };
            }
        }
    });
}

/// Clic sur l'icône : ouvre la fenêtre, ou la referme.
fn toggle() {
    let open = app::with(|a| {
        // SAFETY: fenêtre du fil.
        if unsafe { IsWindowVisible(a.hwnd) != 0 } {
            hide(a);
            return false;
        }
        // appuyer sur l'icône vient de la fermer (clic « ailleurs ») : elle reste fermée
        a.blurred.take().is_none_or(|t| t.elapsed().as_millis() > 600)
    });
    if open == Some(true) {
        show(false);
    }
}

/// La fenêtre n'est plus active : sans épingle, elle se ferme. Nos propres boîtes et menus ne comptent pas.
fn blur(h: HWND) {
    // SAFETY: simples lectures ; `pid` est rempli par l'appel.
    let ours = unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
        pid == std::process::id()
    };
    if ours {
        return;
    }
    app::with(|a| {
        // SAFETY: fenêtre du fil.
        if !a.settings.pinned && !a.preview && unsafe { IsWindowVisible(h) != 0 } {
            hide(a);
            a.blurred = Some(std::time::Instant::now());
        }
    });
}

fn point(lp: LPARAM) -> (i32, i32) {
    (lp as i16 as i32, (lp >> 16) as i16 as i32)
}

/// Fond des champs : un pinceau par couleur de thème, gardé.
fn field_brush(color: u32) -> HBRUSH {
    thread_local! { static B: std::cell::Cell<(u32, usize)> = const { std::cell::Cell::new((u32::MAX, 0)) }; }
    let (c, b) = B.get();
    if c == color {
        return b as HBRUSH;
    }
    // SAFETY: l'ancien pinceau n'est plus sélectionné nulle part entre deux messages.
    unsafe {
        if b != 0 {
            DeleteObject(b as HGDIOBJ);
        }
        let new = CreateSolidBrush(color);
        B.set((color, new as usize));
        new
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let m = style::fold_system_change(m, lp);
    if m == style::msg() {
        style::reload();
        design::theme_window(h);
        oxyde_common::popup::round(h);
        oxyde_common::popup::menu_theme();
        app::with(|a| {
            if let Some(e) = &a.editor {
                e.theme();
            }
            a.relayout();
        });
        return 0;
    }
    static TASKBAR: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    use std::sync::atomic::Ordering::Relaxed;
    if m != 0 && m == TASKBAR.load(Relaxed) {
        system::tray_add(h); // l'Explorateur a redémarré : l'icône a disparu
        app::with(|a| a.badge());
        return 0;
    }
    match m {
        WM_CREATE => {
            TASKBAR.store(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()), Relaxed);
            0
        }
        WM_NCCALCSIZE => oxyde_common::frame::nc_calc(h, wp, lp).unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
        WM_NCHITTEST => {
            // l'épingle, à gauche de la croix, et les boutons de l'en-tête restent cliquables
            let interactive = |x: i32, y: i32| app::with(|a| a.scene.items.iter().any(|i| i.act.is_some() && !i.scroll && x >= i.r.left && x < i.r.right && y >= i.r.top && y < i.r.bottom)).unwrap_or(false);
            oxyde_common::frame::nc_hit(h, wp, lp, true, &interactive).unwrap_or_else(|| DefWindowProcW(h, m, wp, lp))
        }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => oxyde_common::frame::nc_click(h, m, wp).unwrap_or_else(|| DefWindowProcW(h, m, wp, lp)),
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => {
            oxyde_common::frame::on_mouse(h, m, lp);
            DefWindowProcW(h, m, wp, lp)
        }
        WM_MOUSEMOVE => {
            oxyde_common::frame::on_mouse(h, m, lp);
            let (x, y) = point(lp);
            input::mouse_move(x, y);
            0
        }
        0x02A3 /* WM_MOUSELEAVE */ => {
            input::mouse_leave();
            0
        }
        WM_LBUTTONDOWN => {
            let (x, y) = point(lp);
            input::mouse_down(x, y);
            0
        }
        WM_LBUTTONDBLCLK => {
            let (x, y) = point(lp);
            input::double_click(x, y);
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = point(lp);
            input::mouse_up(x, y);
            0
        }
        WM_RBUTTONUP => {
            let (x, y) = point(lp);
            input::right_click(x, y);
            0
        }
        WM_MOUSEWHEEL => {
            input::wheel((wp >> 16) as i16 as i32);
            0
        }
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            if app::with(|a| a.paint()).is_none() {
                return DefWindowProcW(h, m, wp, lp);
            }
            0
        }
        WM_CTLCOLOREDIT => {
            SetTextColor(wp as HDC, design::texte());
            SetBkColor(wp as HDC, style::card());
            field_brush(style::card()) as LRESULT
        }
        WM_COMMAND => {
            if matches!((wp >> 16) as u32, EN_SETFOCUS | EN_KILLFOCUS) {
                app::with(|a| a.repaint());
            }
            if (wp >> 16) as u32 == EN_KILLFOCUS {
                // après coup : l'état peut être emprunté, et le nouveau focus n'est pas encore posé
                PostMessageW(h, WM_FIELD_LEFT, 0, 0);
            }
            if (wp >> 16) as u32 == EN_CHANGE {
                let from = lp as HWND;
                InvalidateRect(from, null(), 1); // l'indication d'un champ vide apparaît ou s'efface
                app::with(|a| {
                    if a.editor.as_ref().is_some_and(|e| e.hwnd == from) {
                        a.note_changed();
                    } else if a.fields.get("search") == Some(&from) {
                        a.query = a.field_text("search");
                        a.scroll = 0;
                        a.relayout();
                    } else if a.fields.get("rem_date") == Some(&from)
                        && let Some(d) = model::Day::parse_fr(&a.field_text("rem_date"), a.today)
                        && a.picked != Some(d)
                    {
                        a.picked = Some(d);
                        a.month = model::Day { d: 1, ..d };
                        a.relayout();
                    }
                });
            }
            0
        }
        WM_SIZE => {
            app::with(|a| {
                a.relayout();
            });
            0
        }
        WM_GETMINMAXINFO => {
            let p = &mut *(lp as *mut MINMAXINFO);
            let s = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(h).max(96) as i32;
            let px = |v: i32| v * s / 96;
            // un petit écran peut ne pas contenir la taille minimale
            let mut area: RECT = std::mem::zeroed();
            SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as *mut _, 0);
            let (aw, ah) = (area.right - area.left, area.bottom - area.top);
            p.ptMinTrackSize = POINT { x: px(G400).min(aw), y: px(G660).min(ah) };
            p.ptMaxTrackSize = POINT { x: px(G460).min(aw), y: px(G780).min(ah) };
            0
        }
        WM_DPICHANGED => {
            let r = *(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            app::with(App::rescale);
            0
        }
        WM_SAVE_FAILED => {
            // SAFETY: lparam vient de `post_lp::<String>`, reçu une seule fois
            let e = unsafe { ui_post::take::<String>(lp as usize) };
            actions::alert(&format!("Vos modifications ne sont pas enregistrées : {e}"));
            0
        }
        WM_BACKUP => {
            // SAFETY: lparam vient de `post_lp::<Option<String>>`, reçu une seule fois
            let day = unsafe { ui_post::take::<Option<String>>(lp as usize) };
            app::with(|a| {
                a.backup_running = false;
                if let Some(d) = day {
                    a.backup_day = d;
                }
            });
            0
        }
        WM_EXITSIZEMOVE => {
            app::with(|a| {
                let mut r: RECT = std::mem::zeroed();
                GetWindowRect(a.hwnd, &mut r);
                let scale = a.dpi();
                (a.settings.w, a.settings.h) = ((r.right - r.left) * 96 / scale, (r.bottom - r.top) * 96 / scale);
                a.save_settings();
            });
            0
        }
        WM_ACTIVATE => {
            // traité après coup : la nouvelle fenêtre active n'est pas encore connue, et l'état peut être emprunté
            if wp & 0xFFFF == 0 {
                PostMessageW(h, WM_BLUR, 0, 0);
            }
            0
        }
        WM_FIELD_LEFT => {
            app::with(App::field_left);
            0
        }
        WM_BLUR => {
            blur(h);
            0
        }
        WM_CLOSE => {
            // la croix range la fenêtre : on ne quitte que par le menu de l'icône
            if app::with(hide).is_none() {
                ShowWindow(h, SW_HIDE);
            }
            0
        }
        WM_DROPFILES => {
            let files = system::dropped(wp as _);
            DragFinish(wp as _);
            app::with(|a| {
                if let View::Project(p) = a.view {
                    a.attach(p, files, false);
                }
            });
            0
        }
        WM_TIMER => {
            app::with(|a| match wp {
                T_TICK => a.tick(),
                T_TOAST => a.toast_tick(),
                T_NOTE => {
                    KillTimer(a.hwnd, T_NOTE);
                    a.flush_note();
                    a.relayout(); // la hauteur de la note suit son texte
                }
                _ => {}
            });
            0
        }
        WM_HOTKEY => {
            show(true);
            0
        }
        system::WM_TRAY => {
            match lp as u32 {
                WM_LBUTTONUP => toggle(),
                system::NIN_BALLOONUSERCLICK => match app::with(|a| a.notified).flatten() {
                    Some(p) => open_at(p),
                    None => show(true),
                },
                WM_RBUTTONUP => match system::tray_menu(h) {
                    1 => show(false),
                    2 => _ = DestroyWindow(h),
                    _ => {}
                },
                _ => {}
            }
            0
        }
        contract::WM_PROJECTS_SHOW => {
            open_at(wp as u64);
            0
        }
        contract::WM_PROJECTS_SETTINGS => {
            let ok = app::with(|a| system::set_hotkey(a.hwnd, hotkey_wanted(&a.dir)) || !system::notify(a.hwnd, "Oxyde Pilot", "Ctrl+H est déjà utilisé par un autre programme."));
            let _ = ok;
            0
        }
        WM_PIECES => {
            // SAFETY: lparam vient de `post_lp::<Vec<String>>`, reçu une seule fois
            let errors = unsafe { ui_post::take::<Vec<String>>(lp as usize) };
            app::with(|a| a.relayout());
            if !errors.is_empty() {
                actions::alert(&errors.join("\n"));
            }
            0
        }
        WM_ICON => {
            // SAFETY: lparam vient de `post_lp::<PathBuf>`, reçu une seule fois
            let tmp = unsafe { ui_post::take::<PathBuf>(lp as usize) };
            web::install_icon(&tmp);
            app::with(|a| a.repaint());
            0
        }
        WM_QUERYENDSESSION => {
            app::with(App::finish);
            1
        }
        WM_DESTROY => {
            app::with(App::finish);
            system::tray_remove(h);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Ajoute au fichier des données les projets d'un autre fichier, et met en cache les icônes qu'il apporte.
fn import(dir: &Path, file: &Path) -> Result<usize, String> {
    let bytes = std::fs::read(file).map_err(|e| format!("{} : {e}", file.display()))?;
    let mut new: model::Data = serde_json::from_slice(&bytes).map_err(|e| format!("{} : {e}", file.display()))?;
    for l in new.projects.iter_mut().flat_map(|p| p.links.iter_mut()) {
        let icon = std::mem::take(&mut l.icon_b64);
        if let Some(b) = model::base64_decode(&icon).filter(|b| web::is_image(b)) {
            oxyde_common::guard::ResultExt::log_err(oxyde_common::atomic::save(&web::icon_path(dir, &l.url), b), "projets", "icône importée");
        }
    }
    let mut data = store::load(dir)?;
    let n = data.merge(new);
    store::save(dir, &data).map_err(|e| e.to_string())?;
    Ok(n)
}

/// `true` : ce processus devient le programme résident ; `false` : il y en a un, à qui la demande est passée.
///
/// # Safety
/// À appeler du fil principal.
unsafe fn become_resident(background: bool, project: u64) -> bool {
    let (name, class) = (wide("Oxyde.Projets.Instance"), wide(contract::PROJECTS_HOST_CLASS));
    // l'autre peut être en train de démarrer (pas encore de fenêtre) ou de se fermer : on insiste trois secondes
    for _ in 0..30 {
        // SAFETY: les chaînes vivent pendant les appels ; Windows valide les poignées.
        unsafe {
            let mutex = CreateMutexW(null(), 0, name.as_ptr());
            // « accès refusé » : l'autre tourne en administrateur ; deux programmes se voleraient le fichier des projets
            if !matches!(GetLastError(), ERROR_ALREADY_EXISTS | ERROR_ACCESS_DENIED) {
                return true; // le mutex reste ouvert jusqu'à la fin du processus
            }
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            let running = FindWindowW(class.as_ptr(), null());
            if !running.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(running, &mut pid);
                AllowSetForegroundWindow(pid);
                if background || PostMessageW(running, contract::WM_PROJECTS_SHOW, project as usize, 0) != 0 {
                    return false;
                }
            }
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if !background {
        oxyde_common::dialog::alert(null_mut(), "Pilot", "Pilot est déjà ouvert mais ne répond pas.");
    }
    false
}

fn main() {
    oxyde_common::guard::install_panic_hook("projets");
    let args: Vec<String> = std::env::args().skip(1).collect();
    let preview = std::env::var_os("OXYDE_PREVIEW").is_some();
    let Some(dir) = (if preview { Some(preview::dir()) } else { store::dir() }) else { return };
    let background = args.iter().any(|a| a == contract::BACKGROUND);
    // le clic sur une notification relance le programme avec le projet à ouvrir
    let asked = args.iter().find_map(|a| alert::target(a));
    if args.iter().any(|a| a == "--essai-rappel") {
        alert::register();
        alert::show("Essai de rappel", "Cette notification reste à l'écran jusqu'à sa croix.", None);
        return;
    }
    // SAFETY: appels Win32 du fil principal ; les chaînes vivent pendant les appels.
    unsafe {
        let running = if preview { null_mut() } else { FindWindowW(wide(contract::PROJECTS_HOST_CLASS).as_ptr(), null()) };
        if let Some(i) = args.iter().position(|a| a == "--import") {
            // le programme ouvert réécrirait le fichier avec ce qu'il a en mémoire
            let done = if running.is_null() { args.get(i + 1).ok_or_else(|| "Indiquez le fichier à importer.".into()).and_then(|f| import(&dir, Path::new(f))) } else { Err("Quittez d'abord Pilot (clic droit sur son icône).".into()) };
            let text = match &done {
                Ok(n) => format!("{n} projet(s) importé(s)."),
                Err(e) => e.clone(),
            };
            oxyde_common::dialog::alert(null_mut(), "Pilot", &text);
            std::process::exit(done.is_err() as i32);
        }
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(-4isize as _);
        if !preview && !become_resident(background, asked.unwrap_or(0)) {
            return;
        }
        system::gdiplus_start();
        let (data, broken) = match store::load(&dir) {
            Ok(d) => (d, None),
            // resté en place (verrou, droits) : démarrer écraserait les projets au premier enregistrement
            Err(e) if dir.join("projets.json").exists() => {
                oxyde_common::dialog::alert(null_mut(), "Pilot", &e);
                return;
            }
            Err(e) => (model::Data::default(), Some(e)),
        };
        let inst = oxyde_common::win::Class::new(contract::PROJECTS_HOST_CLASS, Some(proc)).style(CS_DBLCLKS).register();
        let class = wide(contract::PROJECTS_HOST_CLASS);
        let style_bits = WS_POPUP | WS_CAPTION | WS_SYSMENU | WS_THICKFRAME | WS_CLIPCHILDREN;
        let h = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), wide("Oxyde Pilot").as_ptr(), style_bits, 0, 0, 420, 720, null_mut(), null_mut(), inst, null());
        if h.is_null() {
            return;
        }
        let (today, _) = system::now();
        app::install(App {
            hwnd: h,
            settings: store::settings(&dir),
            dir,
            preview,
            data,
            view: View::Home,
            origin: View::Home,
            menu: false,
            drag_y: 0,
            form: None,
            query: String::new(),
            collapsed: [(scene::Page::List, status::Mark::State(model::State::Termine))].into(),
            scroll: 0,
            toast: None,
            today,
            month: model::Day { d: 1, ..today },
            picked: None,
            scene: Default::default(),
            fields: Default::default(),
            want_focus: Some("search"),
            editor: None,
            note_dirty: false,
            note: None,
            folded: Default::default(),
            hover: None,
            focus: None,
            press: None,
            dragging: false,
            notified: None,
            tried_icons: Default::default(),
            backup_day: String::new(),
            backup_running: false,
            save_failed: false,
            blurred: None,
        });
        design::theme_window(h);
        oxyde_common::popup::round(h); // la fenêtre flotte : contour et ombre
        oxyde_common::frame::extend(h);
        oxyde_common::win::set_window_icons(h);
        oxyde_common::popup::install();
        DragAcceptFiles(h, 1);
        if preview {
            preview::start(h);
        } else {
            system::tray_add(h);
            alert::register();
            SetTimer(h, T_TICK, 15_000, None);
            let wanted = app::with(|a| hotkey_wanted(&a.dir)).unwrap_or(true);
            if !system::set_hotkey(h, wanted) {
                system::notify(h, "Oxyde Pilot", "Ctrl+H est déjà utilisé par un autre programme.");
            }
            app::with(App::tick);
            if let Some(e) = broken {
                actions::alert(&e);
            }
            if !background {
                open_at(asked.unwrap_or(0));
            }
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if input::key(h, &msg) {
                continue;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_window_sits_in_the_corner_whatever_the_scale_and_the_screen() {
        let at = |area, dpi| {
            let r = corner(area, dpi, 420, 720);
            (r.left, r.top, r.right, r.bottom)
        };
        assert_eq!(at(RECT { left: 0, top: 0, right: 1920, bottom: 1040 }, 96), (1492, 312, 1912, 1032));
        assert_eq!(at(RECT { left: 0, top: 0, right: 2880, bottom: 1560 }, 144), (2238, 468, 2868, 1548));
        // un petit écran : la fenêtre se réduit
        assert_eq!(at(RECT { left: 0, top: 0, right: 1280, bottom: 560 }, 96), (852, 8, 1272, 552));
    }
}
