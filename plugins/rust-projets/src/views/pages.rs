//! Le menu de gauche et les pages « Accueil », « Rappels », « Tâches » et « Corbeille ».
use super::{card_row, check_card, mark_head, new_project, project::reminder_form, project_group};
use crate::{agenda, app::{App, Form, View}, canvas::{CENTER, LEFT}, model::{self, Check, Day, Reminder}, scene::*, status::Mark, trash::Thing};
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
    let tasks = app.data.tasks.iter().filter(|t| !t.done).count();
    let reminders = app.data.reminders.iter().filter(|r| !r.done).count();
    let home = tasks + reminders + agenda::projects(&app.data, app.today, "").iter().map(|(_, list)| list.len()).sum::<usize>();
    // par ordre alphabétique, la corbeille à part en bas
    let entries = [
        (Page::Home, ic::HOME, "Accueil", home, app.view == View::Home),
        (Page::List, ic::FOLDER, "Projets", app.data.projects.len(), app.view == View::List),
        (Page::Reminders, ic::BELL, "Rappels", reminders, app.view == View::Reminders),
        (Page::Tasks, ic::CHECKBOX_DONE, "Tâches", tasks, app.view == View::Tasks),
        (Page::Trash, ic::DELETE, "Corbeille", app.data.trash.iter().filter(|t| t.describe().is_some()).count(), app.view == View::Trash),
    ];
    let h = b.sc(G40);
    let mut y = top + b.sc(G8);
    for (page, glyph, label, count, here) in entries {
        if page == Page::Trash {
            y = bottom - b.sc(G8) - h;
        }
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

/// Les tâches actives, les rappels à venir et les projets des prochains jours ; une recherche porte sur tout, terminé compris.
pub(super) fn home(b: &mut Builder, app: &App) {
    new_project(b, app);
    own_reminder_form(b, app);
    let (active, done) = model::split_tasks(&app.data.tasks, &app.query);
    let done = if app.query.is_empty() { vec![] } else { done };
    let (coming, past) = model::split_reminders(&app.data.reminders, &app.query);
    let past = if app.query.is_empty() { vec![] } else { past };
    let groups = agenda::projects(&app.data, app.today, &app.query);
    if active.is_empty() && done.is_empty() && coming.is_empty() && past.is_empty() && groups.is_empty() && app.form.is_none() {
        let (title, hint) = if app.query.is_empty() { ("Rien pour les prochains jours", "Tâches, rappels et projets de la semaine apparaissent ici.") } else { ("Aucun résultat", "Essayez d'autres mots.") };
        return empty(b, ic::HOME, title, hint);
    }
    task_group(b, app, Page::Home, "Tâches", &active, false);
    task_group(b, app, Page::Home, "Tâches terminées", &done, true);
    reminder_group(b, app, Page::Home, "Rappels", &coming, false);
    reminder_group(b, app, Page::Home, "Rappels terminés", &past, true);
    for (state, list) in &groups {
        project_group(b, app, Page::Home, *state, list);
    }
}

fn task_group(b: &mut Builder, app: &App, page: Page, title: &str, items: &[&Check], done: bool) {
    let adding = !done && app.form == Some(Form::NewTask);
    if (items.is_empty() && !adding) || !mark_head(b, app, page, Mark::Task(done), title, items.len()) {
        return;
    }
    check_card(b, app, items, Act::ToggleTask, Form::Task, "task_edit");
    if adding {
        b.field(b.x, b.w, "task", "Nouvelle tâche, puis Entrée", "");
        b.y += b.sc(design::H_FIELD + G8);
    }
    b.y += b.sc(G6);
}

fn own_reminder_form(b: &mut Builder, app: &App) {
    if let Some(Form::OwnReminder(edit)) = app.form {
        reminder_form(b, app, edit.and_then(|i| app.data.reminders.iter().find(|r| r.id == i)));
    }
}

fn reminder_group(b: &mut Builder, app: &App, page: Page, title: &str, items: &[&Reminder], done: bool) {
    if items.is_empty() || !mark_head(b, app, page, Mark::Reminder(done), title, items.len()) {
        return;
    }
    let card = b.open_card();
    for (i, r) in items.iter().enumerate() {
        // annoncé mais pas encore coché : sa date se remarque
        let when = if r.notified && !done { design::alerte() } else { design::atone() };
        let color = if done { design::atone() } else { design::texte() };
        card_row(b, i == 0, Act::ToggleReminder(r.id), Draw::Mark(Mark::Reminder(done)), &r.text, color, Some((model::when_fr(&r.at), when)), 0);
    }
    b.close_card(card);
    b.y += b.sc(G6);
}

/// Les rappels à venir, puis les terminés.
pub(super) fn reminders(b: &mut Builder, app: &App) {
    own_reminder_form(b, app);
    let (coming, past) = model::split_reminders(&app.data.reminders, &app.query);
    if coming.is_empty() && past.is_empty() && app.form.is_none() {
        let (title, hint) = if app.query.is_empty() { ("Aucun rappel", "Créez-en un avec le bouton « + ».") } else { ("Aucun résultat", "Essayez d'autres mots.") };
        return empty(b, ic::BELL, title, hint);
    }
    reminder_group(b, app, Page::Reminders, "Actifs", &coming, false);
    reminder_group(b, app, Page::Reminders, "Terminés", &past, true);
}

/// Les tâches actives, puis les terminées.
pub(super) fn tasks(b: &mut Builder, app: &App) {
    let (active, done) = model::split_tasks(&app.data.tasks, &app.query);
    let adding = app.form == Some(Form::NewTask);
    if active.is_empty() && done.is_empty() && !adding {
        let (title, hint) = if app.query.is_empty() { ("Aucune tâche", "Créez-en une avec le bouton « + ».") } else { ("Aucun résultat", "Essayez d'autres mots.") };
        return empty(b, ic::CHECKBOX_DONE, title, hint);
    }
    task_group(b, app, Page::Tasks, "Actives", &active, false);
    task_group(b, app, Page::Tasks, "Terminées", &done, true);
}

pub(super) fn bin(b: &mut Builder, app: &App) {
    // la plus récente en tête
    let entries: Vec<_> = app.data.trash.iter().rev().filter_map(|t| Some((t, t.describe()?))).collect();
    if entries.is_empty() {
        return empty(b, ic::DELETE, "La corbeille est vide", "Les projets et les tâches supprimés peuvent être restaurés d'ici.");
    }
    let (w, h) = (b.sc(G150), b.sc(design::H_BUTTON));
    b.button(rect(b.x + b.w - w, b.y, w, h), Some(ic::DELETE), "Vider la corbeille", Kind::Secondary, Act::EmptyTrash);
    b.y += h + b.sc(G12);
    let card = b.open_card();
    for (i, (t, (kind, label))) in entries.iter().enumerate() {
        let when = Day::parse_iso(&t.deleted).map_or_else(String::new, Day::fr);
        let detail = format!("{kind}  ·  {when}");
        let glyph = if matches!(t.thing, Thing::Project(_)) { ic::FOLDER } else { ic::CHECKBOX_DONE };
        let side = b.sc(design::H_CONTROL_S);
        let buttons = 2 * side + b.sc(G8);
        let top = b.y;
        card_row(b, i == 0, Act::Row, Draw::Glyph { g: glyph, px: design::ICON_S, color: design::atone() }, label, design::texte(), Some((detail, design::atone())), buttons);
        let y = top + (b.y - top - side) / 2;
        b.row_button(rect(b.x + b.w - buttons, y, side, side), ic::PUT_BACK, Act::Restore(t.id), "Restaurer");
        b.row_button(rect(b.x + b.w - side - b.sc(G4), y, side, side), ic::CLOSE, Act::Purge(t.id), "Supprimer définitivement");
    }
    b.close_card(card);
}
