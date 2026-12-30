//! La page du nettoyage : chaque élément nettoyable est une ligne, rangée par catégorie, avec sa case et sa taille. « Nettoyer la
//! sélection » supprime d'un coup ce qui est coché ; le détail et le risque s'affichent au survol de la ligne.
//! Le nettoyage est définitif : la confirmation le dit avant de lancer quoi que ce soit.
use oxyde_common::fmt::size_fr as size;
use oxyde_common::guard::LockExt;
use super::*;
use crate::install::ClItem;
use std::sync::Mutex;

/// Les éléments tels que le dernier `cleanup --items` les a donnés.
pub(crate) static CL_ITEMS: Mutex<Vec<ClItem>> = Mutex::new(Vec::new());
/// Les éléments cochés (leur identifiant).
pub(crate) static CL_SEL: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Vrai tant que la première analyse n'est pas finie (pour dire « Analyse en cours » plutôt que « Rien à nettoyer »).
static SCANNED: AtomicBool = AtomicBool::new(false);

const LINE_H: f32 = 36.0;
const BOX: f32 = 18.0;

thread_local! {
    /// L'infobulle de la ligne survolée, dessinée par-dessus la page.
    static TIP: RefCell<Option<ClItem>> = const { RefCell::new(None) };
}

fn plural(n: u64, one: &str, many: &str) -> String {
    format!("{n} {}", if n > 1 { many } else { one })
}

/// Les éléments cochés qui existent encore dans la dernière analyse.
pub(crate) fn picked() -> Vec<ClItem> {
    let sel = CL_SEL.lock_safe();
    CL_ITEMS.lock_safe().iter().filter(|i| sel.contains(&i.id)).cloned().collect()
}

fn toggle(id: &str) {
    let mut s = CL_SEL.lock_safe();
    match s.iter().position(|x| x == id) {
        Some(p) => { s.remove(p); }
        None => s.push(id.to_string()),
    }
    drop(s);
    invalidate();
}

/// Lit ce qu'il y a à nettoyer, hors du fil de l'interface (l'analyse de gros caches prend quelques secondes).
pub(crate) unsafe fn scan(hwnd: HWND, _note: &str) {
    scan_job(hwnd, || {
        crate::install::prepare("rust-cleanup");
        let items = crate::install::cl_items();
        CL_SEL.lock_safe().retain(|id| items.iter().any(|i| &i.id == id));
        *CL_ITEMS.lock_safe() = items;
        SCANNED.store(true, Relaxed);
    });
}

/// Lance un travail du nettoyage hors du fil de l'interface, puis relit les éléments : la page reste où elle est, le message dit
/// comment cela s'est passé.
unsafe fn cl_job(hwnd: HWND, note: String, job: impl FnOnce() -> Result<String, String> + Send + 'static) {
    if BUSY.swap(true, Relaxed) {
        return;
    }
    *MSG.lock_safe() = (note, true);
    HOVER.set(None);
    InvalidateRect(hwnd, null(), 0);
    let h = hwnd as isize;
    let _ = oxyde_common::guard::spawn("oxyde", "nettoyage_ui#1", move || {
        let _end = JobEnd { hwnd: h, msg: WM_DB, wparam: 0 };
        let done = job();
        let items = crate::install::cl_items();
        CL_SEL.lock_safe().retain(|id| items.iter().any(|i| &i.id == id));
        *CL_ITEMS.lock_safe() = items;
        SCANNED.store(true, Relaxed);
        *MSG.lock_safe() = match done {
            Ok(m) => (m, true),
            Err(e) => (format!("Erreur : {e}"), false),
        };
    });
}

/// La confirmation, puis le nettoyage des éléments cochés.
pub(crate) fn ask_clean() {
    let list = picked();
    if list.is_empty() {
        return;
    }
    let (bytes, files): (u64, u64) = list.iter().fold((0, 0), |a, i| (a.0 + i.bytes, a.1 + i.files));
    let mut groups = vec![Group::Para(format!("{} seront supprimés ({}), pour libérer environ {}.", plural(files, "fichier", "fichiers"), plural(list.len() as u64, "élément", "éléments"), size(bytes)))];
    let careful: Vec<String> = list.iter().filter(|i| i.risk >= 1).map(|i| i.title.clone()).collect();
    if !careful.is_empty() {
        groups.push(Group::Card { sec: Sec::Caution, title: "À savoir".into(), items: careful });
    }
    groups.push(Group::card(Sec::Alert, &["Le nettoyage est définitif", "Les fichiers supprimés ne vont pas dans la Corbeille et ne peuvent pas être restaurés"]));
    unsafe { ask(main_hwnd(), Dialog { title: "Nettoyer la sélection ?".into(), sub: String::new(), groups, ok: "Nettoyer".into(), danger: true, act: Act2::Cleanup }) };
}

pub(crate) unsafe fn run_clean(hwnd: HWND) {
    let ids: Vec<String> = picked().into_iter().map(|i| i.id).collect();
    if ids.is_empty() {
        return;
    }
    cl_job(hwnd, "Nettoyage en cours…".to_string(), move || {
        let (bytes, files, skipped) = crate::install::cl_clean(&ids)?;
        CL_SEL.lock_safe().clear();
        let left = if skipped > 0 { format!(" {} utilisés par un programme ont été laissés.", plural(skipped, "fichier", "fichiers")) } else { String::new() };
        Ok(format!("{} libéré{} ({}).{left}", size(bytes), if bytes > 1 { "s" } else { "" }, plural(files, "fichier supprimé", "fichiers supprimés")))
    });
}

/// La liste des éléments : barre d'outils, puis une carte par catégorie. Renvoie le `y` dessous.
pub(crate) unsafe fn page(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    let ui = f.ui;
    let items = CL_ITEMS.lock_safe().clone();
    let busy = BUSY.load(Relaxed);
    let by = y;
    if items.is_empty() && (busy || SCANNING.load(Relaxed) || !SCANNED.load(Relaxed)) {
        return scan_bar(ui, x0, x1, y, "Analyse du PC en cours…");
    }
    if items.is_empty() {
        let t = "Rien à nettoyer : le PC est déjà propre.";
        let wr = f.btn_w("Analyser à nouveau", false);
        f.button([x1 - wr, by, x1, by + BTN_H], "Analyser à nouveau", Btn::Secondary, false, !busy && !SCANNING.load(Relaxed), Rc::new(|_| scan(main_hwnd(), "Analyse du PC en cours…")));
        ui.text(t, [x0, by, x1 - wr - 12.0, by + BTN_H], BODY, design::texte_2(), T_L);
        return y + BTN_H + 16.0;
    }
    let sel = CL_SEL.lock_safe().clone();
    let picked_items = picked();
    let n = picked_items.len();
    let chosen: u64 = picked_items.iter().map(|i| i.bytes).sum();
    let total: u64 = items.iter().map(|i| i.bytes).sum();

    let label = if n == 0 { "Nettoyer la sélection".to_string() } else { format!("Nettoyer la sélection ({})", size(chosen)) };
    let (wa, wn, ws, wr) = (f.btn_w(&label, false), f.btn_w("Aucun", false), f.btn_w("Tout sélectionner", false), f.btn_w("Analyser à nouveau", false));
    f.button([x1 - wa, by, x1, by + BTN_H], &label, Btn::Primary, false, n > 0 && !busy, Rc::new(|_| ask_clean()));
    let mut rx = x1 - wa - 8.0;
    f.button([rx - wn, by, rx, by + BTN_H], "Aucun", Btn::Secondary, false, n > 0 && !busy, Rc::new(|_| { CL_SEL.lock_safe().clear(); invalidate(); }));
    rx -= wn + 8.0;
    f.button([rx - ws, by, rx, by + BTN_H], "Tout sélectionner", Btn::Secondary, false, !busy, Rc::new(|_| {
        // « Tout » ne coche jamais ce qui demande de la prudence (mises à jour téléchargées, Corbeille, shaders)
        let mut s = CL_SEL.lock_safe();
        for i in CL_ITEMS.lock_safe().iter().filter(|i| i.risk < 1) { if !s.contains(&i.id) { s.push(i.id.clone()); } }
        drop(s);
        invalidate();
    }));
    rx -= ws + 8.0;
    f.button([rx - wr, by, rx, by + BTN_H], "Analyser à nouveau", Btn::Secondary, false, !busy && !SCANNING.load(Relaxed), Rc::new(|_| scan(main_hwnd(), "Analyse du PC en cours…")));
    ui.text(&format!("{} à libérer", size(total)), [x0, by, rx - wr - 12.0, by + BTN_H], BODY, design::texte_2(), T_L);
    y += BTN_H + 16.0;

    let mut cats: Vec<(u8, String)> = items.iter().map(|i| (i.order, i.cat.clone())).collect();
    cats.sort();
    cats.dedup();
    for (_, cat) in cats {
        let rows: Vec<&ClItem> = items.iter().filter(|i| i.cat == cat).collect();
        let head = CARD_HEAD;
        let h = head + rows.len() as f32 * LINE_H + 8.0;
        if y + h >= f.vp[1] && y <= f.vp[3] {
            f.card_bg([x0, y, x1, y + h]);
            ui.text(&cat, [x0 + CARD_PAD, y + 8.0, x1 - 200.0, y + head - 4.0], design::SECTION, design::texte(), T_L);
            ui.text(&size(rows.iter().map(|r| r.bytes).sum()), [x1 - 200.0, y + 8.0, x1 - CARD_PAD, y + head - 4.0], CAPTION, design::atone(), T_R);
            for (k, it) in rows.iter().enumerate() {
                let ry = y + head + k as f32 * LINE_H;
                let b = [x0 + 4.0, ry, x1 - 4.0, ry + LINE_H];
                let id = it.id.clone();
                let hot = f.add(b, R_CONTROL as f32, Rc::new(move |_| toggle(&id))) && !busy;
                if hot {
                    ui.round(b, R_CONTROL as f32, design::row_hover(), design::row_hover());
                    TIP.with_borrow_mut(|t| *t = Some((*it).clone()));
                }
                let bx = [x0 + CARD_PAD, ry + (LINE_H - BOX) / 2.0, x0 + CARD_PAD + BOX, ry + (LINE_H + BOX) / 2.0];
                if sel.contains(&it.id) {
                    ui.round(bx, 4.0, design::principal(), design::principal());
                    ui.glyph(icon::CHECK, bx, 12, design::sur_principal());
                } else {
                    ui.round(bx, 4.0, f.surface(), design::atone());
                }
                // à droite : la taille, puis la mention de prudence
                let sz = size(it.bytes);
                let sw = 80.0;
                let mut rx = x1 - CARD_PAD;
                ui.text(&sz, [rx - sw, ry, rx, ry + LINE_H], BODY, design::texte_2(), T_R);
                rx -= sw + 12.0;
                if it.risk >= 1 {
                    let w = f.pill_w("Prudence");
                    f.pill(rx - w, ry + LINE_H / 2.0, "Prudence", Tone::Alerte);
                    rx -= w + 8.0;
                }
                ui.text(&it.title, [bx[2] + 12.0, ry, rx - 8.0, ry + LINE_H], BODY, design::texte(), T_L | DT_END_ELLIPSIS);
            }
        }
        y += h + 12.0;
    }
    y
}

/// L'infobulle de la ligne survolée : ce qui est supprimé, combien, la prudence à avoir. Dessinée près du pointeur.
pub(crate) unsafe fn draw_tip(f: &Frame, w: f32, h: f32) {
    let Some(it) = TIP.take() else { return };
    let ui = f.ui;
    let mut parts: Vec<(&str, String)> = vec![("Ce qui est supprimé", it.detail.clone()), ("Taille", format!("{} ({})", size(it.bytes), plural(it.files, "fichier", "fichiers")))];
    if it.risk >= 1 {
        parts.push(("Prudence", "Cet élément a un effet visible juste après le nettoyage : lisez ce qui est supprimé.".to_string()));
    }
    let tw = 340.0;
    let mut th = 12.0 + 20.0;
    for (_, t) in &parts {
        th += 16.0 + ui.measure(t, CAPTION, tw - 24.0).max(15.0) + 8.0;
    }
    th += 4.0;
    crate::ui::MOUSE_DEPENDENT.store(true, Relaxed); // l'infobulle suit le pointeur
    let (mx, my) = f.mouse;
    let x = (mx + 16.0).min(w - tw - 12.0).max(8.0);
    let y = if my + 20.0 + th > h - 8.0 { (my - th - 12.0).max(BAR_H + 4.0) } else { my + 20.0 };
    let b = [x, y, x + tw, y + th];
    ui.round(inflate(b, 1.0), R_CARD as f32 + 1.0, design::bord(), design::bord());
    ui.round(b, R_CARD as f32, f.surface(), design::bord());
    let mut ty = y + 12.0;
    ui.text(&it.title, [x + 12.0, ty, x + tw - 12.0, ty + 20.0], design::SECTION, design::texte(), T_L);
    ty += 24.0;
    for (label, t) in &parts {
        ui.text(label, [x + 12.0, ty, x + tw - 12.0, ty + 16.0], CAPTION_STRONG, design::atone(), T_L);
        ty += 16.0;
        let hh = ui.measure(t, CAPTION, tw - 24.0).max(15.0);
        ui.text(t, [x + 12.0, ty, x + tw - 12.0, ty + hh], CAPTION, design::texte_2(), T_WRAP);
        ty += hh + 8.0;
    }
}
