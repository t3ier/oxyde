//! La page du débloat : chaque action est une ligne, rangée par catégorie, avec sa case. « Appliquer la sélection » les applique
//! toutes d'un coup ; ce qui change, le gain et le risque s'affichent au survol de la ligne (pas de boîte à ouvrir).
use oxyde_common::guard::LockExt;
use super::*;
use crate::install::DbItem;
use std::sync::Mutex;

/// Les actions telles que le dernier `debloat --items` les a données.
pub(crate) static DB_ITEMS: Mutex<Vec<DbItem>> = Mutex::new(Vec::new());
/// Les actions dont l'état voulu diffère de l'état actuel : une action absente qu'on veut appliquer, une action en place qu'on veut
/// rétablir. La case montre l'état voulu (en place XOR cet ensemble).
pub(crate) static DB_SEL: Mutex<Vec<String>> = Mutex::new(Vec::new());
/// Les catégories dépliées (toutes repliées au départ).
/// Filtre par risque : 0 tout, 1 sans risque, 2 moyen.
static DB_FILTER: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0);
/// Avancement de l'application en cours : (actions à faire, déjà finies, en cours).
static DB_RUN: Mutex<(Vec<String>, Vec<String>, Option<String>)> = Mutex::new((Vec::new(), Vec::new(), None));
static DB_OPEN: Mutex<Vec<String>> = Mutex::new(Vec::new());

const LINE_H: f32 = 36.0;
const BOX: f32 = 18.0;

thread_local! {
    /// L'infobulle de la ligne survolée, dessinée par-dessus la page : (action, rectangle de la ligne).
    static TIP: RefCell<Option<(DbItem, Box4)>> = const { RefCell::new(None) };
}

/// L'état voulu d'une action : en place, sauf si on a demandé de l'inverser.
fn wanted(it: &DbItem, sel: &[String]) -> bool {
    it.in_place != sel.contains(&it.id)
}

/// Les actions de cette page : celles qui accélèrent Windows sont dans la page du module Accélération.
fn shown() -> Vec<DbItem> {
    DB_ITEMS.lock_safe().iter().filter(|i| !boost::owns(&i.id)).cloned().collect()
}

/// Les catégories de ces actions, dans l'ordre alphabétique français.
pub(crate) fn categories<'a>(items: impl Iterator<Item = &'a DbItem>) -> Vec<String> {
    let names: std::collections::BTreeSet<&str> = items.map(|i| i.cat.as_str()).collect();
    let names: Vec<&str> = names.into_iter().collect();
    alphabetical(&names).into_iter().map(|i| names[i].to_string()).collect()
}

/// Les actions à appliquer et celles à rétablir.
pub(crate) fn picked() -> (Vec<DbItem>, Vec<DbItem>) {
    let sel = DB_SEL.lock_safe();
    let items = shown();
    let pick = |on: bool| items.iter().filter(|i| i.in_place == on && sel.contains(&i.id)).cloned().collect();
    (pick(false), pick(true))
}

fn toggle(id: &str) {
    let mut s = DB_SEL.lock_safe();
    match s.iter().position(|x| x == id) {
        Some(p) => { s.remove(p); }
        None => s.push(id.to_string()),
    }
    drop(s);
    invalidate();
}

/// Veut (ou ne veut plus) toutes ces actions : seules celles dont l'état voulu change sont basculées.
fn want_all(ids: &[(String, bool)], on: bool) {
    let mut s = DB_SEL.lock_safe();
    for (id, in_place) in ids {
        let flip = *in_place != on; // déjà dans l'état voulu : pas de bascule
        match (s.iter().position(|x| x == id), flip) {
            (None, true) => s.push(id.clone()),
            (Some(p), false) => { s.remove(p); }
            _ => {}
        }
    }
    drop(s);
    invalidate();
}

/// L'aperçu ne clique pas : il montre d'emblée les deux premières catégories dépliées.
pub(crate) fn preview_open(cats: &[&str]) {
    *DB_OPEN.lock_safe() = cats.iter().map(|c| c.to_string()).collect();
}

fn toggle_open(cat: &str) {
    let mut o = DB_OPEN.lock_safe();
    match o.iter().position(|x| x == cat) {
        Some(p) => { o.remove(p); }
        None => o.push(cat.to_string()),
    }
    drop(o);
    invalidate();
}

/// La confirmation puis l'application des actions choisies (et le retour des valeurs d'origine de celles qu'on a décochées).
pub(crate) fn ask_apply() {
    let (add, undo) = picked();
    if add.is_empty() && undo.is_empty() {
        return;
    }
    let plural = |n: usize| if n > 1 { "s" } else { "" };
    let mut line = vec![];
    if !add.is_empty() { line.push(format!("{} action{} à appliquer", add.len(), plural(add.len()))); }
    if !undo.is_empty() { line.push(format!("{} à rétablir (valeur d'origine)", undo.len())); }
    let risky = add.iter().any(|i| i.risk >= 2);
    let mut groups = vec![Group::Para(format!("{}.", line.join(", ")))];
    if risky {
        groups.push(Group::card(Sec::Alert, &["Certaines actions abaissent la sécurité de Windows", "Ne les appliquez que si vous savez ce que vous faites"]));
    }
    groups.push(Group::card(Sec::Undo, &["Les anciennes valeurs sont enregistrées", "Décochez une action appliquée pour la rétablir"]));
    unsafe { ask(main_hwnd(), Dialog { title: "Appliquer la sélection ?".into(), sub: String::new(), groups, ok: "Appliquer".into(), danger: risky, act: Act2::DebloatItems }) };
}

pub(crate) unsafe fn run_apply(hwnd: HWND) {
    let (add, undo) = picked();
    let (a, u): (Vec<String>, Vec<String>) = (add.iter().map(|i| i.id.clone()).collect(), undo.iter().map(|i| i.id.clone()).collect());
    let n = a.len() + u.len();
    if n == 0 {
        return;
    }
    db_job(hwnd, format!("{n} action{} en cours…", if n > 1 { "s" } else { "" }), move || {
        // une erreur est dite en clair : quelles actions, et pourquoi (les lignes « NONAPPLIQUE|titre|raison » de debloat.exe)
        let mut failed: Vec<String> = vec![];
        let mut other: Option<String> = None;
        *DB_RUN.lock_safe() = (a.iter().chain(&u).cloned().collect(), vec![], None);
        let track = |id: &str, end: bool| {
            let mut r = DB_RUN.lock_safe();
            if end { r.1.push(id.to_string()); r.2 = None; } else { r.2 = Some(id.to_string()); }
        };
        let results = [crate::install::db_run_items(true, &a, track), crate::install::db_run_items(false, &u, track)];
        *DB_RUN.lock_safe() = Default::default();
        for r in results {
            if let Err(e) = r {
                let lines = explain_failures(&e);
                if lines.is_empty() { other = Some(e); } else { failed.extend(lines); }
            }
        }
        if !failed.is_empty() {
            return Err(format!("{} non appliquée{} : {}. Le reste a été fait.", failed.len(), if failed.len() > 1 { "s" } else { "" }, failed.join(" ; ")));
        }
        if let Some(e) = other { return Err(e); }
        DB_SEL.lock_safe().clear();
        Ok(format!("{} appliquée{}, {} rétablie{}.", a.len(), if a.len() > 1 { "s" } else { "" }, u.len(), if u.len() > 1 { "s" } else { "" }))
    });
}

/// Les actions en échec d'après la sortie de debloat.exe : « « titre » (raison) ».
pub(crate) fn explain_failures(out: &str) -> Vec<String> {
    out.split("NONAPPLIQUE|").skip(1).filter_map(|seg| {
        let line = seg.lines().next()?;
        let (title, reason) = line.split_once('|')?;
        Some(format!("« {} » ({})", title.trim(), reason.trim().trim_end_matches('.')))
    }).collect()
}

/// Relit l'état du PC : modules, actions de debloat.exe, services de l'accélération. Hors du fil de l'interface.
pub(crate) fn read_state() {
    refresh();
    let items = db_items();
    *DB_ITEMS.lock_safe() = items;
    boost::read_states();
}

/// Lit l'état du PC en arrière-plan : la page reste libre, une barre avance pendant ce temps.
pub(crate) unsafe fn scan(hwnd: HWND, module: &'static str) {
    scan_job(hwnd, move || {
        crate::install::prepare(module);
        read_state();
    });
}

/// La case : pleine (principal) quand l'état voulu est « en place », à moitié (tiret) quand une catégorie est partielle.
unsafe fn checkbox(ui: &Ui, bx: Box4, state: u8, plain: bool) {
    // state : 0 vide, 1 coché, 2 partiel
    if state == 0 {
        ui.round(bx, 4.0, if plain { design::fond_3() } else { design::fond_2() }, design::atone());
    } else {
        ui.round(bx, 4.0, design::principal(), design::principal());
        ui.glyph(if state == 1 { icon::CHECK } else { icon::REMOVE }, bx, 12, design::sur_principal());
    }
}

/// La liste des actions : barre d'outils, puis une carte repliable par catégorie. Renvoie le `y` dessous.
pub(crate) unsafe fn page(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    let ui = f.ui;
    let items = shown();
    if items.is_empty() {
        if SCANNING.load(Relaxed) || BUSY.load(Relaxed) {
            return scan_bar(ui, x0, x1, y, "Analyse du PC en cours…");
        }
        return card(f, x0, x1, y, "Actions", vec![Row::new("Aucune action disponible", Ctl::None, |_| {})]);
    }
    let sel = DB_SEL.lock_safe().clone();
    let open = DB_OPEN.lock_safe().clone();
    let busy = BUSY.load(Relaxed);
    let n = sel.iter().filter(|id| items.iter().any(|i| &i.id == *id)).count();
    // « Tout sélectionner » ne vise jamais ce qui réduit la sécurité
    let filter = DB_FILTER.load(Relaxed);
    let vis: Vec<&DbItem> = items.iter().filter(|i| filter == 0 || i.risk + 1 == filter).collect();
    let safe: Vec<&DbItem> = vis.iter().copied().filter(|i| i.risk < 2).collect();
    let all_on = safe.iter().all(|i| wanted(i, &sel));

    // barre d'outils : le compte à gauche, les boutons à droite
    let by = y;
    let label = if n == 0 { "Appliquer la sélection".to_string() } else { format!("Appliquer la sélection ({n})") };
    let toggle_label = if all_on { "Tout désélectionner" } else { "Tout sélectionner" };
    let (wa, ws) = (f.btn_w(&label, false), f.btn_w(toggle_label, false));
    f.button([x1 - wa, by, x1, by + BTN_H], &label, Btn::Primary, false, n > 0 && !busy, Rc::new(|_| ask_apply()));
    let sx1 = x1 - wa - 8.0;
    let ids: Vec<(String, bool)> = safe.iter().map(|i| (i.id.clone(), i.in_place)).collect();
    f.button([sx1 - ws, by, sx1, by + BTN_H], toggle_label, Btn::Secondary, false, !busy, Rc::new(move |_| {
        if all_on {
            // tout est voulu : on ne garde que l'état actuel, ou, si tout est déjà en place, on demande à tout rétablir
            let mut s = DB_SEL.lock_safe();
            if s.is_empty() { s.extend(ids.iter().filter(|i| i.1).map(|i| i.0.clone())); } else { s.clear(); }
            drop(s);
            invalidate();
        } else {
            want_all(&ids, true);
        }
    }));
    let in_place = items.iter().filter(|i| i.in_place).count();
    let (add_n, undo_n) = { let (a, u) = picked(); (a.len(), u.len()) };
    let summary = if add_n + undo_n == 0 {
        format!("{} actions, {in_place} en place. Survolez une ligne pour le détail.", items.len())
    } else {
        // what the pending tags mean: a box ticked on an action not yet applied, or unticked on one that is
        let mut v = vec![];
        if add_n > 0 { v.push(format!("{add_n} à appliquer")); }
        if undo_n > 0 { v.push(format!("{undo_n} à rétablir")); }
        format!("{} en attente : validez avec « Appliquer ».", v.join(", "))
    };
    ui.text(&summary, [x0, by, sx1 - ws - 12.0, by + BTN_H], CAPTION, design::texte_2(), T_L);
    y += BTN_H + 12.0;

    // filtre par risque : un seul choix à la fois
    let mut fx = x0;
    for (v, name) in [(0u8, "Tous"), (1, "Sans risque"), (2, "Risque moyen")] {
        let w = f.btn_w(name, false);
        f.button([fx, y, fx + w, y + BTN_H], name, if filter == v { Btn::Primary } else { Btn::Secondary }, false, true, Rc::new(move |_| { DB_FILTER.store(v, Relaxed); invalidate(); }));
        fx += w + 8.0;
    }
    y += BTN_H + 16.0;
    if vis.is_empty() {
        ui.text("Aucune action à ce niveau de risque.", [x0, y, x1, y + 24.0], BODY, design::texte_2(), T_L);
        return y + 32.0;
    }

    for cat in categories(vis.iter().copied()) {
        let rows: Vec<&DbItem> = vis.iter().copied().filter(|i| i.cat == cat).collect();
        let is_open = open.contains(&cat);
        let head = CARD_HEAD;
        let h = if is_open { head + rows.len() as f32 * LINE_H + 8.0 } else { head };
        if y + h >= f.vp[1] && y <= f.vp[3] {
            f.card_bg([x0, y, x1, y + h]);
            // l'en-tête se plie ou se déplie ; la case de la catégorie est un autre clic, posé après (il l'emporte)
            let hb = [x0 + 4.0, y + 2.0, x1 - 4.0, y + head - 2.0];
            let c2 = cat.clone();
            if f.add(hb, R_CONTROL as f32, Rc::new(move |_| toggle_open(&c2))) && !busy {
                ui.round(hb, R_CONTROL as f32, design::row_hover(), design::row_hover());
            }
            ui.glyph(if is_open { icon::CHEVRON_DOWN } else { icon::CHEVRON_RIGHT }, [x0 + CARD_PAD, y, x0 + CARD_PAD + BOX, y + head], 12, design::texte_2());
            let on_n = rows.iter().filter(|r| wanted(r, &sel)).count();
            let state = if on_n == 0 { 0 } else if on_n == rows.len() { 1 } else { 2 };
            let cbx = [x0 + CARD_PAD + BOX + 8.0, y + (head - BOX) / 2.0, x0 + CARD_PAD + BOX * 2.0 + 8.0, y + (head + BOX) / 2.0];
            let cids: Vec<(String, bool)> = rows.iter().filter(|r| r.risk < 2).map(|r| (r.id.clone(), r.in_place)).collect();
            let all_cat = rows.iter().filter(|r| r.risk < 2).all(|r| wanted(r, &sel));
            f.add(inflate(cbx, 4.0), 6.0, Rc::new(move |_| want_all(&cids, !all_cat)));
            checkbox(ui, cbx, state, true);
            ui.text(&cat, [cbx[2] + 10.0, y + 8.0, x1 - 200.0, y + head - 4.0], design::SECTION, design::texte(), T_L);
            let done = rows.iter().filter(|r| r.in_place).count();
            ui.text(&format!("{done} sur {} en place", rows.len()), [x1 - 200.0, y + 8.0, x1 - CARD_PAD, y + head - 4.0], CAPTION, design::atone(), T_R);
            if is_open {
                for (k, it) in rows.iter().enumerate() {
                    let ry = y + head + k as f32 * LINE_H;
                    let b = [x0 + 4.0, ry, x1 - 4.0, ry + LINE_H];
                    let id = it.id.clone();
                    let hot = f.add(b, R_CONTROL as f32, Rc::new(move |_| toggle(&id))) && !busy;
                    if hot {
                        ui.round(b, R_CONTROL as f32, design::row_hover(), design::row_hover());
                        TIP.with_borrow_mut(|t| *t = Some(((*it).clone(), b)));
                    }
                    let want = wanted(it, &sel);
                    let bx = [x0 + CARD_PAD, ry + (LINE_H - BOX) / 2.0, x0 + CARD_PAD + BOX, ry + (LINE_H + BOX) / 2.0];
                    checkbox(ui, bx, want as u8, false);
                    // à droite : l'état ou le risque
                    let mut rx = x1 - CARD_PAD;
                    let pending = sel.contains(&it.id);
                    let tag = if pending { Some(if it.in_place { ("Sera rétablie", Tone::Alerte) } else { ("Sera appliquée", Tone::Info) }) } else if it.in_place { Some(("En place", Tone::Succes)) } else if it.risk >= 2 { Some(("Réduit la sécurité", Tone::Erreur)) } else { None };
                    if let Some((t, tone)) = tag {
                        let w = f.pill_w(t);
                        f.pill(rx - w, ry + LINE_H / 2.0, t, tone);
                        rx -= w + 8.0;
                    }
                    ui.text(&it.title, [bx[2] + 12.0, ry, rx - 8.0, ry + LINE_H], BODY, design::texte(), T_L);
                    // l'avancement de cette action, en bas de sa ligne : piste vide (attend), segment qui court (en cours), pleine (faite)
                    if busy {
                        let run = DB_RUN.lock_safe();
                        if run.0.contains(&it.id) {
                            let track = [bx[2] + 12.0, ry + LINE_H - 5.0, x1 - CARD_PAD, ry + LINE_H - 2.0];
                            ui.round(track, 1.5, design::bord(), design::bord());
                            let w = track[2] - track[0];
                            if run.1.contains(&it.id) {
                                ui.round(track, 1.5, design::repere(), design::repere());
                            } else if run.2.as_deref() == Some(it.id.as_str()) {
                                let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 1200) as f32 / 1200.0;
                                ui.round([track[0] + w * (-0.3 + 1.3 * t).max(0.0), track[1], track[0] + w * (1.3 * t).min(1.0), track[3]], 1.5, design::repere(), design::repere());
                            }
                        }
                    }
                }
            }
        }
        y += h + 12.0;
    }
    y
}

/// L'infobulle de la ligne survolée, posée à côté du pointeur. Trois sortes de lignes, chacune avec son icône : bleu = ce qui change,
/// vert = l'avantage, rouge = l'avertissement. Les textes sont ceux de l'action elle-même (debloat.exe), pas ceux de son groupe.
pub(crate) unsafe fn draw_tip(f: &Frame, w: f32, h: f32) {
    let Some((it, _row)) = TIP.take() else { return };
    let ui = f.ui;
    crate::ui::MOUSE_DEPENDENT.store(true, Relaxed); // l'infobulle suit le pointeur
    let sel = DB_SEL.lock_safe().contains(&it.id);
    let mut parts: Vec<(&str, u32, String)> = vec![(icon::INFO, design::info(), it.change.clone())];
    if sel {
        parts.push((icon::INFO, design::info(), if it.in_place {
            "Case décochée : cette action sera rétablie (valeur d'origine de Windows) quand vous validerez avec « Appliquer la sélection ».".to_string()
        } else {
            "Case cochée : cette action sera appliquée quand vous validerez avec « Appliquer la sélection ».".to_string()
        }));
    }
    let gain = if it.gain.is_empty() { up_first(&it.why) } else { it.gain.clone() };
    if !gain.is_empty() {
        parts.push((icon::CHECK, design::succes(), gain));
    }
    if !it.warn.is_empty() {
        parts.push((icon::WARNING, if it.risk >= 2 { design::erreur() } else { design::alerte() }, it.warn.clone()));
    }
    let tw = 360.0;
    let ix = 22.0; // la colonne de l'icône
    let mut th = 12.0 + 24.0;
    for (_, _, t) in &parts {
        th += ui.measure(t, CAPTION, tw - 24.0 - ix).max(15.0) + 8.0;
    }
    th += 4.0;
    let (mx, my) = f.mouse;
    let x = (mx + 16.0).min(w - tw - 12.0).max(8.0);
    let y = if my + 20.0 + th > h - 8.0 { (my - th - 12.0).max(BAR_H + 4.0) } else { my + 20.0 };
    let b = [x, y, x + tw, y + th];
    ui.round(inflate(b, 1.0), R_CARD as f32 + 1.0, design::bord(), design::bord());
    ui.round(b, R_CARD as f32, f.surface(), design::bord());
    let mut ty = y + 12.0;
    ui.text(&it.title, [x + 12.0, ty, x + tw - 12.0, ty + 20.0], design::SECTION, design::texte(), T_L);
    ty += 24.0;
    for (glyph, col, t) in &parts {
        let hh = ui.measure(t, CAPTION, tw - 24.0 - ix).max(15.0);
        ui.glyph(glyph, [x + 12.0, ty, x + 12.0 + 16.0, ty + 16.0], 14, *col);
        ui.text(t, [x + 12.0 + ix, ty, x + tw - 12.0, ty + hh], CAPTION, design::texte_2(), T_WRAP);
        ty += hh + 8.0;
    }
}

fn up_first(s: &str) -> String {
    let mut c = s.chars();
    c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::{DbItem, categories, explain_failures};

    #[test]
    fn categories_are_listed_once_in_french_alphabetical_order() {
        let items: Vec<DbItem> = ["Widgets", "Télémétrie", "Jeux", "Éditeurs", "Microsoft Edge", "Jeux", "Interface"].map(|c| DbItem { cat: c.into(), ..Default::default() }).into();
        assert_eq!(categories(items.iter()), ["Éditeurs", "Interface", "Jeux", "Microsoft Edge", "Télémétrie", "Widgets"]);
    }

    #[test]
    fn failures_are_told_per_action() {
        let out = "debloat.exe: ok  X\nNONAPPLIQUE|Copilot désactivé|la valeur est protégée.\nNONAPPLIQUE|Service Y|verrouillé\nrien";
        assert_eq!(explain_failures(out), vec!["« Copilot désactivé » (la valeur est protégée)".to_string(), "« Service Y » (verrouillé)".to_string()]);
        assert!(explain_failures("erreur quelconque").is_empty());
    }
}
