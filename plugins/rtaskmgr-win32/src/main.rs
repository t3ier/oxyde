#![windows_subsystem = "windows"]
mod alert;
mod app;
mod boost;
mod bootcost;
mod data;
mod draw;
mod gpu;
mod model;
mod perf;
mod res;
mod startup;
mod store;
mod sys;
mod ui;

use app::*;
use data::*;
use model::*;
use native_windows_gui as nwg;
use std::{
    cell::{Cell, RefCell},
    collections::{HashMap, HashSet},
    rc::Rc,
    time::Instant,
};
use ui::*;
use winapi::um::winuser::*;

fn xy(l: isize) -> (i32, i32) {
    ((l & 0xFFFF) as i16 as i32, ((l >> 16) & 0xFFFF) as i16 as i32)
}

/// Si le gestionnaire tourne déjà (mutex nommé vivant), affiche sa fenêtre (même cachée dans la zone de notification) et renvoie true.
/// Le mutex est gardé jusqu'à la fin du processus : son handle n'est volontairement pas fermé.
fn bring_running_forward(hidden: bool) -> bool {
    use winapi::um::{errhandlingapi::GetLastError, synchapi::CreateMutexW};
    let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
    if std::env::var_os("OXYDE_PREVIEW").is_some() {
        return false; // capture d'aperçu : ne touche pas au mutex de la copie de l'utilisateur
    }
    unsafe {
        let m = CreateMutexW(std::ptr::null_mut(), 0, w("Local\\RTaskMgrWindow").as_ptr());
        let err = GetLastError();
        // « existe déjà », ou « accès refusé » : la copie qui tourne est lancée en administrateur et son mutex est fermé à celle-ci
        // (niveau d'intégrité plus haut) ; dans les deux cas il y en a déjà une
        let running = err == winapi::shared::winerror::ERROR_ALREADY_EXISTS || (m.is_null() && err == winapi::shared::winerror::ERROR_ACCESS_DENIED);
        if !running {
            return false;
        }
        if hidden {
            return true; // démarrage automatique alors que le gestionnaire est déjà ouvert : pas de seconde icône de notification
        }
        let title = w("Gestionnaire des tâches Oxyde");
        let h = FindWindowW(w("NativeWindowsGuiWindow").as_ptr(), title.as_ptr());
        if h.is_null() {
            return true; // fenêtre introuvable (copie en administrateur, ou cachée au démarrage) : une copie tourne, pas de seconde
        }
        ShowWindow(h, if IsIconic(h) != 0 { SW_RESTORE } else { SW_SHOW });
        oxyde_common::fg::force(h as _); // a plain SetForegroundWindow is refused over another app's window (#272)
        true
    }
}

/// Page demandée par `--page` : « vitesse » est la page d'accélération (Page::Boost).
fn page_named(s: &str) -> Option<Page> {
    match s.trim().to_lowercase().as_str() {
        "vitesse" | "acceleration" | "accélération" | "boost" => Some(Page::Boost),
        "processus" => Some(Page::Processes),
        "performances" => Some(Page::Performance),
        "historique" => Some(Page::History),
        "demarrage" | "démarrage" => Some(Page::Startup),
        "utilisateurs" => Some(Page::Users),
        "details" | "détails" => Some(Page::Details),
        "services" => Some(Page::Services),
        "ralentit" => Some(Page::Insights),
        "regles" | "règles" => Some(Page::Rules),
        _ => None,
    }
}

/// Une pièce de l'interface sans laquelle le programme ne peut rien afficher : l'échec est journalisé, puis on s'arrête proprement.
fn required<T, E: std::fmt::Debug>(r: Result<T, E>, what: &str) -> T {
    r.unwrap_or_else(|e| {
        oxyde_common::guard::crash_log("rtaskmgr", &format!("{what} : {e:?}"));
        std::process::exit(1)
    })
}

fn main() {
    oxyde_common::guard::install_panic_hook("rtaskmgr");
    let args: Vec<String> = std::env::args().skip(1).collect();
    // désinstallation : rétablit tout ce qui a été activé sur la page « Accélération » (code de sortie 1 = quelque chose n'a pas été rétabli)
    if args.first().is_some_and(|a| a == "--undo-speed") {
        let errs = boost::undo_all();
        for e in &errs {
            eprintln!("{e}");
        }
        std::process::exit(!errs.is_empty() as i32);
    }
    // second appel en administrateur depuis start_real_taskmgr : ouvre seulement le gestionnaire système
    if args.first().is_some_and(|a| a == "--real-taskmgr") {
        sys::start_real_taskmgr(&args[1..].join(" "), false);
        return;
    }
    // Sans droits d'administrateur, le gestionnaire ne ferme pas les processus protégés (Malwarebytes, etc.) : on se relance via la
    // tâche planifiée (droits élevés sans UAC). `--tray` passe par un fichier : la tâche n'a pas d'arguments.
    let tray_flag = store::dir().join("tray.flag");
    let preview = std::env::var_os("OXYDE_PREVIEW").is_some(); // aperçu : pas de relance via la tâche planifiée
    if !preview && !sys::is_admin() {
        if args.iter().any(|a| a == "--tray") {
            let _ = std::fs::create_dir_all(store::dir());
            let _ = std::fs::write(&tray_flag, "");
        }
        if sys::run_elevated_task() {
            return;
        }
        let _ = std::fs::remove_file(&tray_flag);
    }
    // `--page vitesse` : ouvre directement la page « Accélération ». L'installateur ne peut pas passer d'argument et la
    // relance via la tâche planifiée les perd : il dépose donc la page voulue dans ce fichier, lu une seule fois ici.
    let page_flag = std::path::PathBuf::from(std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into())).join("oxyde").join("rtaskmgr-page.flag");
    let mut wanted = args.iter().position(|a| a == "--page").and_then(|i| args.get(i + 1)).cloned();
    if wanted.is_none() {
        wanted = std::fs::read_to_string(&page_flag).ok();
        let _ = std::fs::remove_file(&page_flag);
    }
    let wanted_page = wanted.as_deref().and_then(page_named);
    let ifeo = sys::taskmgr_args(&args); // Some = lancé à la place de taskmgr.exe
    // On remplace le gestionnaire système : en cas de plantage, Ctrl+Maj+Échap ne doit pas rester sans réponse.
    let fallback_args = ifeo.clone().unwrap_or_default();
    let logging_hook = std::panic::take_hook(); // the one of `install_panic_hook`: still logs to %TEMP%\rtaskmgr-crash.log
    std::panic::set_hook(Box::new(move |info| {
        logging_hook(info);
        // un thread de fond dont la panique est rattrapée (guard::spawn) ne doit ni écrire de rapport fatal ni lancer Taskmgr
        if std::thread::current().name() != Some("main") {
            return;
        }
        let dir = store::dir();
        let _ = std::fs::create_dir_all(&dir);
        let _ = std::fs::write(dir.join("crash.log"), format!("{info}\n{}", std::backtrace::Backtrace::force_capture()));
        sys::start_real_taskmgr(&fallback_args, true);
    }));
    let hidden = args.iter().any(|a| a == "--tray") || (sys::is_admin() && std::fs::remove_file(&tray_flag).is_ok()); // lancement au démarrage : directement dans la zone de notification
    if bring_running_forward(hidden) {
        return; // une seule fenêtre, comme le gestionnaire système : chaque Ctrl+Maj+Échap ne crée pas de copie (#172)
    }
    nwg::enable_visual_styles();
    oxyde_common::popup::install(); // menus : coins arrondis, bordure de la charte, sombre selon le thème
    required(nwg::init(), "initialisation de Win32");
    let scale = nwg::scale_factor();
    let mut font = nwg::Font::default();
    nwg::Font::builder().family(oxyde_common::design::BODY.face()).size(16).build(&mut font).ok();
    nwg::Font::set_global_default(Some(font));

    store::trim_history(10_080);
    let mut cfg = store::load();
    if preview && args.iter().any(|a| a == "--cores") {
        cfg.cores = true; // aperçu : grille des cœurs logiques
    }
    let preview_perf = if preview { args.iter().position(|a| a == "--perf").and_then(|i| args.get(i + 1)).map(|s| s.as_str()) } else { None };
    // `taskmgr /0 /startup` (ainsi « Paramètres » ouvre le démarrage) : directement cette page
    let startup_asked = ifeo.as_deref().is_some_and(|a| a.to_lowercase().contains("/startup"));
    let page = if startup_asked { Page::Startup } else if let Some(p) = wanted_page { p } else { NAV.get(cfg.view).map_or(Page::Processes, |n| n.0) };

    // icônes de la ressource de l'exe (id 1), sinon celle du système
    let embed = nwg::EmbedResource::load(None).ok();
    let load_icon = |out: &mut nwg::Icon, size: (u32, u32)| {
        let ok = embed.as_ref().is_some_and(|e| nwg::Icon::builder().source_embed(Some(e)).source_embed_id(1).size(Some(size)).build(out).is_ok());
        if !ok {
            required(nwg::Icon::builder().source_system(Some(nwg::OemIcon::Information)).build(out), "icône");
        }
    };
    let (mut icon_big, mut tray_icon) = (nwg::Icon::default(), nwg::Icon::default());
    load_icon(&mut icon_big, (32, 32));
    let tray_px = oxyde_common::win::tray_icon_size().max(16) as u32;
    load_icon(&mut tray_icon, (tray_px, tray_px));

    let mut win = nwg::Window::default();
    let win_built = nwg::Window::builder()
        .flags(if hidden { nwg::WindowFlags::MAIN_WINDOW } else { nwg::WindowFlags::MAIN_WINDOW | nwg::WindowFlags::VISIBLE })
        .icon(Some(&icon_big))
        .size((cfg.size.0 as i32, cfg.size.1 as i32))
        .position(cfg.pos)
        .title("Gestionnaire des tâches Oxyde")
        .build(&mut win);
    required(win_built, "fenêtre principale");
    if let Some(h) = win.handle.hwnd() { oxyde_common::win::set_window_icons(h as _); } // la petite icône : aperçu de la barre des tâches
    let mut search = nwg::TextInput::default();
    let search_built = nwg::TextInput::builder()
        .parent(&win)
        .placeholder_text(Some("Rechercher"))
        .flags(nwg::TextInputFlags::VISIBLE | nwg::TextInputFlags::TAB_STOP)
        .position((0, 0))
        .size((300, 20))
        .build(&mut search);
    required(search_built, "champ de recherche");
    // le champ est un vrai champ Win32 posé dans une pilule dessinée : ni bordure ni relief système
    if let Some(h) = search.handle.hwnd() {
        unsafe {
            use winapi::um::winuser::*;
            let st = GetWindowLongPtrW(h, GWL_STYLE) & !(WS_BORDER as isize);
            let ex = GetWindowLongPtrW(h, GWL_EXSTYLE) & !(WS_EX_CLIENTEDGE as isize);
            SetWindowLongPtrW(h, GWL_STYLE, st);
            SetWindowLongPtrW(h, GWL_EXSTYLE, ex);
            SetWindowPos(h, std::ptr::null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        }
    }
    #[allow(deprecated)] // the plain WM_TIMER is all a 1-second refresh needs; AnimationTimer runs its own thread
    let mut timer = nwg::Timer::default();
    #[allow(deprecated)]
    nwg::Timer::builder().parent(&win).interval(1000).stopped(false).build(&mut timer).ok();
    let mut tray = nwg::TrayNotification::default();
    nwg::TrayNotification::builder().parent(&win).icon(Some(&tray_icon)).tip(Some("Gestionnaire des tâches Oxyde")).build(&mut tray).ok();

    let ui = Ui {
        page,
        nav_open: true,
        th: theme(),
        rows: vec![],
        sel: None,
        expanded: HashSet::new(),
        sorts: HashMap::from([(Page::Processes, (cfg.sort.min(7), cfg.desc))]),
        search: String::new(),
        hit: Hit::None,
        mouse: (0, 0),
        scroll: 0.0,
        drag: None,
        col_drag: None,
        perf_sel: match preview_perf {
            Some("mem") => draw::PerfKind::Mem,
            Some("disk") => draw::PerfKind::Disk(0),
            Some("nic") => draw::PerfKind::Nic(0),
            Some("gpu") => draw::PerfKind::Gpu(0),
            _ => draw::PerfKind::Cpu,
        },
        toast: None,
        tip: None,
        lay: None,
        last_click: None,
        cores_scroll: Cell::new(0.0),
    };
    let app = Rc::new(App {
        win,
        search,
        timer,
        tray,
        tray_icon,
        icon_big,
        data: RefCell::new(Data::new(cfg.clone())),
        ui: RefCell::new(ui),
        fonts: Fonts::new(scale),
        scale,
        edit_brush: Cell::new(0),
        search_rect: Cell::new(R::new(0, 0, 0, 0)),
        last_tick: Cell::new(Instant::now()),
        pace_ms: Cell::new(1000),
    });
    app.apply_theme();
    {
        let mut d = app.data.borrow_mut();
        match page {
            Page::Startup => d.load_startup(),
            Page::History => d.load_history(),
            _ => {}
        }
    }
    app.tick();
    if preview {
        // aperçu : quelques mesures d'avance pour que les graphiques ne soient pas vides sur la capture
        for _ in 0..5 {
            std::thread::sleep(std::time::Duration::from_millis(450));
            app.tick();
        }
    }

    // aperçu : recherche saisie (OXYDE_PREVIEW_QUERY, avec le focus simulé) et ligne sélectionnée (OXYDE_PREVIEW_SELECT)
    if preview {
        if let Ok(q) = std::env::var("OXYDE_PREVIEW_QUERY") {
            app.search.set_text(&q);
            if let Some(h) = app.search.handle.hwnd() {
                let n = q.encode_utf16().count();
                unsafe { winapi::um::winuser::SendMessageW(h, winapi::um::winuser::EM_SETSEL as u32, n, n as isize) };
            }
            app.on_search_changed();
        }
        if let Some(n) = std::env::var("OXYDE_PREVIEW_SELECT").ok().and_then(|v| v.parse::<usize>().ok()) {
            let mut ui = app.ui.borrow_mut();
            if let Some(r) = ui.rows.get(n) {
                ui.sel = Some(r.key.clone());
            }
        }
    }
    // aperçu : ouvre le menu contextuel d'une ligne au bout de deux secondes (pour le capturer, tools/capture-menu.ps1)
    if preview && std::env::var_os("OXYDE_PREVIEW_MENU").is_some() {
        let h = app.win.handle.hwnd().unwrap_or(std::ptr::null_mut()) as usize;
        let _ = oxyde_common::guard::spawn("rtaskmgr", "main#1", move || {
            std::thread::sleep(std::time::Duration::from_millis(2500));
            let (x, y) = (300isize, 230isize);
            unsafe { winapi::um::winuser::PostMessageW(h as _, WM_RBUTTONUP, 0, (y << 16) | x) };
        });
    }

    // raccourci global Ctrl+Alt+T
    let Some(hwnd) = app.win.handle.hwnd() else { return };
    unsafe { RegisterHotKey(hwnd, 1, (MOD_CONTROL | MOD_ALT) as u32, b'T' as u32) };

    let a = app.clone();
    let _raw = nwg::bind_raw_event_handler(&app.win.handle, 0x10000, move |hwnd, msg, w, l| -> Option<isize> {
        match msg {
            WM_PAINT => {
                a.paint(hwnd);
                Some(0)
            }
            WM_ERASEBKGND => Some(1),
            // plus de barre de titre Windows : la bande du haut est la nôtre (cadre commun, charte « Barre de titre »)
            WM_NCCALCSIZE => unsafe { oxyde_common::frame::nc_calc(hwnd as _, w, l) },
            WM_NCHITTEST => unsafe {
                // toute la bande du haut déplace la fenêtre (haut du volet compris), sauf le bouton du volet, la recherche et les boutons
                let (zones, band_b): (Vec<ui::R>, i32) = a.ui.try_borrow().ok().and_then(|u| u.lay.as_ref().map(|l| ([l.nav_toggle, l.search].into_iter().chain(l.buttons.iter().map(|b| b.0)).collect(), l.band.b))).unwrap_or_default();
                let busy = |x: i32, y: i32| zones.iter().any(|t| t.contains(x, y));
                oxyde_common::frame::nc_hit(hwnd as _, w, l, true, &busy).or_else(|| {
                    // la bande (48) est plus haute que la rangée des boutons de fenêtre (40) : le bas déplace aussi
                    let mut p = winapi::shared::windef::POINT { x: l as i16 as i32, y: (l >> 16) as i16 as i32 };
                    winapi::um::winuser::ScreenToClient(hwnd, &mut p);
                    (p.y >= 0 && p.y < band_b && !busy(p.x, p.y)).then_some(HTCAPTION)
                })
            },
            WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => unsafe { oxyde_common::frame::nc_click(hwnd as _, msg, w) },
            WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => unsafe {
                oxyde_common::frame::on_mouse(hwnd as _, msg, l);
                None
            },
            WM_GETMINMAXINFO => unsafe {
                let mmi = &mut *(l as *mut MINMAXINFO);
                mmi.ptMinTrackSize = winapi::shared::windef::POINT { x: (860.0 * a.scale) as i32, y: (560.0 * a.scale) as i32 };
                Some(0)
            },
            // the edge of a column header: the resize cursor
            WM_SETCURSOR if (l & 0xFFFF) as u32 == HTCLIENT as u32 && a.ui.try_borrow().is_ok_and(|u| u.col_drag.is_some() || matches!(u.hit, Hit::Resize(_))) => unsafe {
                SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEWE));
                Some(1)
            },
            WM_SIZE => {
                a.invalidate();
                a.pace(); // minimized / restored: the timer slows down or speeds up with it
                None
            }
            WM_MOUSEMOVE => {
                let (x, y) = xy(l);
                a.on_mouse_move(hwnd, x, y);
                None
            }
            WM_MOUSELEAVE => {
                a.on_mouse_leave();
                None
            }
            WM_LBUTTONDOWN => {
                let (x, y) = xy(l);
                a.on_lbutton_down(hwnd, x, y);
                Some(0)
            }
            WM_LBUTTONUP => {
                a.on_lbutton_up();
                None
            }
            WM_RBUTTONUP => {
                let (x, y) = xy(l);
                a.on_rbutton_up(hwnd, x, y);
                Some(0)
            }
            WM_MOUSEWHEEL => {
                a.on_wheel(((w >> 16) & 0xFFFF) as i16);
                Some(0)
            }
            WM_KEYDOWN => {
                a.on_key(hwnd, w as u32);
                None
            }
            WM_TIMER if w == 77 => {
                a.on_tip_timer(hwnd);
                Some(0)
            }
            WM_COMMAND if matches!((w >> 16) as u16, 0x0100 | 0x0200) => {
                a.invalidate(); // EN_SETFOCUS / EN_KILLFOCUS : l'anneau orange du champ de recherche
                None
            }
            WM_CTLCOLOREDIT => unsafe {
                // champ de recherche : couleurs de la pastille de l'en-tête
                let th = a.ui.borrow().th;
                winapi::um::wingdi::SetTextColor(w as _, th.text.c());
                winapi::um::wingdi::SetBkColor(w as _, th.panel.c());
                Some(a.edit_brush.get())
            },
            WM_HOTKEY if w == 1 => {
                a.show_window();
                Some(0)
            }
            _ => None,
        }
    })
    .map_err(|e| oxyde_common::guard::crash_log("rtaskmgr", &format!("événements bruts : {e:?}")))
    .ok();

    let a = app.clone();
    let _h = nwg::full_bind_event_handler(&app.win.handle, move |evt, data, handle| {
        use nwg::Event as E;
        match evt {
            E::OnWindowClose => {
                if let nwg::EventData::OnWindowClose(d) = data {
                    if a.data.borrow().cfg.quit_on_close {
                        a.quit();
                    } else {
                        d.close(false); // la fenêtre se cache, le programme reste actif (surveillance, alertes)
                        a.save_settings();
                        a.win.set_visible(false);
                    }
                }
            }
            E::OnTimerTick => a.on_timer(),
            E::OnTextInput if handle == a.search.handle => a.on_search_changed(),
            E::OnMousePress(nwg::MousePressEvent::MousePressLeftUp) if handle == a.tray.handle => a.show_window(),
            E::OnContextMenu if handle == a.tray.handle => {
                let (x, y) = nwg::GlobalCursor::position();
                let items = a.tray_menu();
                if let Some(h) = a.win.handle.hwnd()
                    && let Some(act) = a.show_menu(h, &items, x, y)
                {
                    a.do_act(act);
                }
            }
            _ => {}
        }
    });
    // started by a hotkey or another process: Windows may keep it behind the app in front (#272)
    if !preview && app.win.visible() && let Some(h) = app.win.handle.hwnd() {
        oxyde_common::fg::force(h as _);
    }
    // le gestionnaire de messages est en place : on (re)calcule le cadre pour retirer la barre de titre Windows
    if let Some(h) = app.win.handle.hwnd() {
        unsafe { oxyde_common::frame::extend(h as _) };
    }
    nwg::dispatch_thread_events();
}
