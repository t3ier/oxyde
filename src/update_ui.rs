//! Mises à jour depuis GitHub côté fenêtre : la recherche au démarrage, la fenêtre qui propose la dernière version, le téléchargement.
//! Réseau et fichiers restent sur un thread (install/update.rs) ; le résultat revient par message.
use super::*;
use crate::update::{self, Release};

/// La version trouvée, en attente de la réponse de l'utilisateur.
static PENDING: Mutex<Option<Release>> = Mutex::new(None);
static CHECK_ON: AtomicBool = AtomicBool::new(true);

/// Lu une fois au démarrage : l'interrupteur de la page Réglages est dessiné à chaque image, sans accès au disque.
pub(crate) fn init() {
    CHECK_ON.store(update::enabled(), Relaxed);
}

pub(crate) fn check_on() -> bool {
    CHECK_ON.load(Relaxed)
}

/// Recherche en arrière-plan. Au démarrage (`manual` faux) : silencieuse sauf si une version plus récente existe. Depuis le bouton :
/// dit aussi que tout est à jour, ou pourquoi la recherche a échoué.
pub(crate) fn check(hwnd: HWND, manual: bool) {
    if PREVIEW.load(Relaxed) {
        return;
    }
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "update_ui#1", move || {
        let found = update::latest_newer();
        let msg = match &found {
            Ok(Some(rel)) => {
                *PENDING.lock_safe() = Some(rel.clone());
                unsafe { PostMessageW(h as HWND, WM_UPDATE, 0, 0) };
                return;
            }
            Ok(None) => format!("Oxyde est à jour ({}).", current()),
            Err(e) => {
                log(&format!("recherche de mise à jour : {e}"));
                format!("Erreur : la recherche de mise à jour a échoué ({e})")
            }
        };
        if manual {
            *MSG.lock_safe() = (msg, found.is_ok());
            unsafe { PostMessageW(h as HWND, WM_DB, 0, 0) };
        }
    });
}

/// La fenêtre de proposition, sur le thread d'interface. Pas par-dessus un travail ou une autre fenêtre : la prochaine recherche la reproposera.
pub(super) unsafe fn prompt(hwnd: HWND) {
    let Some(rel) = PENDING.lock_safe().clone() else { return };
    if BUSY.load(Relaxed) || DIALOG.with_borrow(|d| d.is_some()) {
        return;
    }
    ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
    SetForegroundWindow(hwnd);
    ask(
        hwnd,
        Dialog {
            title: "Mettre à jour Oxyde ?".into(),
            sub: String::new(),
            groups: vec![Group::Para(format!("La version {} est publiée sur GitHub ; vous avez la version {}.", rel.tag, current())), Group::card(Sec::Undo, &["Vos réglages sont conservés"])],
            ok: "Mettre à jour".into(),
            danger: false,
            act: Act2::Update,
        },
    );
}

/// L'utilisateur accepte : téléchargement, contrôle, puis l'exe téléchargé met Oxyde à jour et le relance.
pub(super) unsafe fn run(hwnd: HWND) {
    let Some(rel) = PENDING.lock_safe().take() else { return };
    BUSY.store(true, Relaxed);
    *MSG.lock_safe() = ("Téléchargement de la mise à jour…".to_string(), true);
    HOVER.set(None);
    InvalidateRect(hwnd, null(), 0);
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "update_ui#2", move || {
        let end = JobEnd { hwnd: h, msg: WM_DB, wparam: 0 };
        match update::download_and_run(&rel) {
            Ok((m, mut setup)) => {
                *MSG.lock_safe() = (m, true);
                drop(end); // libre : occupée, cette fenêtre refuserait de laisser la place à la nouvelle version
                if setup.wait().is_ok_and(|s| !s.success()) {
                    *MSG.lock_safe() = ("Erreur : la mise à jour n'a pas abouti (voir %ProgramData%\\oxyde\\install.log).".to_string(), false);
                    unsafe { PostMessageW(h as HWND, WM_DB, 0, 0) };
                }
            }
            Err(e) => *MSG.lock_safe() = (format!("Erreur : {e}"), false),
        }
    });
}

/// L'interrupteur « Rechercher au démarrage » : écrit sur un thread, puis la page est redessinée.
pub(super) fn toggle_check() {
    let on = !check_on();
    let h = main_hwnd() as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "update_ui#3", move || {
        match update::set_enabled(on) {
            Ok(()) => CHECK_ON.store(on, Relaxed),
            Err(e) => *MSG.lock_safe() = (format!("Erreur : réglage non enregistré ({e})"), false),
        }
        unsafe { PostMessageW(h as HWND, WM_DB, 0, 0) };
    });
}

pub(super) fn check_now() {
    check(main_hwnd(), true);
}
