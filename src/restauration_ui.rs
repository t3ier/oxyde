//! La page « Points de restauration » : créer un point, supprimer ceux qui existent. La suppression est définitive : une
//! confirmation la précède. Rien ne se lit ni ne s'écrit sur le fil de l'interface.
use super::*;
use crate::install::restore::{self, Point};
use oxyde_common::guard::LockExt;
use std::sync::Mutex;

/// Les points tels que la dernière lecture les a donnés ; None tant qu'elle n'est pas finie.
pub(crate) static POINTS: Mutex<Option<Result<Vec<Point>, String>>> = Mutex::new(None);
/// La protection du système, lue avec les points (None : pas encore lue).
pub(crate) static PROTECTED: Mutex<Option<bool>> = Mutex::new(None);

fn read() {
    let points = restore::list();
    *PROTECTED.lock_safe() = Some(restore::protection_on());
    *POINTS.lock_safe() = Some(points);
}

pub(crate) unsafe fn scan(hwnd: HWND) {
    scan_job(hwnd, read);
}

/// Lance un travail hors du fil de l'interface, puis relit les points ; le message dit comment cela s'est passé.
unsafe fn job(hwnd: HWND, note: &str, work: impl FnOnce() -> Result<String, String> + Send + 'static) {
    if PREVIEW.load(Relaxed) || BUSY.swap(true, Relaxed) {
        return;
    }
    *MSG.lock_safe() = (note.to_string(), true);
    HOVER.set(None);
    InvalidateRect(hwnd, null(), 0);
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "restauration_ui#1", move || {
        let _end = JobEnd { hwnd: h, msg: WM_DB, wparam: 0 };
        let done = work();
        read();
        *MSG.lock_safe() = match done {
            Ok(m) => (m, true),
            Err(e) => (format!("Erreur : {e}"), false),
        };
    });
}

fn create() {
    unsafe { job(main_hwnd(), "Création du point de restauration…", || restore::create().map(|_| "Point de restauration créé.".to_string())) };
}

fn enable() {
    unsafe { job(main_hwnd(), "Activation de la protection du système…", || restore::enable().map(|_| "La protection du système est activée.".to_string())) };
}

/// La confirmation d'une suppression : un point (`Some`) ou tous (`None`).
fn ask_delete(which: Option<u32>) {
    let points = POINTS.lock_safe().as_ref().and_then(|r| r.as_ref().ok().cloned()).unwrap_or_default();
    let names: Vec<String> = points.iter().filter(|p| which.is_none_or(|s| s == p.seq)).map(|p| format!("{} ({})", p.desc, p.date)).collect();
    if names.is_empty() {
        return;
    }
    let (title, ok) = if which.is_some() { ("Supprimer ce point de restauration ?", "Supprimer") } else { ("Supprimer tous les points de restauration ?", "Tout supprimer") };
    let groups = vec![
        Group::Card { sec: Sec::Replaces, title: "Supprimé".into(), items: names },
        Group::card(Sec::Alert, &["La suppression est définitive", "Windows ne pourra plus revenir à l'état enregistré par ces points"]),
    ];
    unsafe { ask(main_hwnd(), Dialog { title: title.into(), sub: String::new(), groups, ok: ok.into(), danger: true, act: Act2::RestoreDelete(which) }) };
}

/// Ce que dit le bandeau après une suppression de `total` points dont `failed` ont échoué (le premier message d'erreur suffit).
pub(crate) fn delete_report(total: usize, failed: &[String]) -> Result<String, String> {
    match (total, failed.first()) {
        (_, Some(e)) => Err(format!("{} point(s) sur {total} non supprimé(s) : {e}", failed.len())),
        (1, None) => Ok("Point de restauration supprimé.".to_string()),
        (n, None) => Ok(format!("{n} points de restauration supprimés.")),
    }
}

pub(crate) unsafe fn run_delete(hwnd: HWND, which: Option<u32>) {
    let seqs: Vec<u32> = POINTS.lock_safe().as_ref().and_then(|r| r.as_ref().ok()).map(|v| v.iter().map(|p| p.seq).filter(|s| which.is_none_or(|w| w == *s)).collect()).unwrap_or_default();
    job(hwnd, "Suppression en cours…", move || {
        let failed: Vec<String> = seqs.iter().filter_map(|&s| restore::remove(s).err()).collect();
        delete_report(seqs.len(), &failed)
    });
}

pub(crate) unsafe fn page(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    y = msg_banner(f, x0, x1, y);
    y = breadcrumb(f, x0, y, "Points de restauration", go_act(Page::Home)) + 16.0;
    title_row(f, x0, x1, y, "Points de restauration");
    y += 28.0 + 16.0;
    let Some(points) = POINTS.lock_safe().clone() else {
        return scan_bar(f.ui, x0, x1, y, "Lecture des points de restauration…");
    };
    let on = PROTECTED.lock_safe().unwrap_or(true);
    if !on {
        y = banner(f, x0, x1, y, "La protection du système est désactivée : Windows ne garde aucun point de restauration.", Tone::Alerte);
        y = card(f, x0, x1, y, "Protection du système", vec![Row::button("Protéger le disque de Windows", "Activer", Btn::Secondary, enable)]);
    }
    y = card(
        f,
        x0,
        x1,
        y,
        "Nouveau point",
        vec![Row::button("Enregistrer l'état actuel du système", "Créer un point", Btn::Primary, create).hint("Fichiers système, pilotes et registre. Vos documents ne sont pas concernés.").enabled(on)],
    );
    let rows = match points {
        Err(e) => {
            y = banner(f, x0, x1, y, &format!("Les points n'ont pas pu être lus : {e}"), Tone::Erreur);
            return y - 12.0;
        }
        Ok(v) if v.is_empty() => vec![Row::info("Aucun point de restauration", "")],
        Ok(v) => {
            let mut rows = vec![Row::button(format!("{} point(s) enregistré(s)", v.len()), "Tout supprimer", Btn::Danger, || ask_delete(None))];
            rows.extend(v.into_iter().map(|p| Row::button(p.desc, "Supprimer", Btn::Secondary, move || ask_delete(Some(p.seq))).hint(p.date)));
            rows
        }
    };
    card(f, x0, x1, y, "Points existants", rows) - 12.0
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_deletion_message_counts_what_failed() {
        use super::delete_report;
        assert_eq!(delete_report(1, &[]), Ok("Point de restauration supprimé.".to_string()));
        assert_eq!(delete_report(3, &[]), Ok("3 points de restauration supprimés.".to_string()));
        assert_eq!(delete_report(3, &["point 7 : accès refusé".to_string()]), Err("1 point(s) sur 3 non supprimé(s) : point 7 : accès refusé".to_string()));
    }
}
