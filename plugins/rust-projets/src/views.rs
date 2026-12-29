//! Mise en page des écrans : la liste des projets, la fiche d'un projet, l'en-tête d'une note.
use crate::{app::{App, Form, View}, canvas::{self, CENTER, LEFT, RIGHT, WRAP}, model::{self, Day, State}, scene::*, store, web};
use oxyde_common::design::{self, gab::*, icon as ic, Teinte};
use windows_sys::Win32::Foundation::RECT;

/// La hauteur de la zone fixe du haut (titre, puis barre de la vue).
pub fn header_height(view: &View) -> i32 {
    match view {
        View::List => G84,
        View::Project(_) => G40,
        View::Note(..) => G110 + G10,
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
        View::Note(..) => {}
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
            b.field(b.x, b.w - bw - b.sc(G8), "search", "Rechercher", &app.query);
            b.button(rect(b.x + b.w - bw, b.y, bw, bw), Some(ic::ADD), "", Kind::Primary, Act::Add);
        }
        View::Project(id) | View::Note(id, _) => {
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
    if let View::Note(p, n) = app.view {
        let title = app.data.project(p).and_then(|p| p.notes.iter().find(|x| x.id == n)).map_or(String::new(), |n| n.title.clone());
        b.y = h + b.sc(G4);
        b.field(b.x, b.w, "note_title", "Titre de la note", &title);
        b.y += b.sc(design::H_FIELD + G8);
        let tools = [(ic::BOLD, Format::Bold), (ic::ITALIC, Format::Italic), (ic::UNDERLINE, Format::Underline), (ic::STRIKETHROUGH, Format::Strike), (ic::BULLETS, Format::Bullets)];
        for (i, (g, f)) in tools.into_iter().enumerate() {
            b.button(rect(b.x + i as i32 * b.sc(G36), b.y, b.sc(G32), b.sc(G32)), Some(g), "", Kind::Quiet, Act::Format(f));
        }
    }
}

fn list(b: &mut Builder, app: &App) {
    if app.form == Some(Form::AddMenu) {
        let rows = [(ic::FOLDER, design::teinte(Teinte::Jaune), "Nouveau projet", Act::NewProject, false), (ic::CHECKBOX_DONE, design::teinte(Teinte::Bleu), "Nouvelle tâche", Act::NewTask, false)];
        menu(b, b.x + b.w - b.sc(G200), b.sc(G200), rows);
    }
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
        if !fold_head(b, Some(state.symbol()), format!("{}  ·  {}", state.group(), projects.len()), open, Act::Toggle(state)) {
            b.y += b.sc(G4);
            continue;
        }
        for p in projects {
            let mut info = vec![];
            if let (Some(label), Some(day)) = (p.state.date_label(), Day::parse_iso(&p.date)) {
                info.push(format!("{label} {}", day.fr()));
            }
            if let Some(r) = p.reminders.iter().filter(|r| !r.notified).min_by(|a, b| a.at.cmp(&b.at)) {
                info.push(format!("Rappel {}", model::when_fr(&r.at)));
            }
            let done = p.checks.iter().filter(|c| c.done).count();
            if !p.checks.is_empty() {
                info.push(format!("{done}/{} cases", p.checks.len()));
            }
            // client sur la première ligne, titre dessous, puis les dates
            let mut lines = vec![];
            if !p.client().is_empty() {
                lines.push((p.client().to_string(), design::BODY_STRONG, design::texte()));
                lines.push((p.name.clone(), design::BODY, design::texte_2()));
            } else {
                lines.push((p.name.clone(), design::BODY_STRONG, design::texte()));
            }
            if !info.is_empty() {
                lines.push((info.join("  ·  "), design::CAPTION, design::atone()));
            }
            let line = b.sc(G18);
            let row = rect(b.x, b.y, b.w, (lines.len() as i32 * line + b.sc(G20)).max(b.sc(G48)));
            b.hit(row, Act::Open(p.id), Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
            let mut y = row.top + (row.bottom - row.top - lines.len() as i32 * line) / 2;
            let (g, color) = state.symbol();
            b.glyph(rect(row.left + b.sc(G10), y, b.sc(G20), line), g, color);
            let tx = row.left + b.sc(G40);
            for (text, t, color) in lines {
                b.text(rect(tx, y, row.right - tx - b.sc(G10), line), text, t, color, LEFT);
                y += line;
            }
            b.y = row.bottom + b.sc(G8);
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
fn fold_head(b: &mut Builder, symbol: Option<(&'static str, u32)>, title: String, open: bool, act: Act) -> bool {
    let head = rect(b.x, b.y, b.w, b.sc(design::H_ROW_S));
    b.hit(head, act, None, None, design::fond_3());
    b.glyph(rect(b.x, b.y, b.sc(G24), head.bottom - head.top), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, design::atone());
    let mut left = b.x + b.sc(G28);
    if let Some((g, color)) = symbol {
        b.glyph(rect(left, b.y, b.sc(G20), head.bottom - head.top), g, color);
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
    if !app.query.is_empty() && found.is_empty() {
        return 0;
    }
    let left = app.data.tasks.iter().filter(|t| !t.done).count();
    if !fold_head(b, None, format!("Tâches  ·  {left}"), !app.query.is_empty() || !app.tasks_folded, Act::ToggleTasks) {
        b.y += b.sc(G8);
        return found.len();
    }
    for t in &found {
        if app.form == Some(Form::Task(t.id)) {
            b.field(b.x, b.w, "task_edit", "Texte de la tâche, puis Entrée", &t.text);
            b.y += b.sc(design::H_FIELD + G2);
            continue;
        }
        let (g, color) = if t.done { (ic::CHECKBOX_DONE, design::texte()) } else { (ic::CHECKBOX, design::atone()) };
        wrapped_row(b, Act::ToggleTask(t.id), (g, color), &t.text, if t.done { design::atone() } else { design::texte() }, 0);
    }
    if app.query.is_empty() {
        b.y += b.sc(G4);
        b.field(b.x, b.w, "task", "Ajouter une tâche, puis Entrée", "");
        b.y += b.sc(design::H_FIELD);
    }
    b.y += b.sc(G12);
    found.len()
}

/// Titre de section, avec son bouton « + » à droite.
fn section(b: &mut Builder, title: &str, add: Option<Act>, extra: Option<(&str, Act)>) {
    b.y += b.sc(G12);
    let h = b.sc(design::H_CONTROL_S);
    b.text(rect(b.x, b.y, b.w, h), title, design::BODY_LARGE, design::texte(), LEFT);
    let mut right = b.x + b.w;
    if let Some(act) = add {
        right -= h;
        b.button(rect(right, b.y, h, h), Some(ic::ADD), "", Kind::Quiet, act);
    }
    if let Some((label, act)) = extra {
        let w = b.sc(G110 + G10);
        b.button(rect(right - w - b.sc(G8), b.y, w, h), Some(ic::NEW_WINDOW), label, Kind::Secondary, act);
    }
    b.y += h + b.sc(G6);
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

/// Une liste déroulée dans la page : symbole coloré puis libellé, l'élément courant sur fond de sélection.
fn menu<const N: usize>(b: &mut Builder, x: i32, w: i32, rows: [(&'static str, u32, &str, Act, bool); N]) {
    let (h, pad) = (b.sc(design::H_BUTTON), b.sc(G4));
    b.push(rect(x, b.y, w, N as i32 * h + 2 * pad), Draw::Fill { color: oxyde_common::style::card(), radius: design::R_CARD, border: Some(design::bord()) });
    b.y += pad;
    for (g, color, label, act, current) in rows {
        let r = rect(x + pad, b.y, w - 2 * pad, h);
        b.hit(r, act, current.then(design::selected), None, design::fond_3());
        b.glyph(rect(r.left + b.sc(G6), r.top, b.sc(G20), h), g, color);
        b.text(RECT { left: r.left + b.sc(G36), ..r }, label, design::BODY, design::texte(), LEFT);
        b.y += h;
    }
    b.y += pad + b.sc(G8);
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
    let (g, color) = p.state.symbol();
    b.glyph(rect(r.left + b.sc(G10), r.top, b.sc(G20), h), g, color);
    b.text(RECT { left: r.left + b.sc(G40), right: r.right - b.sc(G28), ..r }, p.state.label(), design::BODY_STRONG, design::texte(), LEFT);
    b.glyph(rect(r.right - b.sc(G28), r.top, b.sc(G20), h), ic::CHEVRON_DOWN, design::atone());
    b.y += h + b.sc(G8);
    if app.form == Some(Form::StateMenu) {
        let rows = State::CHOICES.map(|s| (s.symbol().0, s.symbol().1, s.label(), Act::SetState(s), p.state == s));
        menu(b, b.x, b.sc(G200), rows);
    }
    if let Some(label) = p.state.date_label() {
        let lw = b.sc(G110);
        b.text(rect(b.x, b.y, lw, b.sc(design::H_FIELD)), label, design::CAPTION_STRONG, design::texte(), LEFT);
        let value = Day::parse_iso(&p.date).map_or(String::new(), Day::fr);
        b.field(b.x + lw, b.sc(G140), "date", "JJ/MM/AAAA", &value);
        b.y += b.sc(design::H_FIELD + G8);
    }
    links(b, app, p);
    checks(b, app, p);
    notes(b, p);
    reminders(b, app, p);
    pieces(b, app, id);
}

fn links(b: &mut Builder, app: &App, p: &model::Project) {
    let all = (p.links.len() > 1).then_some(("Tout ouvrir", Act::OpenAll));
    section(b, "Liens", Some(Act::AddLink), all);
    for l in &p.links {
        let t = row(b, Act::OpenLink(l.id), None, G32);
        let icon = b.sc(G16);
        b.push(rect(b.x + b.sc(G8), t.top + (t.bottom - t.top - icon) / 2, icon, icon), Draw::SiteIcon(web::icon_path(&app.dir, &l.url)));
        b.text(t, if l.name.is_empty() { model::host_of(&l.url) } else { &l.name }, design::BODY, design::texte(), LEFT);
    }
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
    section(b, "Cases à cocher", None, None);
    for c in &p.checks {
        if app.form == Some(Form::Check(c.id)) {
            b.field(b.x, b.w, "check_edit", "Texte de la case, puis Entrée", &c.text);
            b.y += b.sc(design::H_FIELD + G2);
            continue;
        }
        let (g, color) = if c.done { (ic::CHECKBOX_DONE, design::texte()) } else { (ic::CHECKBOX, design::atone()) };
        wrapped_row(b, Act::ToggleCheck(c.id), (g, color), &c.text, if c.done { design::atone() } else { design::texte() }, 0);
    }
    b.y += b.sc(G4);
    b.field(b.x, b.w, "check", "Ajouter une case, puis Entrée", "");
    b.y += b.sc(design::H_FIELD);
}

fn notes(b: &mut Builder, p: &model::Project) {
    section(b, "Notes", Some(Act::AddNote), None);
    for n in &p.notes {
        let t = row(b, Act::OpenNote(n.id), Some((ic::PAGE, design::atone())), G42);
        let title = if n.title.is_empty() { "Sans titre" } else { &n.title };
        b.text(rect(t.left, t.top + b.sc(G3), t.right - t.left, b.sc(G18)), title, design::BODY, design::texte(), LEFT);
        let preview: String = n.text.split_whitespace().take(20).collect::<Vec<_>>().join(" ");
        b.text(rect(t.left, t.top + b.sc(G20), t.right - t.left, b.sc(G18)), preview, design::CAPTION, design::atone(), LEFT);
    }
    if p.notes.is_empty() {
        empty(b, "Aucune note.");
    }
}

fn reminders(b: &mut Builder, app: &App, p: &model::Project) {
    section(b, "Rappels", Some(Act::AddReminder), None);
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
    section(b, "Pièces jointes", None, None);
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
