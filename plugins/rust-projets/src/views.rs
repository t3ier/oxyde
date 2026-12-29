//! Mise en page des écrans : la liste des projets, la fiche d'un projet, l'en-tête d'une note.
use crate::{app::{App, Form, View}, canvas::{self, CENTER, LEFT, RIGHT, WRAP}, model::{self, Day, State}, scene::*, status::Mark, store, web};
use oxyde_common::design::{self, gab::*, icon as ic};
use windows_sys::Win32::Foundation::RECT;

/// La hauteur de la zone fixe du haut (titre, puis barre de la vue).
pub fn header_height(view: &View) -> i32 {
    match view {
        View::List => G84,
        View::Project(_) => G40,
    }
}

pub fn build(app: &App, dpi: i32, width: i32) -> Scene {
    let mut b = Builder { scene: Scene::default(), dpi, x: 0, w: 0, y: 0, scroll: false };
    b.x = b.sc(G16);
    b.w = width - 2 * b.x;
    header(&mut b, app, width);
    b.scroll = true;
    b.y = b.sc(header_height(&app.view)) + b.sc(G8);
    match app.view {
        View::List => list(&mut b, app),
        View::Project(id) => project(&mut b, app, id),
    }
    b.scene.height = b.y + b.sc(G16);
    b.scene
}

fn header(b: &mut Builder, app: &App, width: i32) {
    let h = b.sc(oxyde_common::frame::H_CAPTION);
    // rangée du haut : fond de carte fermé par un filet, comme dans Oxyde
    b.push(rect(0, 0, width, h), Draw::Fill { color: design::titre(), radius: 0, border: None });
    b.push(rect(0, h - 1, width, 1), Draw::Fill { color: design::bord(), radius: 0, border: None });
    // à droite : la croix (dessinée par le cadre commun), puis l'épingle
    let close_w = b.sc(G46 + G8);
    let pin = rect(width - close_w - b.sc(G32), b.sc(G4), b.sc(G32), b.sc(G32));
    let (glyph, kind) = if app.settings.pinned { (ic::PIN, Kind::Selected) } else { (ic::UNPIN, Kind::Quiet) };
    b.button(pin, Some(glyph), "", kind, Act::Pin);
    let title_w = pin.left - b.sc(G8);
    match app.view {
        View::List => {
            b.text(rect(b.x, 0, title_w - b.x, h), "Gestion de projets", design::APPNAME, design::texte(), LEFT);
            let bw = b.sc(design::H_FIELD);
            b.y = h + b.sc(G8);
            b.button(rect(b.x, b.y, bw, bw), Some(ic::ADD), "", Kind::Primary, Act::Add);
            b.field(b.x + bw + b.sc(G8), b.w - bw - b.sc(G8), "search", "Rechercher", &app.query);
        }
        View::Project(id) => {
            b.button(rect(b.sc(G8), b.sc(G4), b.sc(G32), b.sc(G32)), Some(ic::BACK), "", Kind::Quiet, Act::Back);
            let left = b.sc(G46);
            let (client, name) = app.data.project(id).map_or(("", ""), |p| (p.client(), p.name.as_str()));
            let r = rect(left, b.sc(G3), title_w - left, h - b.sc(G6));
            if app.view == View::Project(id) && app.form != Some(Form::Rename) {
                b.hit(r, Act::Rename, None, None, design::fond_3());
            }
            let t = RECT { left: r.left + b.sc(G6), ..r };
            if client.is_empty() {
                b.text(t, name, design::BODY_STRONG, design::texte(), LEFT);
            } else {
                let mid = t.top + (t.bottom - t.top) / 2;
                b.text(RECT { bottom: mid, ..t }, client, design::CAPTION, design::atone(), LEFT);
                b.text(RECT { top: mid, ..t }, name, design::BODY_STRONG, design::texte(), LEFT);
            }
        }
    }
}

fn list(b: &mut Builder, app: &App) {
    if app.form == Some(Form::NewProject) {
        identity(b, "", "");
    }
    let mut shown = tasks(b, app);
    for state in State::LIST {
        let projects = model::group(&app.data, state, &app.query);
        if projects.is_empty() {
            continue;
        }
        shown += projects.len();
        // une recherche ouvre tous les groupes, archives comprises
        let open = !app.query.is_empty() || !app.collapsed.contains(&state);
        if !fold_head(b, Some(state), format!("{}  ·  {}", state.group(), projects.len()), open, Act::Toggle(state)) {
            b.y += b.sc(G4);
            continue;
        }
        for p in projects {
            // client sur la première ligne, titre dessous
            let mut lines = vec![];
            if !p.client().is_empty() {
                lines.push((p.client(), design::BODY_STRONG, design::texte()));
                lines.push((p.name.as_str(), design::BODY, design::texte_2()));
            } else {
                lines.push((p.name.as_str(), design::BODY_STRONG, design::texte()));
            }
            let line = b.sc(G18);
            let row = rect(b.x, b.y, b.w, (lines.len() as i32 * line + b.sc(G20)).max(b.sc(G44)));
            b.hit(row, Act::Open(p.id), Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
            let mut y = row.top + (row.bottom - row.top - lines.len() as i32 * line) / 2;
            for (text, t, color) in lines {
                b.text(rect(row.left + b.sc(G12), y, b.w - b.sc(G24), line), text, t, color, LEFT);
                y += line;
            }
            b.y = row.bottom + b.sc(G6);
        }
        b.y += b.sc(G8);
    }
    if shown == 0 && app.form.is_none() {
        let (title, hint) = if app.query.is_empty() { ("Aucun projet", "Créez-en un avec le bouton « + ».") } else { ("Aucun résultat", "Essayez d'autres mots.") };
        b.y += b.sc(G40);
        b.push(rect(b.x, b.y, b.w, b.sc(G40)), Draw::Glyph { g: ic::FOLDER, px: design::ICON_XL, color: design::discret() });
        b.y += b.sc(G48);
        b.text(rect(b.x, b.y, b.w, b.sc(G20)), title, design::HEADING, design::texte(), CENTER);
        b.y += b.sc(G22);
        b.text(rect(b.x, b.y, b.w, b.sc(G20)), hint, design::CAPTION, design::atone(), CENTER);
    }
}

/// Une rubrique repliable de la liste ; `true` si elle est ouverte.
fn fold_head(b: &mut Builder, state: Option<State>, title: String, open: bool, act: Act) -> bool {
    let head = rect(b.x, b.y, b.w, b.sc(design::H_ROW_S));
    b.hit(head, act, None, None, design::fond_3());
    b.glyph(rect(b.x, b.y, b.sc(G24), head.bottom - head.top), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, design::atone());
    let mut left = b.x + b.sc(G28);
    if let Some(state) = state {
        b.push(rect(left, b.y, b.sc(G20), head.bottom - head.top), Draw::Mark(Mark::State(state)));
        left += b.sc(G26);
    }
    b.text(RECT { left, ..head }, title, design::CAPTION_STRONG, design::texte_2(), LEFT);
    b.y = head.bottom + b.sc(G4);
    open
}

/// La liste de tâches, au-dessus des projets ; rend le nombre de tâches montrées (une recherche la filtre).
fn tasks(b: &mut Builder, app: &App) -> usize {
    let query = model::fold(&app.query);
    let found: Vec<&model::Check> = app.data.tasks.iter().filter(|t| query.split_whitespace().all(|w| model::fold(&t.text).contains(w))).collect();
    let adding = app.form == Some(Form::NewTask);
    if found.is_empty() && !adding {
        return 0;
    }
    let left = app.data.tasks.iter().filter(|t| !t.done).count();
    if !fold_head(b, None, format!("Tâches  ·  {left}"), !app.query.is_empty() || !app.tasks_folded, Act::ToggleTasks) {
        b.y += b.sc(G8);
        return found.len();
    }
    task_card(b, app, &found);
    if adding {
        b.y += b.sc(G4);
        b.field(b.x, b.w, "task", "Nouvelle tâche, puis Entrée", "");
        b.y += b.sc(design::H_FIELD);
    }
    b.y += b.sc(G12);
    found.len()
}

/// Titre de section, avec son bouton « + » à droite.
/// Les tâches dans une carte : case ronde, texte à la ligne, filet entre deux.
fn task_card(b: &mut Builder, app: &App, tasks: &[&model::Check]) {
    if tasks.is_empty() {
        return;
    }
    let (side, pad) = (b.sc(G40), b.sc(G12));
    let width = b.w - side - pad;
    let heights: Vec<i32> = tasks.iter().map(|t| if app.form == Some(Form::Task(t.id)) { b.sc(design::H_FIELD + G8) } else { (canvas::text_height(&t.text, design::BODY, b.dpi, width) + b.sc(G18)).max(b.sc(G40)) }).collect();
    b.push(rect(b.x, b.y, b.w, heights.iter().sum()), Draw::Fill { color: oxyde_common::style::card(), radius: design::R_CARD, border: Some(design::bord()) });
    for (i, (t, h)) in tasks.iter().zip(heights).enumerate() {
        if i > 0 {
            b.push(rect(b.x + side, b.y, b.w - side - 1, 1), Draw::Fill { color: design::divider(), radius: 0, border: None });
        }
        if app.form == Some(Form::Task(t.id)) {
            b.y += b.sc(G4);
            b.field(b.x + b.sc(G4), b.w - b.sc(G8), "task_edit", "Texte de la tâche, puis Entrée", &t.text);
            b.y += h - b.sc(G4);
            continue;
        }
        b.hit(rect(b.x + 1, b.y + 1, b.w - 2, h - 2), Act::ToggleTask(t.id), None, None, design::fond_3());
        let line = canvas::text_height("", design::BODY, b.dpi, width);
        let th = canvas::text_height(&t.text, design::BODY, b.dpi, width);
        let top = b.y + (h - th) / 2;
        b.push(rect(b.x, top, side, line), Draw::Mark(Mark::Task(t.done)));
        b.text(rect(b.x + side, top, width, th), t.text.as_str(), design::BODY, if t.done { design::atone() } else { design::texte() }, WRAP);
        b.y += h;
    }
}

/// Titre de section repliable, avec ses boutons à droite ; `true` si elle est dépliée.
fn section(b: &mut Builder, app: &App, title: &'static str, add: Option<Act>, open_all: Option<Act>) -> bool {
    let open = !app.folded.contains(title);
    b.y += b.sc(G12);
    let h = b.sc(design::H_CONTROL_S);
    b.hit(rect(b.x, b.y, b.sc(G200), h), Act::Fold(title), None, None, design::fond_3());
    b.glyph(rect(b.x, b.y, b.sc(G20), h), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, design::atone());
    b.text(rect(b.x + b.sc(G26), b.y, b.sc(G200) - b.sc(G26), h), title, design::BODY_LARGE, design::texte(), LEFT);
    let mut right = b.x + b.w;
    if let Some(act) = add {
        right -= h;
        b.button(rect(right, b.y, h, h), Some(ic::ADD), "", Kind::Quiet, act);
    }
    if let Some(act) = open_all {
        b.scene.tips.push((act.clone(), "Tout ouvrir".into()));
        b.button(rect(right - h - b.sc(G4), b.y, h, h), Some(ic::NEW_WINDOW), "", Kind::Quiet, act);
    }
    b.y += h + b.sc(G6);
    open
}

/// Une ligne cliquable : la zone, une icône à gauche, et la place du texte.
fn row(b: &mut Builder, act: Act, glyph: Option<(&'static str, u32)>, height: i32) -> RECT {
    let r = rect(b.x, b.y, b.w, b.sc(height));
    b.hit(r, act, None, None, design::fond_3());
    if let Some((g, color)) = glyph {
        b.glyph(rect(r.left + b.sc(G6), r.top, b.sc(G20), r.bottom - r.top), g, color);
    }
    b.y = r.bottom + b.sc(G2);
    RECT { left: r.left + b.sc(G36), right: r.right - b.sc(G8), ..r }
}

/// Une ligne dont le texte passe à la ligne ; `aside` est la place gardée à droite. Rend le rectangle de la première ligne.
fn wrapped_row(b: &mut Builder, act: Act, glyph: (&'static str, u32), text: &str, color: u32, aside: i32) -> RECT {
    let width = b.w - b.sc(G36) - b.sc(G8) - aside;
    let th = canvas::text_height(text, design::BODY, b.dpi, width);
    let h = (th + b.sc(G12)).max(b.sc(G32));
    let r = rect(b.x, b.y, b.w, h);
    b.hit(r, act, None, None, design::fond_3());
    // l'icône et la colonne de droite restent en face de la première ligne
    let line = canvas::text_height("", design::BODY, b.dpi, width);
    let top = r.top + if th > line { b.sc(G6) } else { (h - th) / 2 };
    b.glyph(rect(r.left + b.sc(G6), top, b.sc(G20), line), glyph.0, glyph.1);
    b.text(rect(r.left + b.sc(G36), top, width, th), text, design::BODY, color, WRAP);
    b.y = r.bottom + b.sc(G2);
    rect(r.right - b.sc(G8) - aside, top, aside, line)
}

/// Les champs « client » et « titre » d'un projet.
fn identity(b: &mut Builder, client: &str, name: &str) {
    b.field(b.x, b.w, "client", "Nom du client (facultatif)", client);
    b.y += b.sc(design::H_FIELD + G6);
    b.field(b.x, b.w, "name", "Titre du projet, puis Entrée", name);
    b.y += b.sc(design::H_FIELD + G12);
}

fn form_buttons(b: &mut Builder) {
    let (w, h) = (b.sc(G100), b.sc(design::H_BUTTON));
    b.button(rect(b.x + b.w - w, b.y, w, h), None, "Enregistrer", Kind::Primary, Act::Validate);
    b.button(rect(b.x + b.w - 2 * w - b.sc(G8), b.y, w, h), None, "Annuler", Kind::Secondary, Act::Cancel);
    b.y += h + b.sc(G8);
}

fn project(b: &mut Builder, app: &App, id: u64) {
    let Some(p) = app.data.project(id) else { return };
    if app.form == Some(Form::Rename) {
        identity(b, p.client(), &p.name);
    }
    let h = b.sc(design::H_BUTTON);
    // un seul bouton : l'état courant ; au clic, la liste de tous les états
    let r = rect(b.x, b.y, b.sc(G200), h);
    b.hit(r, Act::StateMenu, Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
    b.push(rect(r.left + b.sc(G10), r.top, b.sc(G20), h), Draw::Mark(Mark::State(p.state)));
    b.text(RECT { left: r.left + b.sc(G40), right: r.right - b.sc(G28), ..r }, p.state.label(), design::BODY_STRONG, design::texte(), LEFT);
    b.glyph(rect(r.right - b.sc(G28), r.top, b.sc(G20), h), ic::CHEVRON_DOWN, design::atone());
    b.y += h + b.sc(G8);
    if let Some(label) = p.state.date_label() {
        let lw = b.sc(G110);
        b.text(rect(b.x, b.y, lw, b.sc(design::H_FIELD)), label, design::CAPTION_STRONG, design::texte(), LEFT);
        let value = Day::parse_iso(&p.date).map_or(String::new(), Day::fr);
        b.field(b.x + lw, b.sc(G140), "date", "JJ/MM/AAAA", &value);
        b.y += b.sc(design::H_FIELD + G8);
    }
    links(b, app, p);
    checks(b, app, p);
    notes(b, app, p);
    reminders(b, app, p);
    pieces(b, app, id);
}

fn links(b: &mut Builder, app: &App, p: &model::Project) {
    let all = (p.links.len() > 1).then_some(Act::OpenAll);
    if !section(b, app, "Liens", Some(Act::AddLink), all) {
        return;
    }
    // les icônes côte à côte, à la ligne quand la place manque ; le titre est en infobulle
    let (cell, icon, gap) = (b.sc(G36), b.sc(G20), b.sc(G6));
    let per_row = ((b.w + gap) / (cell + gap)).max(1);
    for (i, l) in p.links.iter().enumerate() {
        let (col, line) = (i as i32 % per_row, i as i32 / per_row);
        let r = rect(b.x + col * (cell + gap), b.y + line * (cell + gap), cell, cell);
        b.hit(r, Act::OpenLink(l.id), Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
        b.push(rect(r.left + (cell - icon) / 2, r.top + (cell - icon) / 2, icon, icon), Draw::SiteIcon(web::icon_path(&app.dir, &l.url)));
        let name = if l.name.is_empty() { model::host_of(&l.url) } else { &l.name };
        b.scene.tips.push((Act::OpenLink(l.id), name.to_string()));
    }
    b.y += (p.links.len() as i32 + per_row - 1) / per_row * (cell + gap);
    if let Some(Form::Link(edit)) = app.form {
        let old = edit.and_then(|i| p.links.iter().find(|l| l.id == i));
        b.y += b.sc(G4);
        b.field(b.x, b.w, "link_name", "Nom du lien", old.map_or("", |l| &l.name));
        b.y += b.sc(design::H_FIELD + G6);
        b.field(b.x, b.w, "link_url", "Adresse (https://…)", old.map_or("", |l| &l.url));
        b.y += b.sc(design::H_FIELD + G8);
        form_buttons(b);
    } else if p.links.is_empty() {
        empty(b, "Aucun lien.");
    }
}

fn empty(b: &mut Builder, s: &str) {
    b.text(rect(b.x, b.y, b.w, b.sc(G24)), s, design::CAPTION, design::atone(), LEFT);
    b.y += b.sc(G24);
}

fn checks(b: &mut Builder, app: &App, p: &model::Project) {
    if !section(b, app, "Cases à cocher", Some(Act::AddCheck), None) {
        return;
    }
    for c in &p.checks {
        if app.form == Some(Form::Check(c.id)) {
            b.field(b.x, b.w, "check_edit", "Texte de la case, puis Entrée", &c.text);
            b.y += b.sc(design::H_FIELD + G2);
            continue;
        }
        let (g, color) = if c.done { (ic::CHECKBOX_DONE, design::texte()) } else { (ic::CHECKBOX, design::atone()) };
        wrapped_row(b, Act::ToggleCheck(c.id), (g, color), &c.text, if c.done { design::atone() } else { design::texte() }, 0);
    }
    if app.form == Some(Form::NewCheck) {
        b.y += b.sc(G4);
        b.field(b.x, b.w, "check", "Nouvelle case, puis Entrée", "");
        b.y += b.sc(design::H_FIELD);
    } else if p.checks.is_empty() {
        empty(b, "Aucune case.");
    }
}

/// La note s'écrit dans la page ; avec plusieurs notes, des onglets choisissent celle montrée.
fn notes(b: &mut Builder, app: &App, p: &model::Project) {
    if !section(b, app, "Notes", Some(Act::AddNote), None) {
        return;
    }
    if p.notes.len() > 1 {
        let gap = b.sc(G4);
        let n = p.notes.len() as i32;
        let w = ((b.w - (n - 1) * gap) / n).min(b.sc(G140));
        for (i, note) in p.notes.iter().enumerate() {
            let first: String = note.text.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
            let label = [note.title.as_str(), first.as_str(), "Note vide"].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            let r = rect(b.x + i as i32 * (w + gap), b.y, w, b.sc(design::H_CONTROL_S));
            let current = app.note == Some(note.id);
            b.hit(r, Act::OpenNote(note.id), current.then(design::selected), Some(design::bord()), design::fond_3());
            if !current {
                b.push(r, Draw::Fill { color: oxyde_common::style::card(), radius: 0, border: Some(design::bord()) });
                b.hit(r, Act::OpenNote(note.id), None, None, design::fond_3());
            }
            b.text(RECT { left: r.left + b.sc(G8), right: r.right - b.sc(G8), ..r }, label, design::CAPTION, design::texte(), LEFT);
        }
        b.y += b.sc(design::H_CONTROL_S + G6);
    }
    // barre de mise en forme et saisie dans le même cadre
    let (bar, body, pad) = (b.sc(G36), b.sc(G200), b.sc(G8));
    b.push(rect(b.x, b.y, b.w, bar + body + pad), Draw::Fill { color: oxyde_common::style::card(), radius: 0, border: Some(design::bord()) });
    let tools = [(ic::BOLD, Format::Bold), (ic::ITALIC, Format::Italic), (ic::UNDERLINE, Format::Underline), (ic::STRIKETHROUGH, Format::Strike), (ic::BULLETS, Format::Bullets)];
    for (i, (g, f)) in tools.into_iter().enumerate() {
        b.button(rect(b.x + b.sc(G2) + i as i32 * b.sc(G36), b.y + b.sc(G2), b.sc(G32), b.sc(G32)), Some(g), "", Kind::Quiet, Act::Format(f));
    }
    b.push(rect(b.x + 1, b.y + bar, b.w - 2, 1), Draw::Fill { color: design::bord(), radius: 0, border: None });
    b.scene.editor = Some(rect(b.x + pad, b.y + bar + pad, b.w - 2 * pad, body - pad));
    b.y += bar + body + pad;
}

fn reminders(b: &mut Builder, app: &App, p: &model::Project) {
    if !section(b, app, "Rappels", Some(Act::AddReminder), None) {
        return;
    }
    let mut sorted: Vec<&model::Reminder> = p.reminders.iter().collect();
    sorted.sort_by(|a, b| (a.notified, &a.at).cmp(&(b.notified, &b.at)));
    for r in &sorted {
        let (g, color) = if r.notified { (ic::CHECK, design::discret()) } else { (ic::BELL, design::texte()) };
        let when = b.sc(G140);
        let side = wrapped_row(b, Act::EditReminder(r.id), (g, color), &r.text, if r.notified { design::atone() } else { design::texte() }, when);
        b.text(side, model::when_fr(&r.at), design::CAPTION, design::atone(), RIGHT);
    }
    if let Some(Form::Reminder(edit)) = app.form {
        let old = edit.and_then(|i| p.reminders.iter().find(|r| r.id == i));
        b.y += b.sc(G4);
        b.field(b.x, b.w, "rem_text", "Texte du rappel", old.map_or("", |r| &r.text));
        b.y += b.sc(design::H_FIELD + G6);
        let half = (b.w - b.sc(G8)) / 2;
        let time = old.and_then(|r| r.at.get(11..)).unwrap_or("09:00");
        b.field(b.x, half, "rem_date", "JJ/MM/AAAA", &app.picked.map_or(String::new(), Day::fr));
        b.field(b.x + half + b.sc(G8), half, "rem_time", "HH:MM", time);
        b.y += b.sc(design::H_FIELD + G8);
        calendar(b, app);
        form_buttons(b);
    } else if p.reminders.is_empty() {
        empty(b, "Aucun rappel.");
    }
}

fn calendar(b: &mut Builder, app: &App) {
    const MONTHS: [&str; 12] = ["Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre"];
    let month = app.month;
    let h = b.sc(design::H_CONTROL_S);
    b.button(rect(b.x, b.y, h, h), Some(ic::CHEVRON_LEFT), "", Kind::Quiet, Act::Month(-1));
    b.text(rect(b.x, b.y, b.w, h), format!("{} {}", MONTHS[(month.m - 1) as usize], month.y), design::BODY, design::texte(), CENTER);
    b.button(rect(b.x + b.w - h, b.y, h, h), Some(ic::CHEVRON_RIGHT), "", Kind::Quiet, Act::Month(1));
    b.y += h;
    let cell = b.w / 7;
    for (i, d) in ["Lu", "Ma", "Me", "Je", "Ve", "Sa", "Di"].iter().enumerate() {
        b.text(rect(b.x + i as i32 * cell, b.y, cell, h), *d, design::CAPTION, design::atone(), CENTER);
    }
    b.y += h;
    let first = Day { d: 1, ..month }.weekday() as i32;
    for d in 1..=month.month_len() {
        let at = first + d as i32 - 1;
        let day = Day { d, ..month };
        let r = rect(b.x + (at % 7) * cell, b.y + (at / 7) * h, cell, h);
        let chosen = app.picked == Some(day);
        let fill = chosen.then(design::principal);
        let today = (day == app.today).then(design::bord);
        b.hit(r, Act::PickDay(day.iso()), fill.or(today.map(|_| design::fond_3())), today.filter(|_| !chosen), if chosen { design::principal() } else { design::fond_3() });
        b.text(r, d.to_string(), design::CAPTION, if chosen { design::sur_principal() } else if day < app.today { design::atone() } else { design::texte() }, CENTER);
    }
    b.y += (first + month.month_len() as i32 + 6) / 7 * h + b.sc(G8);
}

fn pieces(b: &mut Builder, app: &App, id: u64) {
    if !section(b, app, "Pièces jointes", None, None) {
        return;
    }
    let files = store::pieces(&app.dir, id);
    for (name, size) in &files {
        let t = row(b, Act::OpenPiece(name.clone()), Some((ic::ATTACH, design::atone())), G32);
        let sw = b.sc(G72);
        b.text(RECT { right: t.right - sw, ..t }, name, design::BODY, design::texte(), LEFT);
        let shown = if *size >= 1 << 20 { format!("{:.1} Mo", *size as f64 / (1 << 20) as f64).replace('.', ",") } else { format!("{} Ko", size.div_ceil(1024).max(1)) };
        b.text(RECT { left: t.right - sw, ..t }, shown, design::CAPTION, design::atone(), RIGHT);
    }
    empty(b, "Collez (Ctrl+V) ou déposez des fichiers ici, 50 Mo au plus chacun.");
}
