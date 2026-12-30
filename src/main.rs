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
use oxyde_common as i18n;
mod boost;
mod cli;
mod install;
mod pages;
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
    module: bool,        // un module (réglages de Windows, toujours là) ; sinon une application (Installer / Désinstaller)
    desc: &'static str, // one line, shown on the home page and in the confirmation
    info: Info,
    installed: fn() -> bool,
    actions: Option<(fn() -> Result<(), String>, fn() -> Result<(), String>)>, // (install, uninstall); None = stub
    glyph: &'static str, // Segoe Fluent Icons (design::icon)
    icon: u16,           // l'icône d'une application (ressource d'app.rc) ; 0 pour un module, qui n'a que son symbole
}
const PLUGINS: &[Plugin] = &[
    Plugin {
        name: "acceleration",
        label: "Accélération Windows",
        slug: "acceleration",
        module: true,
        desc: "Services arrêtés à la demande, réglages de vitesse et cache mémoire.",
        info: Info {
            brings: &["Des services arrêtés le temps voulu, un par un", "Réglages au choix : mises à jour tierces, arrière-plan, Defender, VBS", "Vider le cache mémoire d'un clic"],
            enables: &["Chaque réglage se choisit dans la page du module"],
            replaces: &["Rien : aucune application de Windows n'est remplacée"],
            cautions: &["Les exclusions Defender et la désactivation de VBS réduisent la sécurité"],
            undo: &["« Annuler tous les réglages » rétablit les services et les réglages appliqués"],
        },
        installed: || boost_dir().join(oxyde_common::contract::DEBLOAT_EXE).is_file(),
        actions: Some((boost_install, boost_uninstall)),
        glyph: icon::DIAGNOSTIC,
        icon: 0,
    },
    Plugin {
        name: "debloat",
        label: "Débloat",
        slug: "debloat",
        module: true,
        desc: "Désactive télémétrie, Recall et publicités.",
        info: Info {
            brings: &["Moins de télémétrie, de publicités et de tâches en arrière-plan", "Recall et l'arrière-plan d'Edge désactivés", "Chaque action indique ce qui démontre son effet"],
            enables: &["Des stratégies de registre (Recall, publicités, Edge)", "Aucune application n'est supprimée"],
            replaces: &["Services désactivés : télémétrie, cartes hors connexion"],
            cautions: &["Edge affichera « géré par votre organisation »", "Il modifie des services et des stratégies : à appliquer en connaissance de cause"],
            undo: &["Les anciennes valeurs sont enregistrées : chaque action se rétablit"],
        },
        installed: || db_dir().join(oxyde_common::contract::DEBLOAT_EXE).is_file(),
        actions: Some((db_install, db_uninstall)),
        glyph: icon::SHIELD,
        icon: 0,
    },
    Plugin {
        name: "rust-cleanup",
        label: "Nettoyage",
        slug: "nettoyage",
        module: true,
        desc: "Libère de l'espace : fichiers temporaires, caches, Corbeille.",
        info: Info {
            brings: &["Libère de l'espace disque : fichiers temporaires, caches et Corbeille", "Chaque élément affiche sa taille avant d'être nettoyé"],
            enables: &["Un programme de nettoyage, lancé seulement depuis la page du module", "Ni service ni tâche planifiée : rien ne tourne en arrière-plan"],
            replaces: &["Rien : le Nettoyage de disque de Windows reste en place"],
            cautions: &["Le nettoyage est définitif : les fichiers supprimés ne vont pas dans la Corbeille", "Fermez les navigateurs avant de vider leur cache"],
            undo: &["Les fichiers nettoyés ne peuvent pas être restaurés"],
        },
        installed: || cl_dir().join("cleanup.exe").is_file(),
        actions: Some((cl_install, cl_uninstall)),
        glyph: icon::DELETE,
        icon: 0,
    },
    Plugin {
        name: "rust-capture",
        label: "Capture d'écran",
        slug: "capture",
        module: false,
        desc: "Capture une zone de l'écran : Impr. écran ou icône à côté de l'horloge.",
        info: Info {
            brings: &["Une zone de l'écran, l'écran entier ou la fenêtre active en un geste", "Copie dans le presse-papiers ou enregistrement dans Images\\Captures d'écran", "Aucun envoi en ligne : l'image ne quitte jamais le PC"],
            enables: &["Une icône dans la zone de notification : un clic lance la sélection de zone", "Impr. écran, Ctrl+Impr. écran (écran entier), Alt+Impr. écran (fenêtre) et Win+Maj+S", "Démarrage avec Windows, en arrière-plan (quelques Mo de mémoire)"],
            replaces: &["L'outil Capture d'écran de Windows pour Impr. écran et Win+Maj+S"],
            cautions: &["Un programme reste actif pour surveiller ces raccourcis clavier", "L'icône peut se trouver dans la zone des icônes cachées de la barre des tâches"],
            undo: &["Désinstaller arrête le programme et rend Impr. écran à Windows"],
        },
        installed: || cap_dir().join(oxyde_common::contract::CAPTURE_EXE).is_file(),
        actions: Some((cap_install, cap_uninstall)),
        glyph: icon::CAMERA,
        icon: 2,
    },
    Plugin {
        name: "diagrammes",
        label: "Diagrammes",
        slug: "diagrammes",
        module: false,
        desc: "Schémas, organigrammes, réseaux et plans, exportés en PDF ou image.",
        info: Info {
            brings: &["Des formes à glisser et des liaisons qui les suivent : organigrammes, réseaux, plans", "Plusieurs pages, export PDF, PNG et SVG, reprise d'un schéma réseau", "Des fichiers libres : ouverts et enregistrés où vous voulez"],
            enables: &["Un raccourci « Diagrammes » dans le menu Démarrer", "L'ouverture des fichiers .oxydiag"],
            replaces: &["Rien : aucune application de Windows n'est remplacée"],
            cautions: &["Un diagramme jamais enregistré est gardé en brouillon sur ce PC"],
            undo: &["Désinstaller retire le programme et le raccourci", "Vos diagrammes sont conservés"],
        },
        installed: || diagrammes_dir().join(oxyde_common::contract::DIAGRAMS_EXE).is_file(),
        actions: Some((diagrammes_install, diagrammes_uninstall)),
        glyph: icon::PAGE,
        icon: 6,
    },
    Plugin {
        name: "documents",
        label: "Documents techniques",
        slug: "documents",
        module: false,
        desc: "Documents mis en page à votre charte, exportés en PDF.",
        info: Info {
            brings: &["Un document guidé chapitre par chapitre, avec aperçu immédiat et export PDF", "Une charte graphique personnalisée par un modèle importé", "Des fichiers libres : ouverts et enregistrés où vous voulez"],
            enables: &["Un raccourci « Documents techniques » dans le menu Démarrer", "L'ouverture des fichiers .oxydoc"],
            replaces: &["Rien : aucune application de Windows n'est remplacée"],
            cautions: &["Le modèle livré est neutre : « Importer un modèle… » pose le vôtre"],
            undo: &["Désinstaller retire le programme et le raccourci", "Vos documents et votre modèle sont conservés"],
        },
        installed: || documents_dir().join(oxyde_common::contract::DOCUMENTS_EXE).is_file(),
        actions: Some((documents_install, documents_uninstall)),
        glyph: icon::PAGE,
        icon: 5,
    },
    Plugin {
        name: "rust-projets",
        label: "Gestion de projets",
        slug: "projets",
        module: false,
        desc: "Projets avec liens, notes, rappels et pièces jointes, à côté de l'horloge.",
        info: Info {
            brings: &["Des projets avec leurs liens, tâches, notes, rappels et pièces jointes", "Tous les sites d'un projet ouverts d'un coup en onglets dans Edge", "Les données restent sur le PC, sauvegardées chaque jour (7 conservées)"],
            enables: &["Une icône dans la zone de notification : un clic ouvre la fenêtre en bas à droite", "Ctrl+H, depuis n'importe quel programme, pour chercher un projet", "Démarrage avec Windows, en arrière-plan"],
            replaces: &["Rien : aucune application de Windows n'est remplacée"],
            cautions: &["Ctrl+H ne sert plus à l'Historique ni à Remplacer ailleurs (désactivable)", "Le programme contacte les sites de vos liens pour afficher leur icône", "Après « Quitter », aucun rappel jusqu'à la prochaine ouverture de session"],
            undo: &["Désinstaller retire le programme et le raccourci", "Vos projets et leurs sauvegardes sont conservés"],
        },
        installed: || pj_dir().join(oxyde_common::contract::PROJECTS_EXE).is_file(),
        actions: Some((pj_install, pj_uninstall)),
        glyph: icon::FOLDER,
        icon: 3,
    },
    Plugin {
        name: "rust-photos",
        label: "Photos",
        slug: "photos",
        module: false,
        desc: "Visionneuse d'images ultra légère pour ouvrir vos photos instantanément.",
        info: Info {
            brings: &["Une visionneuse d'images très légère : JPEG, PNG, GIF animé, WebP, HEIC, TIFF, BMP", "Zoom, rotation, plein écran, images précédente et suivante du dossier"],
            enables: &["Oxyde Photos proposé dans « Ouvrir avec » pour les images", "Un raccourci « Oxyde Photos » dans le menu Démarrer"],
            replaces: &["Rien : l'application Photos de Windows reste en place"],
            cautions: &["Windows 11 interdit de choisir l'application par défaut à votre place", "Pour la choisir : bouton « Définir par défaut » de sa page"],
            undo: &["Désinstaller retire l'inscription, le raccourci et le fichier", "Si elle était l'application par défaut, Windows demandera laquelle utiliser"],
        },
        installed: || photos_dir().join("oxyde-photos.exe").is_file(),
        actions: Some((photos_install, photos_uninstall)),
        glyph: icon::PICTURE,
        icon: 4,
    },
];

static BUSY: AtomicBool = AtomicBool::new(false);
static JOB: AtomicUsize = AtomicUsize::new(usize::MAX); // what BUSY is working on: plugin index, or PLUGINS.len() = rollback
static INSTALLED: [AtomicBool; PLUGINS.len()] = [const { AtomicBool::new(false) }; PLUGINS.len()];
fn refresh() {
    for (p, f) in PLUGINS.iter().zip(&INSTALLED) {
        f.store((p.installed)(), Relaxed);
    }
}

// Initialized when the window opens. Refreshing installed state preserves the user's checkbox choices.
static SELECTED: [AtomicBool; PLUGINS.len()] = [const { AtomicBool::new(false) }; PLUGINS.len()];
static MSG: Mutex<(String, bool)> = Mutex::new((String::new(), true));

/// Preview (OXYDE_PREVIEW_APP): every setting file is read from and written to a scratch folder (OXYDE_CFG_DIR, else a folder in
/// %TEMP%), never to the real %ProgramData%\\Oxyde or %APPDATA%. Runs before anything reads a setting.
fn redirect_config() {
    let dir = env::var_os("OXYDE_CFG_DIR").map(PathBuf::from).unwrap_or_else(|| env::temp_dir().join("oxyde-preview-cfg"));
    let _ = fs::remove_dir_all(&dir);
    let (pd, ad) = (dir.join("pd"), dir.join("appdata"));
    // single-threaded here: nothing else reads the environment yet
    unsafe {
        env::set_var("ProgramData", &pd);
        env::set_var("APPDATA", &ad);
    }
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
        ui::scan_page(); // ouverte sur un module (`--page`) : personne n'a cliqué pour lire son état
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

    #[test]
    fn every_application_has_its_own_icon() {
        let icons: Vec<u16> = PLUGINS.iter().filter(|p| !p.module).map(|p| p.icon).collect();
        let mut unique = icons.clone();
        unique.sort_unstable();
        unique.dedup();
        assert!(icons.iter().all(|&i| i > 1) && unique.len() == icons.len(), "{icons:?}");
    }

    #[test]
    fn confirmation_sections_are_never_empty() {
        let name = |n: &str| PLUGINS.iter().position(|p| p.name == n).unwrap();
        let single = ui::plan_groups(&[], &[name("acceleration")]);
        let secs: Vec<_> = single.iter().filter_map(|g| if let ui::Group::Card { sec, .. } = g { Some(*sec) } else { None }).collect();
        assert_eq!(secs, vec![ui::Sec::Brings, ui::Sec::Enables, ui::Sec::Replaces, ui::Sec::Caution, ui::Sec::Undo]);
        let multi = ui::plan_groups(&[name("debloat")], &[name("acceleration"), name("rust-photos")]);
        assert!(multi.iter().filter(|g| matches!(g, ui::Group::Module(..))).count() == 3);
        for g in single.iter().chain(&multi) {
            if let ui::Group::Card { items, .. } = g {
                assert!(!items.is_empty());
            }
        }
    }
}
