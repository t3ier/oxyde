//! Les travaux : plan, démarrage, fin, application.
use super::*;

/// Ce qu'une boîte confirmée lance.
#[derive(Clone, Copy)]
pub(crate) enum Act2 {
    Apply,
    Rollback,
    SetupOlder,
    /// Télécharger et installer la dernière version publiée sur GitHub.
    Update,
    Debloat(usize, bool), // (indice du groupe dans DB_GROUPS, appliquer ?)
    DebloatItems,         // les actions cochées de la page du débloat
    Cleanup,              // les éléments cochés de la page du nettoyage (définitif)
    /// Une boîte de lecture seule (informations, effets de bord) : un seul bouton, rien à lancer.
    Info,
    EraseData,
    /// Supprimer un point de restauration (son numéro) ou tous (None) : définitif.
    RestoreDelete(Option<u32>),
}

/// Les sections de listes courtes d'une confirmation. Chacune a son titre, son icône et sa couleur d'état (la couleur ne
/// porte jamais seule le sens).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Sec {
    Brings,   // « Ce que ça apporte »
    Enables,  // « Ce qui sera activé »
    Replaces, // « Ce qui sera désactivé ou remplacé »
    Caution,  // « Attention »
    Alert,    // « Attention », pour ce qui ne se défait pas
    Undo,     // « Retour arrière »
    Back,     // « Ce qui reviendra »
}

impl Sec {
    pub(crate) fn title(self) -> &'static str {
        match self {
            Sec::Brings => "Ce que ça apporte",
            Sec::Enables => "Ce qui sera activé",
            Sec::Replaces => "Ce qui sera désactivé ou remplacé",
            Sec::Caution | Sec::Alert => "Attention",
            Sec::Undo => "Retour arrière",
            Sec::Back => "Ce qui reviendra",
        }
    }
    pub(super) fn glyph(self) -> &'static str {
        match self {
            Sec::Brings => icon::CHECK,
            Sec::Enables => icon::ADD,
            Sec::Replaces => icon::REMOVE,
            Sec::Caution | Sec::Alert => icon::WARNING,
            Sec::Undo | Sec::Back => icon::UNDO,
        }
    }
    pub(super) fn color(self) -> u32 {
        match self {
            Sec::Brings => design::succes(),
            Sec::Enables => design::info(),
            Sec::Replaces => design::texte_2(),
            Sec::Caution => design::alerte(),
            Sec::Alert => design::erreur(),
            Sec::Undo | Sec::Back => design::atone(),
        }
    }
}

/// Un bloc d'une boîte de confirmation.
#[derive(Clone, Debug)]
pub(crate) enum Group {
    /// L'en-tête d'un module (plusieurs modules dans une boîte).
    Module(usize, bool),
    Para(String),
    /// Une liste d'éléments courts sous un titre.
    Card { sec: Sec, title: String, items: Vec<String> },
}

impl Group {
    pub(crate) fn card(sec: Sec, items: &[&str]) -> Group {
        Group::Card { sec, title: sec.title().to_string(), items: items.iter().map(|s| s.to_string()).collect() }
    }
}

impl std::fmt::Debug for Act2 {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("Act2")
    }
}

/// Ce que l'activation et la désactivation de `add` / `rm` montrent, section par section. Un module : tout ce qu'il apporte,
/// active, remplace, les points de vigilance et le retour arrière. Plusieurs : un en-tête par module avec ce qu'il remplace et ce
/// qu'il faut surveiller, puis le retour arrière.
pub(crate) fn plan_groups(rm: &[usize], add: &[usize]) -> Vec<Group> {
    let single = rm.len() + add.len() == 1;
    let mut g = Vec::new();
    for &i in rm {
        let inf = &PLUGINS[i].info;
        if !single {
            g.push(Group::Module(i, false));
        }
        g.push(Group::card(Sec::Back, inf.undo));
    }
    for &i in add {
        let inf = &PLUGINS[i].info;
        if !single {
            g.push(Group::Module(i, true));
        }
        let mut sections = vec![(Sec::Replaces, inf.replaces), (Sec::Caution, inf.cautions)];
        if single {
            sections = vec![(Sec::Brings, inf.brings), (Sec::Enables, inf.enables), (Sec::Replaces, inf.replaces), (Sec::Caution, inf.cautions), (Sec::Undo, inf.undo)];
        }
        for (sec, items) in sections.into_iter().filter(|(_, items)| !items.is_empty()) {
            g.push(Group::card(sec, items));
        }
    }
    if !add.is_empty() {
        if !single {
            g.push(Group::card(Sec::Undo, &["Chaque module se désactive séparément depuis sa page", "Les valeurs d'origine sont sauvegardées avant chaque changement"]));
        }
        g.push(Group::Para("Un point de restauration est créé si la protection du système est activée.".to_string()));
    }
    g
}

#[derive(Clone)]
pub(crate) struct Dialog {
    pub(super) title: String,
    pub(super) sub: String,
    pub(super) groups: Vec<Group>,
    pub(super) ok: String,
    pub(super) danger: bool,
    pub(super) act: Act2,
}
thread_local! { pub(crate) static DIALOG: RefCell<Option<Dialog>> = const { RefCell::new(None) }; }

/// La zone cliquable sous la souris (indice dans les zones du dernier dessin). Une boîte ouverte ne laisse passer que ses
/// zones ; pendant un travail rien ne répond.
pub(super) fn hit_at(x: f32, y: f32) -> Option<usize> {
    if BUSY.load(Relaxed) && !DIALOG.with_borrow(|d| d.is_some()) {
        return None;
    }
    let from = MODAL.get().unwrap_or(0);
    HITS.with_borrow(|h| (from..h.len()).rev().find(|&i| contains(h[i].r, x, y)))
}

pub(super) fn mouse_xy(lp: isize) -> (f32, f32) {
    let s = SCALE.get();
    (((lp & 0xFFFF) as i16 as f32) / s, (((lp >> 16) & 0xFFFF) as i16 as f32) / s)
}

/// Fin d'un travail de fond : libère `BUSY` et prévient la fenêtre, y compris si le travail a paniqué (sinon l'interface resterait
/// figée et la fermeture refusée pour toujours).
pub(crate) struct JobEnd {
    pub(crate) hwnd: isize,
    pub(crate) msg: u32,
    pub(crate) wparam: usize,
}

impl Drop for JobEnd {
    fn drop(&mut self) {
        BUSY.store(false, Relaxed);
        unsafe { PostMessageW(self.hwnd as HWND, self.msg, self.wparam, 0) };
    }
}

thread_local! {
    /// La part de la barre de l'écran d'installation telle que dessinée : elle rattrape la part réelle image par image.
    pub(crate) static SHOWN_FRAC: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// Un pas d'animation vers `target` : jamais en arrière, sans à-coup quand une étape en finit plusieurs d'un coup.
pub(crate) fn ease_fraction(shown: f32, target: f32) -> f32 {
    if target <= shown { shown } else { (shown + (target - shown) * 0.12).max(shown + 0.0005).min(target) }
}

/// Lance `job` hors du fil de l'interface ; son Ok/Err devient le message et la page de résultat suit.
pub(crate) fn start(hwnd: HWND, which: usize, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
    JOB.store(which, Relaxed);
    BUSY.store(true, Relaxed);
    REMOVING_ALL.set(which == PLUGINS.len());
    progress::reset();
    JSCROLL.set(0.0);
    MSG.lock_safe().0.clear();
    HOVER.set(None);
    FOCUS.set(None);
    PAGE.set(Page::Working);
    unsafe {
        SetTimer(hwnd, 1, TIMER_MS, None); // la page de progression se redessine à mesure des étapes
        InvalidateRect(hwnd, null(), 0);
    }
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "ui#2", move || {
        let _end = JobEnd { hwnd: h, msg: WM_DONE, wparam: 0 };
        *MSG.lock_safe() = match job() {
            Ok(m) => (m, true),
            Err(e) => (format!("Erreur : {e}"), false),
        };
        refresh();
    });
}

/// Le travail est fini (WM_DONE) : la page de résultat.
pub(crate) unsafe fn finished(hwnd: HWND) {
    KillTimer(hwnd, 1);
    JSCROLL.set(0.0);
    JFAIL.set(progress::snapshot().iter().any(|m| m.st == St::Fail));
    PAGE.set(Page::Done);
    SNAP.take();
    InvalidateRect(hwnd, null(), 0);
}

/// Le bouton de l'écran d'installation : installe Oxyde ou met à jour la copie installée (install/home.rs), démarre la copie
/// installée et, en cas de réussite, ferme cette fenêtre. N'active aucun module. `older` : le retour en arrière est confirmé.
pub(super) unsafe fn setup_job(hwnd: HWND, older: bool) {
    BUSY.store(true, Relaxed);
    MSG.lock_safe().0.clear();
    HOVER.set(None);
    SHOWN_FRAC.set(0.0);
    SetTimer(hwnd, 1, TIMER_MS, None); // sans minuteur la barre ne bougeait qu'avec la souris : saccadée
    InvalidateRect(hwnd, null(), 0);
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "ui#3", move || {
        let mut end = JobEnd { hwnd: h, msg: WM_SETUP, wparam: 0 };
        let r = setup(older);
        end.wparam = r.is_ok() as usize;
        if let Err(e) = r {
            *MSG.lock_safe() = (format!("Erreur : {e}"), false);
        }
    });
}

/// Le bouton « Réparer » : le module est redéployé (comme une mise à jour), puis l'analyse est refaite.
pub(super) fn repair_module(i: usize) {
    if PREVIEW.load(Relaxed) || BUSY.swap(true, Relaxed) {
        return;
    }
    let h = main_hwnd() as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "ui#4", move || {
        let _end = JobEnd { hwnd: h, msg: WM_DB, wparam: 0 };
        let r = install_plugin(i);
        refresh();
        *MSG.lock_safe() = match r {
            Ok(_) => (format!("{} : réparé.", PLUGINS[i].label), true),
            Err(e) => (format!("Erreur : {e}"), false),
        };
    });
}

/// Le travail d'un interrupteur confirmé : désactive ce qui a été éteint (dans l'ordre inverse de l'installation), active ce qui
/// a été allumé, rien d'autre. Une étape en échec n'arrête pas les autres ; les échecs sont listés à la fin.
pub(crate) fn apply(h: isize) -> Result<String, String> {
    let (rm, add) = diff();
    // retraits en ordre inverse de l'installation
    let steps: Vec<(usize, bool)> = rm.iter().map(|&i| (i, false)).chain(add.iter().map(|&i| (i, true))).collect();
    progress::queue(&steps); // la fenêtre les liste toutes en attente, puis chaque module annonce ses vraies étapes
    let (mut added, mut removed, mut failed, mut warned) = (Vec::new(), Vec::new(), Vec::new(), false);
    for (i, enable) in steps {
        JOB.store(i, Relaxed);
        unsafe { InvalidateRect(h as HWND, null(), 0) };
        let r = if enable { install_plugin(i) } else { uninstall_plugin(i) };
        match r {
            Ok(_) => {
                warned |= !WARN.lock_safe().is_empty(); // chaque étape vide d'abord la liste
                if enable { added.push(PLUGINS[i].label) } else { removed.push(PLUGINS[i].label) }
            }
            Err(e) => failed.push(format!("{}: {e}", PLUGINS[i].label)),
        }
        refresh();
    }
    let mut done = vec![];
    if !added.is_empty() {
        done.push(format!("Activé : {}", added.join(", ")));
    }
    if !removed.is_empty() {
        done.push(format!("Désactivé : {}", removed.join(", ")));
    }
    let done = done.join(". ");
    if !failed.is_empty() {
        return Err(format!("{}.{}", failed.join("; "), if done.is_empty() { String::new() } else { format!(" {done}.") }));
    }
    let note = if warned { " Il y a des avertissements (voir %ProgramData%\\oxyde\\install.log)." } else { "" };
    Ok(format!("{done}.{note}"))
}

/// Lance un travail du débloat hors du fil de l'interface (Oxyde est déjà élevé), puis relit les groupes : la page reste où
/// elle est, le message dit comment cela s'est passé. `note` s'affiche pendant ce temps.
pub(crate) unsafe fn db_job(hwnd: HWND, note: String, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
    BUSY.store(true, Relaxed);
    *MSG.lock_safe() = (note, true);
    HOVER.set(None);
    InvalidateRect(hwnd, null(), 0);
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "ui#5", move || {
        let _end = JobEnd { hwnd: h, msg: WM_DB, wparam: 0 };
        let done = job();
        let groups = db_groups();
        *debloat_ui::DB_ITEMS.lock_safe() = db_items();
        refresh();
        let msg = match (done, &groups) {
            (Err(e), _) => (format!("Erreur : {e}"), false),
            (Ok(_), Err(e)) => (format!("Erreur : {e}"), false),
            (Ok(m), Ok(_)) => (m, true),
        };
        if let Ok(g) = groups {
            *DB_GROUPS.lock_safe() = g;
        }
        *MSG.lock_safe() = msg;
    });
}

pub(crate) unsafe fn ask(hwnd: HWND, d: Dialog) {
    DSCROLL.set(0.0);
    DIALOG.set(Some(d));
    HOVER.set(None);
    FOCUS.set(None);
    InvalidateRect(hwnd, null(), 0);
}

pub(crate) unsafe fn close_dialog(hwnd: HWND, run: bool) {
    let Some(d) = DIALOG.take() else { return };
    HOVER.set(None);
    FOCUS.set(None);
    InvalidateRect(hwnd, null(), 0);
    if !run || PREVIEW.load(Relaxed) {
        return;
    }
    match d.act {
        Act2::Rollback => start(hwnd, PLUGINS.len(), rollback),
        Act2::SetupOlder => setup_job(hwnd, true),
        Act2::Update => update_ui::run(hwnd),
        Act2::EraseData => {
            let _ = oxyde_common::modcfg::erase_user_data(&crate::pages::paths());
            oxyde_common::style::reload();
            *MSG.lock_safe() = ("Les anciennes données sont effacées.".to_string(), false);
            changed();
        }
        Act2::Info => {}
        Act2::Debloat(k, apply) => {
            let Some(DbGroup { name, .. }) = DB_GROUPS.lock_safe().get(k).cloned() else { return };
            let (doing, done) = if apply { ("Application", "appliqué") } else { ("Annulation", "annulé") };
            let label = db_label(&name);
            db_job(hwnd, format!("{doing} de « {label} » en cours…"), move || db_set(&name, apply).map(|_| format!("« {label} » {done}.")))
        }
        Act2::DebloatItems => debloat_ui::run_apply(hwnd),
        Act2::Cleanup => nettoyage_ui::run_clean(hwnd),
        Act2::RestoreDelete(which) => restauration_ui::run_delete(hwnd, which),
        Act2::Apply => {
            let h = hwnd as isize;
            start(hwnd, STARTING, move || apply(h))
        }
    }
}

/// La confirmation de ce que l'état voulu (SELECTED) change : pour chaque module ce qu'il apporte, active, remplace, les points
/// de vigilance et le retour arrière, en sections courtes.
pub(super) unsafe fn ask_plan(hwnd: HWND) {
    let (rm, add) = diff();
    if rm.is_empty() && add.is_empty() {
        return;
    }
    let one = |v: &[usize], what: &str| if v.len() == 1 { format!("{what} {} ?", PLUGINS[v[0]].label) } else { format!("{what} {} modules ?", v.len()) };
    let (title, ok, danger) = if add.is_empty() {
        (one(&rm, "Désactiver"), "Désactiver", true)
    } else if rm.is_empty() {
        (one(&add, "Activer"), "Activer", false)
    } else {
        ("Appliquer les modifications ?".to_string(), "Appliquer", false)
    };
    let sub = match (rm.as_slice(), add.as_slice()) {
        ([], [i]) | ([i], []) => PLUGINS[*i].desc.to_string(),
        _ => rm.iter().chain(&add).map(|&i| PLUGINS[i].label).collect::<Vec<_>>().join(", "),
    };
    ask(hwnd, Dialog { title, sub, groups: plan_groups(&rm, &add), ok: ok.into(), danger, act: Act2::Apply });
}
