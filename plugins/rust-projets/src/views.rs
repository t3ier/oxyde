//! Mise en page des écrans : l'en-tête, la liste des projets et les composants communs (rubrique, carte, ligne, formulaire).
//! La fiche d'un projet est dans `views/project.rs`.
use crate::{app::{App, Form, View}, canvas::{self, LEFT, RIGHT, WRAP}, model::{self, Day, State}, scene::*, status::Mark, toast};
use oxyde_common::design::{self, gab::*, icon as ic};
use windows_sys::Win32::Foundation::RECT;

mod pages;
mod project;

/// La hauteur de la zone fixe du haut (titre, puis recherche dans la liste).
pub fn header_height(view: &View) -> i32 {
    match view {
        View::List | View::Tasks | View::Reminders | View::Home => G84,
        _ => G40,
    }
}

pub fn build(app: &App, dpi: i32, width: i32) -> Scene {
    let mut b = Builder { scene: Scene::default(), dpi, x: 0, w: 0, y: 0, scroll: false };
    b.x = b.sc(G16);
    b.w = width - 2 * b.x;
    header(&mut b, app, width);
    b.scroll = true;
    b.y = b.sc(header_height(&app.view)) + b.sc(G12);
    match app.view {
        View::List => list(&mut b, app),
        View::Tasks => pages::tasks(&mut b, app),
        View::Reminders => pages::reminders(&mut b, app),
        View::Home => pages::home(&mut b, app),
        View::Trash => pages::bin(&mut b, app),
        View::Project(id) => project::page(&mut b, app, id),
    }
    if app.toast.is_some() {
        b.y += b.sc(toast::SPACE); // la dernière ligne reste accessible au-dessus du bandeau
    }
    b.scene.height = b.y + b.sc(G16);
    toast::build(&mut b, app);
    if app.menu {
        pages::drawer(&mut b, app, width);
    }
    b.scene
}

fn header(b: &mut Builder, app: &App, width: i32) {
    let h = b.sc(oxyde_common::frame::H_CAPTION);
    // rangée du haut : fond de carte fermé par un filet, comme dans Oxyde
    b.push(rect(0, 0, width, h), Draw::Fill { color: design::titre(), radius: 0, border: None });
    b.push(rect(0, h - 1, width, 1), Draw::Fill { color: design::bord(), radius: 0, border: None });
    // à droite : la croix (dessinée par le cadre commun), puis l'épingle
    let side = b.sc(G32);
    let pin = rect(width - b.sc(G46 + G4) - side, b.sc(G4), side, side);
    let (kind, tip) = if app.settings.pinned { (Kind::Selected, "Ne plus garder au premier plan") } else { (Kind::Quiet, "Garder au premier plan") };
    b.scene.tips.push((Act::Pin, tip.into()));
    b.button(pin, Some(ic::PIN), "", kind, Act::Pin);
    let mut left = b.sc(G46);
    if matches!(app.view, View::Project(_)) {
        b.icon_button(rect(b.sc(G8), b.sc(G4), side, side), ic::BACK, Act::Back, "Retour");
    } else {
        b.icon_button(rect(b.sc(G8), b.sc(G4), side, side), ic::MENU, Act::Menu, "Menu");
    }
    let title = match app.view {
        View::Home => "Accueil",
        View::Tasks => "Tâches",
        View::Reminders => "Rappels",
        View::Trash => "Corbeille",
        _ => "Gestion de projets",
    };
    left = left.max(b.x);
    b.text(rect(left, 0, pin.left - left - b.sc(G8), h), title, design::BODY_STRONG, design::texte(), LEFT);
    let (add, tip) = match app.view {
        View::List => (Act::NewProject, "Nouveau projet"),
        View::Tasks => (Act::NewTask, "Nouvelle tâche"),
        View::Reminders => (Act::NewReminder, "Nouveau rappel"),
        View::Home => (Act::AddMenu, "Ajouter une tâche, un rappel ou un projet"),
        _ => return,
    };
    let bw = b.sc(design::H_FIELD);
    b.y = h + b.sc(G8);
    b.scene.tips.push((add.clone(), tip.into()));
    b.button(rect(b.x, b.y, bw, bw), Some(ic::ADD), "", Kind::Primary, add);
    let (x, w) = (b.x + bw + b.sc(G8), b.w - bw - b.sc(G8));
    let clear = !app.query.is_empty();
    b.field_padded(x, w, "search", "Rechercher", &app.query, b.sc(G32), b.sc(if clear { G32 } else { G10 }));
    b.glyph(rect(x + b.sc(G6), b.y, b.sc(G20), bw), ic::SEARCH, design::atone());
    if clear {
        b.icon_button(rect(x + w - b.sc(G30), b.y + b.sc(G2), b.sc(G28), b.sc(G28)), ic::CLOSE, Act::ClearSearch, "Effacer la recherche");
    }
}

fn list(b: &mut Builder, app: &App) {
    new_project(b, app);
    let mut shown = 0;
    for state in State::LIST {
        let projects = model::group(&app.data, state, &app.query);
        shown += projects.len();
        project_group(b, app, Page::List, state, &projects);
    }
    if shown == 0 && app.form.is_none() {
        let (title, hint) = if app.query.is_empty() { ("Aucun projet", "Créez-en un avec le bouton « + ».") } else { ("Aucun résultat", "Essayez d'autres mots.") };
        pages::empty(b, ic::FOLDER, title, hint);
    }
}

fn new_project(b: &mut Builder, app: &App) {
    if app.form == Some(Form::NewProject) {
        let form = begin_form(b, "Nouveau projet");
        identity(b, "", "");
        end_form(b, form, "Créer");
    }
}

/// L'en-tête repliable d'un groupe de projets ou de tâches ; `true` s'il est déplié.
fn mark_head(b: &mut Builder, app: &App, page: Page, mark: Mark, title: &str, count: usize) -> bool {
    // une recherche ouvre tous les groupes, les terminés compris
    let open = !app.query.is_empty() || !app.collapsed.contains(&(page, mark));
    group_head(b, Some(mark), title, count, open, Act::Toggle(page, mark), 0);
    open
}

fn project_group(b: &mut Builder, app: &App, page: Page, state: State, projects: &[&model::Project]) {
    if projects.is_empty() || !mark_head(b, app, page, Mark::State(state), state.group(), projects.len()) {
        return;
    }
    for p in projects {
        project_card(b, p);
    }
    b.y += b.sc(G6);
}

/// Un projet en carte : le client, puis le titre (à la ligne s'il est long) ; planifié ou terminé, sa date en haut à droite.
fn project_card(b: &mut Builder, p: &model::Project) {
    let (pad, line) = (b.sc(G12), b.sc(G18));
    let client = p.client();
    let date = if matches!(p.state, State::Planifie | State::Termine) { Day::parse_iso(&p.date) } else { None };
    let full = b.w - 2 * pad;
    // la première ligne laisse la place à la date
    let first = full - if date.is_some() { b.sc(G16 + G6 + G72 + G8) } else { 0 };
    let (title, width) = if client.is_empty() { (design::BODY_STRONG, first) } else { (design::BODY, full) };
    let th = canvas::text_height(&p.name, title, b.dpi, width).max(line);
    let ch = if client.is_empty() { 0 } else { line };
    let r = rect(b.x, b.y, b.w, ch + th + b.sc(G20));
    b.hit(r, Act::Open(p.id), Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
    let top = r.top + b.sc(G10);
    if ch > 0 {
        b.text(rect(r.left + pad, top, first, ch), client, design::BODY_STRONG, design::texte(), LEFT);
    }
    b.text(rect(r.left + pad, top + ch, width, th), p.name.as_str(), title, if ch > 0 { design::texte_2() } else { design::texte() }, WRAP);
    if let Some(day) = date {
        let icon = b.sc(G16);
        let left = r.right - pad - icon;
        b.glyph(rect(left, top, icon, line), ic::CALENDAR, design::principal());
        b.text(rect(left - b.sc(G6 + G72), top, b.sc(G72), line), day.fr(), design::CAPTION, design::atone(), RIGHT);
    }
    b.y = r.bottom + b.sc(G6);
}

/// L'en-tête d'une rubrique, le même partout : chevron, pastille éventuelle, titre et nombre. `buttons` réserve à droite la place
/// de ses boutons. Rend son rectangle.
fn group_head(b: &mut Builder, mark: Option<Mark>, title: &str, count: usize, open: bool, act: Act, buttons: i32) -> RECT {
    let head = rect(b.x, b.y, b.w, b.sc(design::H_CONTROL_S));
    b.hit(RECT { right: head.right - buttons, ..head }, act, None, None, design::fond_3());
    let height = head.bottom - head.top;
    b.glyph(rect(b.x, b.y, b.sc(G20), height), if open { ic::CHEVRON_DOWN } else { ic::CHEVRON_RIGHT }, design::atone());
    let mut left = b.x + b.sc(G24);
    if let Some(mark) = mark {
        // au titre d'un groupe, un cercle vide passerait pour une case à cocher
        let shown = match mark {
            Mark::Task(false) => Mark::Tasks,
            Mark::Reminder(false) => Mark::Reminders,
            other => other,
        };
        b.push(rect(left, b.y, b.sc(G20), height), Draw::Mark(shown));
        left += b.sc(G26);
    }
    let text = if count > 0 { format!("{title}  ·  {count}") } else { title.to_string() };
    b.text(RECT { left, right: head.right - buttons, ..head }, text, design::BODY_STRONG, design::texte_2(), LEFT);
    b.y = head.bottom + b.sc(G6);
    head
}

/// Une ligne d'une carte-liste (tâche, case, rappel, pièce jointe) : un repère à gauche, le texte à la ligne, et une précision
/// facultative dessous. Un filet la sépare de la précédente. `buttons` réserve à droite la place de ses boutons ; le filet prend
/// alors toute la largeur.
#[allow(clippy::too_many_arguments)]
fn card_row(b: &mut Builder, first: bool, act: Act, lead: Draw, text: &str, color: u32, sub: Option<(String, u32)>, buttons: i32) {
    let (side, pad) = (b.sc(G40), b.sc(G12));
    let width = b.w - side - pad - buttons;
    let line = canvas::text_height("", design::BODY, b.dpi, width);
    let th = canvas::text_height(text, design::BODY, b.dpi, width);
    let sh = if sub.is_some() { b.sc(G18) } else { 0 };
    let h = (th + sh + b.sc(G18)).max(b.sc(G40));
    if !first {
        let inset = if buttons > 0 { 1 } else { side };
        b.push(rect(b.x + inset, b.y, b.w - inset - 1, 1), Draw::Fill { color: design::divider(), radius: 0, border: None });
    }
    b.hit(rect(b.x + 1, b.y + 1, b.w - 2, h - 2), act, None, None, design::fond_3());
    let top = b.y + (h - th - sh) / 2;
    b.push(rect(b.x, top, side, line), lead);
    b.text(rect(b.x + side, top, width, th), text, design::BODY, color, WRAP);
    if let Some((sub, color)) = sub {
        b.text(rect(b.x + side, top + th, width, sh), sub, design::CAPTION, color, LEFT);
    }
    b.y += h;
}

/// Une carte de cases rondes (tâches ou cases d'un projet) ; l'une d'elles peut être en cours de modification.
fn check_card(b: &mut Builder, app: &App, items: &[&model::Check], toggle: fn(u64) -> Act, editing: fn(u64) -> Form, key: &'static str) {
    if items.is_empty() {
        return;
    }
    let card = b.open_card();
    for (i, c) in items.iter().enumerate() {
        if app.form == Some(editing(c.id)) {
            b.y += b.sc(G4);
            b.field(b.x + b.sc(G4), b.w - b.sc(G8), key, "Texte, puis Entrée", &c.text);
            b.y += b.sc(design::H_FIELD + G4);
            continue;
        }
        card_row(b, i == 0, toggle(c.id), Draw::Mark(Mark::Task(c.done)), &c.text, if c.done { design::atone() } else { design::texte() }, None, 0);
    }
    b.close_card(card);
}

/// Ouvre une carte de saisie titrée ; les champs suivants s'y placent en retrait.
fn begin_form(b: &mut Builder, title: &str) -> usize {
    let card = b.open_card();
    b.x += b.sc(G12);
    b.w -= b.sc(G24);
    b.y += b.sc(G10);
    b.text(rect(b.x, b.y, b.w, b.sc(G20)), title, design::BODY_STRONG, design::texte(), LEFT);
    b.y += b.sc(G28);
    card
}

/// Ferme la carte de saisie avec ses deux boutons.
fn end_form(b: &mut Builder, card: usize, submit: &str) {
    let (w, h) = (b.sc(G100), b.sc(design::H_BUTTON));
    b.y += b.sc(G4);
    b.button(rect(b.x + b.w - w, b.y, w, h), None, submit, Kind::Primary, Act::Validate);
    b.button(rect(b.x + b.w - 2 * w - b.sc(G8), b.y, w, h), None, "Annuler", Kind::Secondary, Act::Cancel);
    b.y += h + b.sc(G12);
    b.x -= b.sc(G12);
    b.w += b.sc(G24);
    b.close_card(card);
}

/// Les champs « client » et « titre » d'un projet.
fn identity(b: &mut Builder, client: &str, name: &str) {
    b.field(b.x, b.w, "client", "Nom du client (facultatif)", client);
    b.y += b.sc(design::H_FIELD + G8);
    b.field(b.x, b.w, "name", "Titre du projet", name);
    b.y += b.sc(design::H_FIELD + G8);
}
