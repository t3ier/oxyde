//! L'aperçu (OXYDE_PREVIEW_APP) et son scénario.
use super::*;

/// Un journal simulé pour les pages de progression et de résultat : `fail` finit un module en erreur, `running` en laisse un à mi-chemin.
pub(super) fn demo_journal(running: bool, fail: bool) {
    use std::time::{Duration as D, Instant};
    let now = Instant::now();
    let ago = |m: u64| now.checked_sub(D::from_millis(m)).unwrap_or(now);
    let step = |l: &str, st: St, t0: u64, dur: u64| StepRec { label: l.to_string(), st, t0: Some(ago(t0)), dur: (dur > 0).then(|| D::from_millis(dur)) };
    let done = |l: &str, dur: u64| step(l, St::Done, 0, dur);
    let todo = |l: &str| StepRec { label: l.to_string(), st: St::Todo, t0: None, dur: None };
    let mut explorer = ModRec {
        idx: 2,
        enable: true,
        st: if running { St::Run } else { St::Done },
        t0: Some(ago(9_000)),
        dur: (!running).then(|| D::from_millis(14_200)),
        error: None,
        steps: vec![
            done("Identification du compte de l'utilisateur", 200),
            done("Création d'un point de restauration", 1_700),
            done("Extraction des fichiers", 900),
            done("Copie de l'Explorateur", 1_100),
            done("Sauvegarde des associations de dossiers", 600),
        ],
    };
    if running {
        explorer.steps.push(step("Association des dossiers et des lecteurs", St::Run, 2_300, 0));
        for l in ["Réglage des services (InventorySvc, DoSvc, svchost)", "Création du raccourci du menu Démarrer"] {
            explorer.steps.push(todo(l));
        }
    } else {
        for l in ["Association des dossiers et des lecteurs", "Réglage des services (InventorySvc, DoSvc, svchost)", "Création du raccourci du menu Démarrer"] {
            explorer.steps.push(done(l, 1_400));
        }
    }
    let mut taskmgr = ModRec { idx: 0, enable: true, st: St::Todo, steps: vec![], t0: None, dur: None, error: None };
    if !running {
        taskmgr.st = St::Done;
        taskmgr.dur = Some(D::from_millis(11_800));
        taskmgr.steps = vec![done("Extraction des fichiers", 700), done("Copie du gestionnaire des tâches", 1_100), done("Création de la tâche planifiée", 600)];
    }
    if fail {
        taskmgr.st = St::Fail;
        taskmgr.error = Some("schtasks /create : Accès refusé. (retour arrière automatique terminé)".to_string());
        if let Some(l) = taskmgr.steps.last_mut() {
            l.st = St::Fail;
        }
    }
    *progress::PROGRESS.lock_safe() = vec![explorer, taskmgr];
}

/// Met la fenêtre sur la page de OXYDE_PREVIEW_PAGE (accueil, restauration, debloat, nettoyage, confirm-nettoyage, explorateur, fichiers, taches, reglages,
/// confirm, confirm-one, confirm-multi, confirm-off, confirm-rollback, progress, done, done-error, remove-progress,
/// remove-done, setup, setup-update, drop) avec des modules simulés. OXYDE_PREVIEW_ON (liste de pages) choisit les modules
/// activés ; OXYDE_PREVIEW_SCROLL, _HOVER et _FOCUS posent un défilement, un survol et un focus clavier. Ne lit que l'état du système, n'écrit rien.
pub(crate) unsafe fn preview_setup(hwnd: HWND) {
    let on = env::var("OXYDE_PREVIEW_ON").unwrap_or_else(|_| "taches".to_string());
    for (i, f) in INSTALLED.iter().enumerate() {
        f.store(on == "all" || on.split(',').any(|s| s.trim() == PLUGINS[i].slug), Relaxed);
    }
    let g = |name: &str, on: bool, desc: &str| DbGroup {
        name: name.into(),
        on,
        desc: desc.into(),
        gain: "Moins de processus en arrière-plan et moins d'envois réseau.".into(),
        changes: vec!["Service DiagTrack désactivé : télémétrie".into(), "Recall désactivé".into(), "Edge hors de la mémoire une fois fermé".into()],
        warns: vec!["Edge affiche « géré par votre organisation ».".into(), "Recall n'est plus disponible.".into()],
    };
    let it = |id: &str, cat: &str, order: u8, title: &str, change: &str, risk: u8, on: bool| crate::install::DbItem { id: id.into(), cat: cat.into(), order, title: title.into(), change: change.into(), why: "réduit l'envoi de données à Microsoft".into(), risk, in_place: on, gain: "Moins de processus et d'envois réseau.".into(), warn: format!("Propre à {title} : rien d'autre ne s'arrête.") };
    *debloat_ui::DB_ITEMS.lock_safe() = vec![
        it("base:s:DiagTrack", "Télémétrie et confidentialité", 0, "Expériences utilisateur connectées et télémétrie", "Service DiagTrack : démarrage « auto » → désactivé", 0, true),
        it("base:r:0", "Télémétrie et confidentialité", 0, "Télémétrie au minimum", "AllowTelemetry : (absent) → 0 (HKLM)", 0, false),
        it("base:r:2", "Télémétrie et confidentialité", 0, "Recall désactivé", "DisableAIDataAnalysis : (absent) → 1 (HKLM)", 0, false),
        it("interface:r:1", "Interface de Windows", 1, "Bouton Conversation retiré de la barre", "TaskbarMn : 1 → 0 (HKCU)", 0, false),
        it("widgets:r:0", "Widgets", 1, "Le panneau Widgets (actualités, météo, publicités) est désactivé", "AllowNewsAndInterests : (absent) → 0 (HKLM)", 0, false),
        it("widgets:r:2", "Widgets", 1, "Le bouton Widgets disparaît de la barre", "TaskbarDa : 1 → 0 (HKCU)", 0, false),
        it("edge:r:3", "Microsoft Edge", 2, "Barre latérale d'Edge désactivée", "HubsSidebarEnabled : (absent) → 0 (HKLM)", 1, false),
        it("services:s:UPnPHost", "Services inutiles", 4, "Découverte UPnP", "Service upnphost : démarrage « manuel » → désactivé", 1, false),
        it("defender:all", "Sécurité (réduit la protection)", 7, "Exclure de l'analyse les dossiers de compilation et de jeux", "Exclusions de Defender : caches, bibliothèques Steam et Epic", 2, false),
    ];
    debloat_ui::DB_SEL.lock_safe().push("base:r:0".into());
    debloat_ui::DB_SEL.lock_safe().push("base:s:DiagTrack".into()); // en place : sera rétabli
    debloat_ui::preview_open(&["Télémétrie et confidentialité", "Widgets"]);
    *DB_GROUPS.lock_safe() = vec![
        g("base", true, "Désactive la télémétrie, les publicités et le suivi."),
        g("updaters", false, "Coupe les mises à jour automatiques de logiciels tiers."),
        g("background", false, "Empêche les applications de tourner en arrière-plan."),
        g("privacy", false, "Une vingtaine de réglages de plus : envois à Microsoft et suivi."),
        g("interface", false, "Suggestions et fonctions IA retirées."),
        g("widgets", false, "Panneau Widgets désactivé, rien n'est remplacé."),
        g("edge", false, "Barre latérale, recommandations et envois d'Edge désactivés."),
        g("gaming", false, "Pas de capture en arrière-plan, réseau non bridé."),
        g("services", false, "Services rarement utiles désactivés."),
        g("tasks", false, "Tâches planifiées de télémétrie désactivées."),
        g("defender", false, "Exclut des dossiers de l'analyse de Microsoft Defender."),
        g("vbs", false, "Désactive la sécurité basée sur la virtualisation."),
    ];
    let cl = |id: &str, cat: &str, order: u8, title: &str, risk: u8, bytes: u64, files: u64| crate::install::ClItem { id: id.into(), cat: cat.into(), order, title: title.into(), detail: "%TEMP% : les fichiers modifiés depuis moins de 24 heures restent.".into(), risk, bytes, files };
    *nettoyage_ui::CL_ITEMS.lock_safe() = vec![
        cl("temp:user", "Fichiers temporaires", 0, "Dossier temporaire de l'utilisateur", 0, 412 * 1024 * 1024, 3_120),
        cl("temp:thumbs", "Fichiers temporaires", 0, "Cache des miniatures", 0, 85 * 1024 * 1024, 14),
        cl("temp:shaders", "Fichiers temporaires", 0, "Caches de shaders graphiques", 1, 1_300_000_000, 220),
        cl("win:update", "Windows", 1, "Fichiers de mise à jour déjà téléchargés", 1, 2_400_000_000, 96),
        cl("win:recycle", "Windows", 1, "Corbeille", 1, 43 * 1024 * 1024, 37),
        cl("web:edge", "Navigateurs (fermez-les avant)", 2, "Cache de Microsoft Edge", 0, 640 * 1024 * 1024, 5_870),
    ];
    let page = env::var("OXYDE_PREVIEW_PAGE").unwrap_or_default();
    let pos = |n: &str| PLUGINS.iter().position(|p| p.name == n).unwrap_or(0);
    if let Some(StartPage::Module(slug)) = page_named(&page) {
        PAGE.set(PLUGINS.iter().position(|p| p.slug == slug).map_or(Page::Home, Page::Module));
    }
    match page.as_str() {
        "reglages" | "options" => PAGE.set(Page::Settings),
        "restauration" => {
            let p = |seq, date: &str, desc: &str| crate::install::restore::Point { seq, date: date.into(), desc: desc.into() };
            *restauration_ui::POINTS.lock_safe() = Some(Ok(vec![p(14, "2026-12-17 09:22", "Oxyde"), p(13, "2026-12-10 18:04", "Windows Update"), p(12, "2026-12-02 08:15", "Installation d'un pilote")]));
            *restauration_ui::PROTECTED.lock_safe() = Some(true);
            PAGE.set(Page::Restore);
        }
        "confirm" => {
            sync_selection();
            SELECTED[pos("rust-explorer")].store(true, Relaxed);
            ask_plan(hwnd);
        }
        "confirm-one" => {
            sync_selection();
            SELECTED[pos("rtaskmgr-win32")].store(true, Relaxed);
            ask_plan(hwnd);
        }
        "confirm-multi" => {
            INSTALLED.iter().for_each(|f| f.store(false, Relaxed));
            sync_selection();
            ready().for_each(|i| SELECTED[i].store(true, Relaxed));
            ask_plan(hwnd);
        }
        "confirm-off" => {
            sync_selection();
            SELECTED[pos("rtaskmgr-win32")].store(false, Relaxed);
            ask_plan(hwnd);
        }
        "confirm-rollback" => dialog_remove(),
        "confirm-debloat" => {
            PAGE.set(Page::Module(pos("debloat")));
            open_debloat_group(4);
        }
        "confirm-nettoyage" => {
            PAGE.set(Page::Module(pos("rust-cleanup")));
            let mut sel = nettoyage_ui::CL_SEL.lock_safe();
            sel.extend(["temp:user".to_string(), "win:update".to_string()]);
            drop(sel);
            nettoyage_ui::ask_clean();
        }
        "debloat-infos" | "debloat-attention" => {
            PAGE.set(Page::Module(pos("debloat")));
            open_debloat_text(6, page == "debloat-attention");
        }
        "progress" | "remove-progress" => {
            demo_journal(true, false);
            REMOVING_ALL.set(page == "remove-progress");
            PAGE.set(Page::Working);
            SetTimer(hwnd, 1, TIMER_MS, None);
        }
        "done" | "done-error" | "remove-done" => {
            let fail = page == "done-error";
            demo_journal(false, fail);
            REMOVING_ALL.set(page == "remove-done");
            *MSG.lock_safe() = if fail {
                ("Erreur : Gestionnaire des tâches: schtasks /create : Accès refusé. Activé : Explorateur.".to_string(), false)
            } else if page == "remove-done" {
                ("Oxyde a été supprimé.".to_string(), true)
            } else {
                ("Activé : Explorateur, Gestionnaire des tâches.".to_string(), true)
            };
            JFAIL.set(fail);
            PAGE.set(Page::Done);
        }
        "setup" | "setup-update" => {
            PAGE.set(Page::Setup);
            OFFER.set(if page == "setup" { Offer::Install } else { Offer::Update(Relation::Newer) });
            OLD_VERSION.set("0.8.0".to_string());
        }
        _ => {}
    }
    preview_script(hwnd);
    if let Some(v) = env::var("OXYDE_PREVIEW_SCROLL").ok().and_then(|v| v.parse::<f32>().ok()) {
        SCROLL.set(v);
    }
    HOVER.set(env::var("OXYDE_PREVIEW_HOVER").ok().and_then(|v| v.parse().ok()));
    if let Some(i) = env::var("OXYDE_PREVIEW_FOCUS").ok().and_then(|v| v.parse::<usize>().ok()) {
        FOCUS.set(Some(i));
        KEYS.set(true);
    }
    InvalidateRect(hwnd, null(), 0);
}

// ---- scénario d'aperçu : de vrais messages au wndproc ----

/// Une entrée du scénario : un clic (px logiques), une touche (code VK) ou un cran de molette.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Step {
    Click(f32, f32),
    Move(f32, f32),
    Key(u16),
    Wheel(i16),
}

pub(super) static SCRIPTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
thread_local! { pub(super) static SCRIPT: RefCell<Vec<Step>> = const { RefCell::new(Vec::new()) }; }

pub(super) fn vk_named(n: &str) -> Option<u16> {
    Some(match n.trim().to_ascii_lowercase().as_str() {
        "tab" => VK_TAB,
        "enter" | "entree" => VK_RETURN,
        "space" | "espace" => VK_SPACE,
        "esc" | "echap" => VK_ESCAPE,
        "up" | "haut" => VK_UP,
        "down" | "bas" => VK_DOWN,
        "left" | "gauche" => VK_LEFT,
        "right" | "droite" => VK_RIGHT,
        "pgup" => VK_PRIOR,
        "pgdn" => VK_NEXT,
        "home" => VK_HOME,
        "end" => VK_END,
        _ => return None,
    })
}

/// Lit `OXYDE_PREVIEW_CLICK` (« x,y;x,y » en px logiques), `OXYDE_PREVIEW_MOVE` (« x,y »), `OXYDE_PREVIEW_KEYS` (« tab,down,enter »)
/// et `OXYDE_PREVIEW_WHEEL` (crans, négatif = vers le bas) ; dans cet ordre : déplacement, clics, touches, molette.
pub(super) fn parse_script(mv: &str, click: &str, keys: &str, wheel: &str) -> Vec<Step> {
    let xy = |t: &str| {
        let (a, b) = t.split_once(',')?;
        Some((a.trim().parse::<f32>().ok()?, b.trim().parse::<f32>().ok()?))
    };
    let mut v: Vec<Step> = mv.split(';').filter_map(xy).map(|(x, y)| Step::Move(x, y)).collect();
    v.extend(click.split(';').filter_map(xy).map(|(x, y)| Step::Click(x, y)));
    v.extend(keys.split(',').filter_map(vk_named).map(Step::Key));
    v.extend(wheel.split(',').filter_map(|t| t.trim().parse::<i16>().ok()).map(Step::Wheel));
    v
}

pub(super) unsafe fn preview_script(hwnd: HWND) {
    let e = |n: &str| env::var(n).unwrap_or_default();
    let v = parse_script(&e("OXYDE_PREVIEW_MOVE"), &e("OXYDE_PREVIEW_CLICK"), &e("OXYDE_PREVIEW_KEYS"), &e("OXYDE_PREVIEW_WHEEL"));
    if !v.is_empty() {
        SCRIPTED.store(v.iter().any(|s| matches!(s, Step::Move(..) | Step::Click(..))), Relaxed);
        SCRIPT.set(v);
        SetTimer(hwnd, 2, 250, None); // laisse le premier dessin remplir les zones cliquables
    }
}

pub(super) fn mk_lparam(x: f32, y: f32) -> LPARAM {
    let s = SCALE.get();
    (((y * s) as i32 as u16 as isize) << 16) | ((x * s) as i32 as u16 as isize)
}

/// Envoie l'étape suivante au wndproc par `SendMessageW`, comme le ferait le système.
pub(super) unsafe fn script_step(hwnd: HWND) {
    let step = SCRIPT.with_borrow_mut(|s| if s.is_empty() { None } else { Some(s.remove(0)) });
    let Some(step) = step else {
        KillTimer(hwnd, 2);
        return;
    };
    match step {
        Step::Move(x, y) => {
            SendMessageW(hwnd, WM_SETCURSOR, hwnd as usize, HTCLIENT as isize);
            SendMessageW(hwnd, WM_MOUSEMOVE, 0, mk_lparam(x, y));
        }
        Step::Click(x, y) => {
            let lp = mk_lparam(x, y);
            SendMessageW(hwnd, WM_MOUSEMOVE, 0, lp);
            SendMessageW(hwnd, WM_LBUTTONDOWN, 1, lp);
            SendMessageW(hwnd, WM_LBUTTONUP, 0, lp);
        }
        Step::Key(vk) => {
            SendMessageW(hwnd, WM_KEYDOWN, vk as usize, 0);
        }
        Step::Wheel(n) => {
            SendMessageW(hwnd, WM_MOUSEWHEEL, ((n as i32 * 120) as i16 as u16 as usize) << 16, 0);
        }
    }
    InvalidateRect(hwnd, null(), 0);
}
