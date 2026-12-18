//! Les réglages de chaque module, dans la page du module (NAV-2) : des cartes de lignes (`widgets::Row`) construites sur
//! `oxyde_common::modcfg`, donc sur les mêmes fichiers que ceux que lisent les
//! programmes. Un nouveau module ajoute sa carte ici : jamais d'engrenage, jamais de fenêtre à part.
use oxyde_common::guard::{LockExt, ResultExt};
use crate::ui::{changed, open_debloat_group};
use crate::widgets::*;
use crate::*;
use oxyde_common::modcfg::{self, Alert, Paths};

pub(crate) fn paths() -> Paths {
    Paths::system()
}

/// Ce que les pages lisent sur le disque, une fois par changement (jamais à chaque dessin).
pub(crate) struct Snap {
    pub tm: modcfg::TaskMgr,
    pub ex: modcfg::Explorer,
    pub autostart: bool,
    /// L'explorateur est installé (la mise en cache des vignettes passe par lui).
    pub rx_exe: bool,
}

impl Snap {
    pub(crate) fn load() -> Snap {
        let p = paths();
        Snap {
            tm: modcfg::taskmgr(&p),
            ex: modcfg::explorer(&p),
            autostart: modcfg::taskmgr_autostart(),
            rx_exe: explorer_exe().is_some(),
        }
    }
}

/// Ce que le programme fait de ces réglages, en une phrase au-dessus des cartes (il relit ses fichiers, ou pas).
pub(crate) fn module_note(name: &str) -> Option<&'static str> {
    match name {
        "rust-explorer" | "rust-explorer-app" => Some("Ces réglages s'appliquent tout de suite aux fenêtres ouvertes."),
        _ => None,
    }
}

type Cards = Vec<(String, Vec<Row>)>;

/// Les cartes de réglages d'un module (hors carte « État »), dans l'ordre de la page.
pub(crate) fn module_cards(s: &Snap, name: &str) -> Cards {
    match name {
        "rtaskmgr-win32" => taskmgr(s),
        "rust-explorer" | "rust-explorer-app" => explorer(s),
        "debloat" => debloat(),
        "rust-photos" => photos(),
        "rust-capture" => capture(),
        _ => vec![],
    }
}

/// Écrit les réglages du gestionnaire des tâches (les autres lignes du fichier restent intactes).
fn tm_set(f: impl Fn(&mut modcfg::TaskMgr) + 'static) -> impl Fn(f32) + 'static {
    move |v| {
        let p = paths();
        let mut t = modcfg::taskmgr(&p);
        f(&mut t);
        let _ = v;
        modcfg::set_taskmgr(&p, &t).log_err("oxyde", "écriture des réglages du gestionnaire des tâches");
        changed();
    }
}

fn taskmgr(s: &Snap) -> Cards {
    let t = &s.tm;
    let exe = tm_dir().join(oxyde_common::contract::TASKMGR_EXE);
    let present = exe.is_file() || PREVIEW.load(Relaxed);
    let mut window = vec![
        Row::new("Quitter à la fermeture", Ctl::Switch(t.quit_on_close), tm_set(move |t| t.quit_on_close = !t.quit_on_close)).hint("Désactivé : la croix réduit le gestionnaire dans la zone de notification."),
        {
            let exe = exe.clone();
            let on = s.autostart;
            Row::switch("Lancer au démarrage de Windows", on, move |v| {
                if !modcfg::set_taskmgr_autostart(v, &exe) {
                    *MSG.lock_safe() = ("Le lancement au démarrage n'a pas pu être modifié.".to_string(), false);
                }
                changed();
            })
            .enabled(present)
            .hint(if present { "Le gestionnaire démarre dans la zone de notification." } else { "Activez d'abord le module." })
        },
        Row::new("Afficher tous les cœurs logiques", Ctl::Switch(t.cores), tm_set(move |t| t.cores = !t.cores)).hint("Page « Performances » : une grille par cœur du processeur."),
    ];
    let _ = &mut window;
    let names = [("processeur", "Processeur"), ("processeur graphique", "Processeur graphique"), ("mémoire", "Mémoire")];
    let mut alerts = Vec::new();
    for (k, (what, title)) in names.into_iter().enumerate() {
        let a: Alert = t.alerts[k];
        alerts.push(
            Row::new(format!("Alerter si le {what} est saturé").replace("le mémoire", "la mémoire"), Ctl::Switch(a.on), tm_set(move |t| t.alerts[k].on = !t.alerts[k].on))
                .hint(if k == 0 { "Au-dessus du seuil pendant 10 secondes, puis une alerte toutes les 5 minutes au plus." } else { "" }),
        );
        alerts.push(
            Row::new(format!("Seuil : {}", title.to_lowercase()), Ctl::Slider((modcfg::ALERT_MIN as f32, modcfg::ALERT_MAX as f32, 5.0), a.pct as f32, " %"), move |v| {
                let p = paths();
                let mut t = modcfg::taskmgr(&p);
                t.alerts[k].pct = (v as u8).clamp(modcfg::ALERT_MIN, modcfg::ALERT_MAX);
                modcfg::set_taskmgr(&p, &t).log_err("oxyde", "écriture des réglages du gestionnaire des tâches");
                changed();
            })
            .enabled(a.on),
        );
    }
    let sensors = vec![Row::new("Lire la température du processeur graphique en permanence", Ctl::Switch(t.gpu_temp_always), tm_set(move |t| t.gpu_temp_always = !t.gpu_temp_always)).hint("Peut réveiller la carte graphique d'un portable.")];
    let out: Cards = vec![("Fenêtre".into(), window), ("Alertes de saturation".into(), alerts), ("Capteurs".into(), sensors)];
    out
}

fn explorer(s: &Snap) -> Cards {
    let e = s.ex.clone();
    let set = move |f: fn(&mut modcfg::Explorer)| {
        move |_: f32| {
            let p = paths();
            let mut x = modcfg::explorer(&p);
            f(&mut x);
            modcfg::set_explorer(&p, &x).log_err("oxyde", "écriture des réglages de l'Explorateur");
            changed();
        }
    };
    let out: Cards = vec![
    (
        "Dossiers".into(),
        vec![
            Row::new("Dossiers avant les fichiers", Ctl::Switch(e.folders_first), set(|x| x.folders_first = !x.folders_first)),
            Row::new("Grouper par date", Ctl::Switch(e.group_by_date), set(|x| x.group_by_date = !x.group_by_date)),
        ],
    ),
    (
        "Affichage".into(),
        vec![
            Row::new("Afficher les éléments masqués", Ctl::Switch(e.show_hidden), set(|x| x.show_hidden = !x.show_hidden)),
            Row::new("Afficher les fichiers protégés du système", Ctl::Switch(e.show_system), set(|x| x.show_system = !x.show_system)),
            Row::new("Masquer les extensions des fichiers", Ctl::Switch(e.hide_ext), set(|x| x.hide_ext = !x.hide_ext)),
        ],
    ),
    (
        "Vignettes".into(),
        crate::ui::vignettes_ui::rows(e.thumb_cache_mb, s.rx_exe),
    ),
    ];
    out
}

/// L'explorateur installé, par l'un ou l'autre des deux modules qui le portent.
pub(crate) fn explorer_exe() -> Option<PathBuf> {
    [crate::install::rx_dir().join(oxyde_common::contract::EXPLORER_EXE), crate::install::files_dir().join(crate::install::FILES_EXE)].into_iter().find(|p| p.is_file())
}


/// Dit au programme de capture (le démarre au besoin) ce qu'il doit faire : 0 zone, 1 écran, 2 fenêtre, 3 dossier des captures.
fn capture_send(mode: usize) {
    use windows_sys::Win32::UI::WindowsAndMessaging::{FindWindowW, PostMessageW};
    const WM_TRIGGER: u32 = oxyde_common::contract::WM_CAPTURE_TRIGGER;
    let _ = oxyde_common::guard::spawn("oxyde", "pages#1", move || {
        let class = oxyde_common::wstr::wide(oxyde_common::contract::CAPTURE_HOST_CLASS);
        let find = || unsafe { FindWindowW(class.as_ptr(), std::ptr::null()) };
        if find().is_null() {
            let _ = oxyde_common::launch::program(&crate::install::cap_dir().join(oxyde_common::contract::CAPTURE_EXE).to_string_lossy());
        }
        for _ in 0..30 {
            let h = find();
            if !h.is_null() {
                if mode == 0 { std::thread::sleep(std::time::Duration::from_millis(250)); } // la page d'Oxyde n'est plus au premier plan
                unsafe { PostMessageW(h, WM_TRIGGER, mode, 0) };
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(100));
        }
    });
}

/// Le dossier choisi pour les captures (`%APPDATA%\\rust-capture\\folder.txt`), sinon Images\\Captures d'écran.
fn capture_folder_file() -> std::path::PathBuf {
    paths().appdata.join("rust-capture").join("folder.txt")
}

fn user_dir(sub: &str) -> std::path::PathBuf {
    std::path::PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join(sub)
}

/// Les dossiers proposés : Images\\Captures d'écran (le défaut), Documents, Bureau, Téléchargements.
fn capture_presets() -> [(&'static str, std::path::PathBuf); 4] {
    [("Images", user_dir(r"Pictures\Captures d'écran")), ("Documents", user_dir("Documents")), ("Bureau", user_dir("Desktop")), ("Téléchargements", user_dir("Downloads"))]
}

fn capture_folder() -> std::path::PathBuf {
    let chosen = std::fs::read_to_string(capture_folder_file()).ok().map(|t| std::path::PathBuf::from(t.trim().trim_matches('"'))).filter(|d| d.is_absolute());
    chosen.unwrap_or_else(|| capture_presets()[0].1.clone())
}

fn capture_set_folder(d: &std::path::Path) {
    let f = capture_folder_file();
    if let Some(p) = f.parent() {
        let _ = std::fs::create_dir_all(p);
    }
    std::fs::write(f, d.to_string_lossy().as_bytes()).log_err("oxyde", "dossier des captures");
    changed();
}

/// Le texte du presse-papiers (aucune boîte de dialogue système : la charte les exclut).
fn clipboard_text() -> Option<String> {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    unsafe {
        if OpenClipboard(std::ptr::null_mut()) == 0 {
            return None;
        }
        let mut out = None;
        let h = GetClipboardData(13 /* CF_UNICODETEXT */);
        if !h.is_null() {
            let p = GlobalLock(h) as *const u16;
            if !p.is_null() {
                let mut n = 0;
                while *p.add(n) != 0 && n < 4096 {
                    n += 1;
                }
                out = Some(String::from_utf16_lossy(std::slice::from_raw_parts(p, n)));
                GlobalUnlock(h);
            }
        }
        CloseClipboard();
        out
    }
}

fn capture() -> Cards {
    let on = crate::install::cap_dir().join(oxyde_common::contract::CAPTURE_EXE).is_file() || PREVIEW.load(Relaxed);
    let cur = capture_folder();
    let presets = capture_presets();
    let seg: Vec<String> = presets.iter().map(|p| p.0.to_string()).collect();
    let at = presets.iter().position(|p| p.1 == cur);
    let dirs: Vec<std::path::PathBuf> = presets.iter().map(|p| p.1.clone()).collect();
    vec![
        (
            "Capturer".into(),
            vec![
                Row::button("Zone de l'écran", "Capturer", Btn::Primary, || capture_send(0)).hint("Trace un rectangle, puis on annote (flèche, texte, formes, flou, étapes) avant de copier ou d'enregistrer. Clic sur l'icône, Impr. écran ou Win+Maj+S.").enabled(on),
                Row::button("Écran entier", "Capturer", Btn::Secondary, || capture_send(1)).hint("S'ouvre dans l'éditeur, prêt à copier ou enregistrer. Ctrl+Impr. écran.").enabled(on),
                Row::button("Fenêtre active", "Capturer", Btn::Secondary, || capture_send(2)).hint("Le cadre de la fenêtre au premier plan, dans l'éditeur. Alt+Impr. écran.").enabled(on),
            ],
        ),
        (
            "Enregistrement".into(),
            vec![
                Row::info("Dossier des captures", cur.display().to_string()),
                Row::new("Choisir un dossier", Ctl::Seg(seg, at), move |i| {
                    if let Some(d) = dirs.get(i as usize) {
                        capture_set_folder(d);
                    }
                }),
                Row::button("Utiliser le chemin copié", "Coller", Btn::Secondary, || {
                    if let Some(t) = clipboard_text() {
                        let d = std::path::PathBuf::from(t.trim().trim_matches('"'));
                        if d.is_absolute() && (d.is_dir() || std::fs::create_dir_all(&d).is_ok()) {
                            capture_set_folder(&d);
                        }
                    }
                })
                .hint("Copiez d'abord le chemin d'un dossier (Ctrl+Maj+C dans l'Explorateur). Il est créé s'il n'existe pas."),
                Row::button("Ouvrir le dossier", "Ouvrir", Btn::Secondary, || capture_send(3)).hint("Rien n'est envoyé en ligne.").enabled(on),
            ],
        ),
    ]
}

/// Windows 11 ne laisse à aucun programme le soin de devenir l'application par défaut : la page des Paramètres s'ouvre sur la fiche d'Oxyde Photos.
fn photos() -> Cards {
    vec![(
        "Application par défaut".into(),
        vec![Row::button("Images", "Définir par défaut", Btn::Secondary, || {
            i18n::settings::open(&format!("ms-settings:defaultapps?registeredAppUser={}", i18n::imgview::REGISTERED_NAME));
        })
        .hint("Windows réserve ce choix à l'utilisateur : choisissez Oxyde Photos pour chaque type d'image.")
        .enabled(photos_dir().join("oxyde-photos.exe").is_file() || PREVIEW.load(Relaxed))],
    )]
}

fn debloat() -> Cards {
    // les actions se cochent dans la liste du haut ; ici on annule ce qu'un groupe a appliqué
    let groups = DB_GROUPS.lock_safe().clone();
    let rows: Vec<Row> = groups
        .iter()
        .enumerate()
        .filter(|(_, g)| g.on)
        .map(|(k, g)| {
            let mut r = Row::button(crate::ui::db_label(&g.name), "Annuler", Btn::Secondary, move || open_debloat_group(k)).hint(format!("{} Rétablit les anciennes valeurs enregistrées.", g.desc.trim_end_matches('.').to_string() + "."));
            if crate::ui::db_risky(&g.name) {
                r = r.danger();
            }
            r.enabled(!BUSY.load(Relaxed))
        })
        .collect();
    if rows.is_empty() {
        return vec![];
    }
    vec![("Annuler ce qui a été appliqué".into(), rows)]
}

