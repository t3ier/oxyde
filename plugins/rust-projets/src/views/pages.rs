//! Le menu de gauche et les pages « Aujourd'hui » et « Corbeille ».
use super::{card_row, check_card};
use crate::{agenda, app::{App, Form, View}, canvas::{CENTER, LEFT}, model::{self, Day}, scene::*, system, trash::Thing};
use oxyde_common::design::{self, gab::*, icon as ic};

/// Le panneau qui s'ouvre sur la gauche, sous la barre de titre ; un clic à côté le referme.
pub(super) fn drawer(b: &mut Builder, app: &App, width: i32) {
    let top = b.sc(oxyde_common::frame::H_CAPTION);
    let bottom = app.client().bottom;
    b.scroll = false;
    let around = rect(0, top, width, bottom - top);
    b.scene.items.push(Item { r: around, draw: Draw::Scrim, act: Some(Act::CloseMenu), hover: None, scroll: false });
    let w = b.sc(G200);
    b.push(rect(0, top, w, bottom - top), Draw::Fill { color: oxyde_common::style::card(), radius: 0, border: Some(design::bord()) });
    // le panneau lui-même ne referme rien
    b.scene.items.push(Item { r: rect(0, top, w, bottom - top), draw: Draw::Nothing, act: Some(Act::Inert), hover: Some(oxyde_common::style::card()), scroll: false });
    let today = agenda::agenda(&app.data, app.today, &system::now().1).count();
    let entries = [
        (Page::List, ic::FOLDER, "Projets", app.data.projects.len(), app.view == View::List),
        (Page::Today, ic::CALENDAR, "Aujourd'hui", today, app.view == View::Today),
        (Page::Trash, ic::DELETE, "Corbeille", app.data.trash.len(), app.view == View::Trash),
    ];
    let h = b.sc(G40);
    let mut y = top + b.sc(G8);
    for (page, glyph, label, count, here) in entries {
        let r = rect(b.sc(G6), y, w - b.sc(G12), h);
        b.hit(r, Act::Show(page), here.then(design::selected), None, design::fond_3());
        b.glyph(rect(r.left + b.sc(G8), y, b.sc(G20), h), glyph, design::texte_2());
        b.text(rect(r.left + b.sc(G36), y, b.sc(G110), h), label, if here { design::BODY_STRONG } else { design::BODY }, design::texte(), LEFT);
        if count > 0 {
            b.text(rect(r.right - b.sc(G40), y, b.sc(G32), h), count.to_string(), design::CAPTION, design::atone(), CENTER);
        }
        y += h + b.sc(G2);
    }
}

/// Une page sans rien à montrer.
pub(super) fn empty(b: &mut Builder, glyph: &'static str, title: &str, hint: &str) {
    b.y += b.sc(G40);
    b.push(rect(b.x, b.y, b.w, b.sc(G40)), Draw::Glyph { g: glyph, px: design::ICON_XL, color: design::discret() });
    b.y += b.sc(G48);
    b.text(rect(b.x, b.y, b.w, b.sc(G20)), title, design::HEADING, design::texte(), CENTER);
    b.y += b.sc(G22);
    b.text(rect(b.x, b.y, b.w, b.sc(G20)), hint, design::CAPTION, design::atone(), CENTER);
    b.y += b.sc(G22);
}

pub(super) fn today(b: &mut Builder, app: &App) {
    let a = agenda::agenda(&app.data, app.today, &system::now().1);
    let tasks: Vec<&model::Check> = app.data.tasks.iter().filter(|t| !t.done || app.form == Some(Form::Task(t.id))).collect();
    if a.late.is_empty() && a.today.is_empty() && a.soon.is_empty() && tasks.is_empty() {
        return empty(b, ic::CALENDAR, "Rien pour aujourd'hui", "Les rappels et les dates prévues apparaissent ici.");
    }
    for (title, list) in [("En retard", &a.late), ("Aujourd'hui", &a.today), ("Dans les 7 jours", &a.soon)] {
        if list.is_empty() {
            continue;
        }
        heading(b, title, list.len());
        let card = b.open_card();
        for (i, e) in list.iter().enumerate() {
            let glyph = if e.reminder { ic::BELL } else { ic::CALENDAR };
            let late = e.past && !e.reminder;
            let color = if late { design::teinte(design::Teinte::Orange) } else if e.past { design::discret() } else { design::principal() };
            let text = if e.past && e.reminder { design::atone() } else { design::texte() };
            card_row(b, i == 0, Act::Open(e.project), Draw::Glyph { g: glyph, px: design::ICON_S, color }, &e.title, text, Some((e.detail.clone(), design::atone())));
        }
        b.close_card(card);
        b.y += b.sc(G6);
    }
    if !tasks.is_empty() {
        heading(b, "Tâches à faire", tasks.len());
        check_card(b, app, &tasks, Act::ToggleTask, Form::Task, "task_edit");
    }
}

/// Un titre de rubrique qui ne se replie pas.
fn heading(b: &mut Builder, title: &str, count: usize) {
    b.text(rect(b.x, b.y, b.w, b.sc(design::H_CONTROL_S)), format!("{title}  ·  {count}"), design::BODY_STRONG, design::texte_2(), LEFT);
    b.y += b.sc(design::H_CONTROL_S + G6);
}

pub(super) fn bin(b: &mut Builder, app: &App) {
    if app.data.trash.is_empty() {
        return empty(b, ic::DELETE, "La corbeille est vide", "Ce que vous supprimez peut être restauré d'ici.");
    }
    let (w, h) = (b.sc(G150), b.sc(design::H_BUTTON));
    b.button(rect(b.x + b.w - w, b.y, w, h), Some(ic::DELETE), "Vider la corbeille", Kind::Secondary, Act::EmptyTrash);
    b.y += h + b.sc(G12);
    let card = b.open_card();
    // la plus récente en tête
    for (i, t) in app.data.trash.iter().rev().enumerate() {
        let (kind, label) = t.describe();
        let project = t.project.and_then(|p| app.data.project(p).map(model::Project::label).or_else(|| app.data.trash.iter().find_map(|x| match &x.thing {
            Thing::Project(q) if q.id == p => Some(q.label()),
            _ => None,
        })));
        let when = Day::parse_iso(&t.deleted).map_or_else(String::new, Day::fr);
        let detail = [Some(kind.to_string()), Some(when), project].into_iter().flatten().collect::<Vec<_>>().join("  ·  ");
        let side = b.sc(design::H_CONTROL_S);
        let buttons = 2 * side + b.sc(G8);
        let top = b.y;
        let full = b.w;
        b.w -= buttons;
        card_row(b, i == 0, Act::Inert, Draw::Glyph { g: glyph_of(&t.thing), px: design::ICON_S, color: design::atone() }, &label, design::texte(), Some((detail, design::atone())));
        b.w = full;
        let y = top + (b.y - top - side) / 2;
        b.icon_button(rect(b.x + full - buttons, y, side, side), ic::UNDO, Act::Restore(t.id), "Restaurer");
        b.icon_button(rect(b.x + full - side - b.sc(G4), y, side, side), ic::CLOSE, Act::Purge(t.id), "Supprimer définitivement");
    }
    b.close_card(card);
}

fn glyph_of(t: &Thing) -> &'static str {
    match t {
        Thing::Project(_) => ic::FOLDER,
        Thing::Task(_) | Thing::Check(_) => ic::CHECKBOX_DONE,
        Thing::Note(_) => ic::EDIT,
        Thing::Link(_) => ic::LINK,
        Thing::Reminder(_) => ic::BELL,
        Thing::Piece(_) => ic::FILE,
    }
}
