// Oxyde (oxyde.exe): a Fluent (Windows 11 look, light or dark) Win32 window and a command line that enable / disable the modules.
// The module exes are embedded (payload.txt, build.rs); payload\ next to this exe wins over them. Needs admin (see app.manifest).
// Run from anywhere but %ProgramFiles%\Oxyde\ the window is a one-button welcome that installs Oxyde itself (or, when it is already there, updates it from this exe) and starts the
// installed copy; run from there it is the main application: the list of modules, all off at first.
//   main.rs     the module table (PLUGINS) and shared state
//   install/    what each module changes in the system and how it is undone
//   selection.rs the pure rules (mode, paths, switches);  cli.rs the command line;  ui.rs the window
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
extern crate oxyde_common;
use oxyde_common::guard::LockExt;
use oxyde_common as i18n;
mod cli;
mod install;
mod pages;
mod raccourcis;
mod charte;
mod selection;
mod ui;
mod widgets;
use {cli::*, install::*, selection::*, ui::*};
use std::{
    cell::Cell,
    env, fs,
    io::Write,
    mem::{size_of, zeroed},
    os::windows::process::CommandExt,
    path::{Path, PathBuf},
    ptr::{null, null_mut},
    sync::{
        Mutex,
        atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed},
    },
    thread,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Gdi::*,
        GdiPlus::{
            FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath,
            GdipResetClip, GdipSetClipRect, GdipSetSmoothingMode, GdipSetPixelOffsetMode, PixelOffsetModeHalf, GdiplusStartup, CombineModeReplace, GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpSolidFill, SmoothingModeAntiAlias,
        },
    },
    System::{Console::{ATTACH_PARENT_PROCESS, AttachConsole, GetStdHandle, STD_OUTPUT_HANDLE}, LibraryLoader::GetModuleHandleW},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

use oxyde_common::design::icon;
const WM_DONE: u32 = WM_APP + 1;
const WM_MOUSELEAVE: u32 = 0x02A3; // not exported by windows-sys under the enabled features

/// What a module does, as short bullet lines (each at most 90 characters: a test enforces it). The confirmation box shows
/// them in sections, the command line prints them.
struct Info {
    brings: &'static [&'static str],   // "Ce que ça apporte"
    enables: &'static [&'static str],  // "Ce qui sera activé"
    replaces: &'static [&'static str], // "Ce qui sera désactivé ou remplacé"
    cautions: &'static [&'static str], // "Attention"
    undo: &'static [&'static str],     // "Retour arrière"
}

struct Plugin {
    name: &'static str,  // the program's name: the command line, the files
    label: &'static str, // what the window calls it: menu, page, confirmation, journal (one name everywhere)
    slug: &'static str,  // `--page <slug>`: the module's page
    desc: &'static str, // one line, shown on the home page and in the confirmation
    info: Info,
    installed: fn() -> bool,
    actions: Option<(fn() -> Result<(), String>, fn() -> Result<(), String>)>, // (install, uninstall); None = stub
    bulk: bool, // eligible for "Tout activer"; false = on request only (its own group in the window)
    glyph: &'static str, // Segoe Fluent Icons (design::icon)
}
const PLUGINS: &[Plugin] = &[
    Plugin {
        name: "rtaskmgr-win32",
        label: "Gestionnaire des tâches",
        slug: "taches",
        desc: "Remplace le Gestionnaire des tâches de Windows (Ctrl+Maj+Échap).",
        info: Info {
            brings: &["Processus, performances, démarrage, services et détails dans une fenêtre", "Page « Accélération » : réglages d'optimisation facultatifs"],
            enables: &["Un raccourci « Task manager » dans le menu Démarrer", "Une tâche planifiée : lancement en administrateur sans invite UAC"],
            replaces: &["Chaque lancement du Gestionnaire des tâches de Windows ouvre celui d'Oxyde"],
            cautions: &["Un autre remplaçant déjà en place (Process Explorer) est sauvegardé puis rétabli"],
            undo: &["Désactiver le module rend le Gestionnaire des tâches d'origine", "Le fichier de Windows n'est jamais modifié ni supprimé"],
        },
        installed: tm_installed,
        actions: Some((tm_install, tm_uninstall)),
        bulk: true,
        glyph: icon::DIAGNOSTIC,
    },
    Plugin {
        name: RUST_EXPLORER,
        label: "Explorateur",
        slug: "explorateur",
        desc: "Les dossiers et les lecteurs s'ouvrent dans Oxyde Fichiers.",
        info: Info {
            brings: &["Dossiers et lecteurs ouverts dans rust-explorer, Win+E compris", "Recherche de fichiers quasi instantanée sur les disques durs", "Moins de mémoire utilisée : services allégés"],
            enables: &["Les dossiers et lecteurs de l'utilisateur s'ouvrent dans Oxyde Fichiers", "Un index des fichiers lancé au démarrage par une tâche planifiée", "InventorySvc désactivé, DoSvc en manuel, services svchost fusionnés"],
            replaces: &["L'Explorateur de fichiers de Windows ; la barre et le bureau restent ceux de Windows"],
            cautions: &["Les services svchost ne sont fusionnés qu'après un redémarrage", "L'index garde les noms de fichiers en mémoire"],
            undo: &["Désactiver le module rétablit les associations de dossiers et les services", "Les valeurs d'origine sont sauvegardées avant tout changement"],
        },
        installed: rx_installed,
        actions: Some((rx_install, rx_uninstall)),
        bulk: true,
        glyph: icon::FOLDER,
    },
    Plugin {
        name: "rust-explorer-app",
        label: "Fichiers",
        slug: "fichiers",
        desc: "Le gestionnaire de fichiers seul, rien n'est remplacé.",
        info: Info {
            brings: &["Le gestionnaire de fichiers « Oxyde Explorer », lancé depuis le menu Démarrer", "Recherche de fichiers quasi instantanée sur les disques durs"],
            enables: &["Un raccourci « Oxyde Explorer » dans le menu Démarrer", "Une copie du programme dans Program Files\\oxyde-files", "Un index des fichiers lancé au démarrage par une tâche planifiée"],
            replaces: &["Rien : l'Explorateur et la barre des tâches de Windows restent en place"],
            cautions: &["L'index garde les noms de fichiers en mémoire"],
            undo: &["Désactiver le module supprime le raccourci, le fichier et l'index"],
        },
        installed: || files_dir().join(FILES_EXE).is_file(),
        actions: Some((files_install, files_uninstall)),
        bulk: false, // an extra: never part of "Tout activer"
        glyph: icon::FOLDER,
    },
    Plugin {
        name: "debloat",
        label: "Débloat",
        slug: "debloat",
        desc: "Désactive télémétrie, Recall et publicités.",
        info: Info {
            brings: &["Moins de télémétrie, de publicités et de tâches en arrière-plan", "Recall et l'arrière-plan d'Edge désactivés", "Chaque action indique ce qui démontre son effet"],
            enables: &["Des stratégies de registre (Recall, publicités, Edge)", "Aucune application n'est supprimée"],
            replaces: &["Services désactivés : télémétrie, cartes hors connexion"],
            cautions: &["Edge affichera « géré par votre organisation »", "Il modifie des services et des stratégies : à activer en connaissance de cause"],
            undo: &["Les anciennes valeurs sont enregistrées ; désactiver le module les rétablit"],
        },
        installed: || db_dir().join(oxyde_common::contract::DEBLOAT_EXE).is_file(),
        actions: Some((db_install, db_uninstall)),
        bulk: false, // changes system behaviour: only on request, never as part of "Tout activer"
        glyph: icon::SHIELD,
    },
    Plugin {
        name: "rust-cleanup",
        label: "Nettoyage",
        slug: "nettoyage",
        desc: "Libère de l'espace : fichiers temporaires, caches, Corbeille.",
        info: Info {
            brings: &["Libère de l'espace disque : fichiers temporaires, caches et Corbeille", "Chaque élément affiche sa taille avant d'être nettoyé"],
            enables: &["Un programme de nettoyage, lancé seulement depuis la page du module", "Ni service ni tâche planifiée : rien ne tourne en arrière-plan"],
            replaces: &["Rien : le Nettoyage de disque de Windows reste en place"],
            cautions: &["Le nettoyage est définitif : les fichiers supprimés ne vont pas dans la Corbeille", "Fermez les navigateurs avant de vider leur cache"],
            undo: &["Désactiver le module supprime seulement son programme", "Les fichiers déjà nettoyés ne peuvent pas être restaurés"],
        },
        installed: || cl_dir().join("cleanup.exe").is_file(),
        actions: Some((cl_install, cl_uninstall)),
        bulk: false, // deletes files for good: only on request, never as part of "Tout activer"
        glyph: icon::DELETE,
    },
    Plugin {
        name: "rust-capture",
        label: "Capture d'écran",
        slug: "capture",
        desc: "Capture une zone de l'écran : Impr. écran ou icône à côté de l'horloge.",
        info: Info {
            brings: &["Une zone de l'écran, l'écran entier ou la fenêtre active en un geste", "Copie dans le presse-papiers ou enregistrement dans Images\\Captures d'écran", "Aucun envoi en ligne : l'image ne quitte jamais le PC"],
            enables: &["Une icône dans la zone de notification : un clic lance la sélection de zone", "Impr. écran, Ctrl+Impr. écran (écran entier), Alt+Impr. écran (fenêtre) et Win+Maj+S", "Démarrage avec Windows, en arrière-plan (quelques Mo de mémoire)"],
            replaces: &["L'outil Capture d'écran de Windows pour Impr. écran et Win+Maj+S"],
            cautions: &["Un programme reste actif pour surveiller ces raccourcis clavier", "L'icône peut se trouver dans la zone des icônes cachées de la barre des tâches"],
            undo: &["Désactiver le module arrête le programme et rend Impr. écran à Windows"],
        },
        installed: || cap_dir().join(oxyde_common::contract::CAPTURE_EXE).is_file(),
        actions: Some((cap_install, cap_uninstall)),
        bulk: false, // an extra: never part of "Tout activer"
        glyph: icon::CAMERA,
    },
    Plugin {
        name: "rust-photos",
        label: "Photos",
        slug: "photos",
        desc: "Visionneuse d'images ultra légère pour ouvrir vos photos instantanément.",
        info: Info {
            brings: &["Une visionneuse d'images très légère : JPEG, PNG, GIF animé, WebP, HEIC, TIFF, BMP", "Zoom, rotation, plein écran, images précédente et suivante du dossier", "L'aperçu par la barre d'espace est déjà inclus dans Oxyde Fichiers"],
            enables: &["Oxyde Photos proposé dans « Ouvrir avec » pour les images", "Un raccourci « Oxyde Photos » dans le menu Démarrer", "Oxyde Fichiers ouvre les images dans Oxyde Photos"],
            replaces: &["Rien : l'application Photos de Windows reste en place"],
            cautions: &["Windows 11 interdit de choisir l'application par défaut à votre place", "Pour la choisir : bouton « Choisir dans Windows » de la page du module"],
            undo: &["Désactiver le module retire l'inscription, le raccourci et le fichier", "Si elle était l'application par défaut, Windows demandera laquelle utiliser"],
        },
        installed: || photos_dir().join("oxyde-photos.exe").is_file(),
        actions: Some((photos_install, photos_uninstall)),
        bulk: false, // an extra: never part of "Tout activer"
        glyph: icon::PICTURE,
    },
];

static BUSY: AtomicBool = AtomicBool::new(false);
static JOB: AtomicUsize = AtomicUsize::new(usize::MAX); // what BUSY is working on: plugin index, or PLUGINS.len() = rollback
static INSTALLED: [AtomicBool; PLUGINS.len()] = [const { AtomicBool::new(false) }; PLUGINS.len()];
fn refresh() {
    for (p, f) in PLUGINS.iter().zip(&INSTALLED) {
        f.store((p.installed)(), Relaxed);
    }
    // not only « is it there » but « does it work »: what the analysis finds wrong is shown on the module's page
    let found: Vec<Option<String>> = PLUGINS.iter().zip(&INSTALLED).map(|(p, f)| if f.load(Relaxed) { module_problem(p.name) } else { None }).collect();
    *PROBLEMS.lock_safe() = found;
}

static PROBLEMS: Mutex<Vec<Option<String>>> = Mutex::new(Vec::new());

fn module_problem(name: &str) -> Option<String> {
    match name {
        "rust-explorer" => rx_problem(),
        _ => None,
    }
}
// Initialized when the window opens. Refreshing installed state preserves the user's checkbox choices.
static SELECTED: [AtomicBool; PLUGINS.len()] = [const { AtomicBool::new(false) }; PLUGINS.len()];
static MSG: Mutex<(String, bool)> = Mutex::new((String::new(), true));

/// Preview (OXYDE_PREVIEW_APP): every setting file is read from and written to a scratch folder (OXYDE_CFG_DIR, else a folder in
/// %TEMP%), never to the real %ProgramData%\\Oxyde or %APPDATA%. The folder is seeded with a few non-default values, so the
/// captures show both states of the controls. Runs before anything reads a setting.
fn redirect_config() {
    let dir = env::var_os("OXYDE_CFG_DIR").map(PathBuf::from).unwrap_or_else(|| env::temp_dir().join("oxyde-preview-cfg"));
    let _ = fs::remove_dir_all(&dir);
    let (pd, ad) = (dir.join("pd"), dir.join("appdata"));
    // single-threaded here: nothing else reads the environment yet
    unsafe {
        env::set_var("ProgramData", &pd);
        env::set_var("APPDATA", &ad);
    }
    let put = |p: PathBuf, text: &str| {
        let _ = fs::create_dir_all(p.parent().unwrap());
        let _ = fs::write(p, text);
    };
    put(ad.join("rtaskmgr").join("settings.ini"), "view=1\nquit_on_close=1\nalert_cpu=1|80\nalert_gpu=0|90\nalert_ram=1|95\n");
    put(ad.join("rust-explorer").join("group-by-date"), "1");
}

fn main() {
    oxyde_common::guard::install_panic_hook("oxyde");
    let args: Vec<String> = env::args().skip(1).collect();
    let page = start_page(&args); // `--page accueil|reglages|<module>`: the window opens on that page
    if !args.is_empty() && page.is_none() {
        std::process::exit(cli(&args));
    }
    // OXYDE_PREVIEW_APP: the application mode with simulated data, to look at the pages (tools/capture-arriere-plan.ps1): nothing acts
    let preview = env::var_os("OXYDE_PREVIEW_APP").is_some();
    if preview {
        redirect_config();
    }
    refresh();
    PREVIEW.store(preview, Relaxed);
    let mode = if preview { Mode::App } else { env::current_exe().map_or(Mode::Setup, |e| mode_for(&e, &program_files())) };
    if mode == Mode::App && !preview && ui::tray::hand_over(page) {
        return;
    }
    ui::set_mode(mode, if mode == Mode::Setup { offer_now() } else { (Offer::Install, None) });
    if let Some(p) = page {
        ui::set_start_page(p);
    }
    unsafe {
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        let hi = GetModuleHandleW(null());
        let cls = wide("Oxyde");
        // the Oxyde icon (resource 1 of app.rc) for the class; the window gets its big and small ones below
        oxyde_common::win::Class::new("Oxyde", Some(proc)).icon(oxyde_common::win::app_icon(GetSystemMetrics(SM_CXICON))).register();
        let s = ui::scale();
        const WIN_W_PX: f32 = ui::WIN_W;
        const WIN_H_PX: f32 = ui::WIN_H;
        let style = WS_OVERLAPPEDWINDOW; // redimensionnable et agrandissable
        let mut r = RECT { left: 0, top: 0, right: (WIN_W * s).round() as i32, bottom: (WIN_H * s).round() as i32 };
        AdjustWindowRect(&mut r, style, 0);
        let title = wide("Oxyde");
        let hwnd = CreateWindowExW(0, cls.as_ptr(), title.as_ptr(), style | WS_VISIBLE, CW_USEDEFAULT, CW_USEDEFAULT, r.right - r.left, r.bottom - r.top, null_mut(), null_mut(), hi, null());
        if mode == Mode::App && !preview {
            ui::tray::install(hwnd);
            sweep();
            sync_modules(); // a new Oxyde.exe: the enabled modules follow, without switching them off and on
            update_ui::init();
            if update_ui::check_on() {
                update_ui::check(hwnd, false);
            }
        }
        ui::set_hwnd(hwnd);
        oxyde_common::win::set_window_icons(hwnd);
        ui::theme_window(hwnd);
        oxyde_common::frame::extend(hwnd); // plus de barre de titre Windows : la rangée du haut est la nôtre
        oxyde_common::frame::fit_client(hwnd, (WIN_W_PX * s).round() as i32, (WIN_H_PX * s).round() as i32);
        if preview {
            ui::preview_setup(hwnd);
        }
        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn module_texts_are_short_bullets() {
        let long = |s: &str| s.chars().count() > 90;
        for p in PLUGINS {
            assert!(!long(p.desc), "{} : desc trop longue", p.name);
            let i = &p.info;
            assert!(!i.brings.is_empty() && !i.undo.is_empty(), "{} : rien à dire d'essentiel", p.name);
            for l in i.brings.iter().chain(i.enables).chain(i.replaces).chain(i.cautions).chain(i.undo) {
                assert!(!long(l), "{} : ligne de plus de 90 caractères : {l}", p.name);
            }
        }
    }

    /// "Tout activer" on a bare system: every bulk module is added, and once the switches match what is installed there is nothing
    /// left to do (the window must then show them all active).
    #[test]
    fn enable_all_adds_the_bulk_modules_then_nothing() {
        let rows: Vec<usize> = ui::rows().collect();
        let name = |n: &str| PLUGINS.iter().position(|p| p.name == n).unwrap();
        let bulk = |i: usize| PLUGINS[i].bulk;
        let (rm, add) = plan(&rows, |_| false, bulk);
        assert!(rm.is_empty());
        assert!(add.contains(&name(RUST_EXPLORER)), "rust-explorer fait partie de « Tout activer »");
        assert!(!add.contains(&name("debloat")) && !add.contains(&name("rust-explorer-app")), "les modules sur demande en sont exclus");
        // once installed, the plan is empty
        let (rm2, add2) = plan(&rows, bulk, bulk);
        assert!(rm2.is_empty() && add2.is_empty());
    }

    #[test]
    fn confirmation_sections_are_never_empty() {
        let name = |n: &str| PLUGINS.iter().position(|p| p.name == n).unwrap();
        let single = ui::plan_groups(&[], &[name(RUST_EXPLORER)]);
        let secs: Vec<_> = single.iter().filter_map(|g| if let ui::Group::Card { sec, .. } = g { Some(*sec) } else { None }).collect();
        assert_eq!(secs, vec![ui::Sec::Brings, ui::Sec::Enables, ui::Sec::Replaces, ui::Sec::Caution, ui::Sec::Undo]);
        let multi = ui::plan_groups(&[name("debloat")], &[name("rtaskmgr-win32"), name(RUST_EXPLORER)]);
        assert!(multi.iter().filter(|g| matches!(g, ui::Group::Module(..))).count() == 3);
        for g in single.iter().chain(&multi) {
            if let ui::Group::Card { items, .. } = g {
                assert!(!items.is_empty());
            }
        }
    }
}
