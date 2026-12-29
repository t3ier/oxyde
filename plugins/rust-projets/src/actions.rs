//! Ce que font les clics, le clavier et les menus.
use crate::{app::{self, current, App, Form, View}, model::{self, Day, State}, scene::Act, status::{self, Mark}, store, system, web};
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen};
use oxyde_common::{design::{self, icon as ic}, dialog};

/// Exécute un élément cliqué.
pub fn run(act: Act) {
    // les listes déroulantes ont leur propre boucle de messages : hors de l'emprunt de l'état
    if matches!(act, Act::Add | Act::StateMenu) {
        return dropdown(act);
    }
    let error = app::with(|a| perform(a, act)).flatten();
    if let Some(e) = error {
        alert(&e);
    }
}

pub fn alert(text: &str) {
    if let Some(h) = app::with(|a| a.hwnd) {
        dialog::alert(h, "Gestion de projets", text);
    }
}

/// `Some(message)` : une erreur à montrer, une fois l'état relâché.
fn perform(a: &mut App, act: Act) -> Option<String> {
    a.focus = None;
    let project = current(a);
    match act {
        Act::Pin => {
            a.settings.pinned = !a.settings.pinned;
            crate::apply_topmost(a.hwnd, a.settings.pinned);
            a.save_settings();
            a.relayout();
        }
        Act::Back => back(a),
        Act::ClearSearch => {
            a.query.clear();
            a.set_field("search", "");
            a.want_focus = Some("search");
            a.relayout();
        }
        Act::Add | Act::StateMenu => {}
        Act::NewProject => a.open_form(Some(Form::NewProject), Some("client")),
        Act::NewTask => {
            a.tasks_folded = false;
            a.scroll = 0;
            a.open_form(Some(Form::NewTask), Some("task"));
        }
        Act::Fold(title) => {
            // la note est enregistrée avant que son éditeur ne disparaisse
            a.flush_note();
            if !a.folded.remove(title) {
                a.folded.insert(title);
            }
            a.open_form(None, None);
        }
        Act::AddCheck => {
            a.folded.remove("Cases à cocher");
            a.open_form(Some(Form::NewCheck), Some("check"));
        }
        Act::Toggle(s) => {
            if !a.collapsed.remove(&s) {
                a.collapsed.insert(s);
            }
            a.relayout();
        }
        Act::Open(id) => a.go(View::Project(id)),
        Act::ToggleTasks => {
            a.tasks_folded = !a.tasks_folded;
            a.relayout();
        }
        Act::ToggleTask(id) => {
            let t = a.data.tasks.iter_mut().find(|t| t.id == id)?;
            t.done = !t.done;
            a.save();
            a.relayout();
        }
        Act::Rename => a.open_form(Some(Form::Rename), Some("name")),
        Act::SetState(s) => set_state(a, project?, s),
        Act::AddLink if a.folded.remove("Liens") => a.open_form(Some(Form::Link(None)), Some("link_name")),
        Act::AddLink => a.open_form(Some(Form::Link(None)), Some("link_name")),
        Act::OpenLink(id) => {
            let url = a.data.project(project?)?.links.iter().find(|l| l.id == id)?.url.clone();
            if !system::shell_open(&model::clean_url(&url)?) {
                return Some("Impossible d'ouvrir ce lien.".into());
            }
        }
        Act::OpenAll => web::open_all(&a.data.project(project?)?.links.iter().map(|l| l.url.clone()).collect::<Vec<_>>()),
        Act::ToggleCheck(id) => {
            let c = a.data.project_mut(project?)?.checks.iter_mut().find(|c| c.id == id)?;
            c.done = !c.done;
            a.save();
            a.relayout();
        }
        Act::AddNote => {
            a.folded.remove("Notes");
            a.flush_note();
            let id = a.data.new_id();
            a.data.project_mut(project?)?.notes.push(model::Note { id, ..Default::default() });
            a.save();
            a.show_note(Some(id));
        }
        Act::OpenNote(id) => {
            a.flush_note();
            a.show_note(Some(id));
        }
        Act::Format(f) => {
            a.editor.as_ref()?.format(f);
            a.note_changed();
        }
        Act::AddReminder => {
            a.folded.remove("Rappels");
            open_reminder(a, None);
        }
        Act::EditReminder(id) => open_reminder(a, Some(id)),
        Act::Month(delta) => {
            a.month = a.month.month_shift(delta);
            a.relayout();
        }
        Act::PickDay(iso) => {
            a.picked = Day::parse_iso(&iso);
            let shown = a.picked.map_or_else(String::new, Day::fr);
            a.set_field("rem_date", &shown);
            a.relayout();
        }
        Act::OpenPiece(name) => {
            if !system::shell_open(&store::pieces_dir(&a.dir, project?).join(&name).to_string_lossy()) {
                return Some(format!("Impossible d'ouvrir « {name} »."));
            }
        }
        Act::Validate => return submit(a, ""),
        Act::Cancel => a.open_form(None, None),
    }
    None
}

impl App {
    pub fn save_settings(&self) {
        if !self.preview {
            oxyde_common::guard::ResultExt::log_err(store::set_settings(&self.dir, self.settings), "projets", "réglages de la fenêtre");
        }
    }
}

/// Le menu déroulé sous le bouton « + » ou sous le bouton d'état : une fenêtre flottante, rien n'est poussé dans la page.
fn dropdown(act: Act) {
    let Some(Some((h, pt, current))) = app::with(|a| {
        let i = a.scene.items.iter().find(|i| i.act.as_ref() == Some(&act))?;
        let r = a.on_screen(i);
        let mut pt = POINT { x: r.left, y: r.bottom + a.sc(design::ESP_4) };
        // SAFETY: fenêtre du fil ; `pt` est converti sur place.
        unsafe { ClientToScreen(a.hwnd, &mut pt) };
        let current = crate::app::current(a).and_then(|id| a.data.project(id)).map(|p| p.state);
        Some((a.hwnd, pt, current))
    }) else {
        return;
    };
    if act == Act::Add {
        let items = [(1, "Nouveau projet", ic::FOLDER), (2, "Nouvelle tâche", ic::CHECKBOX_DONE)];
        match system::menu_at(h, &items, pt, &[], 0) {
            1 => run(Act::NewProject),
            2 => run(Act::NewTask),
            _ => {}
        }
        return;
    }
    let items: Vec<(u32, &str, &'static str)> = State::CHOICES.iter().enumerate().map(|(n, s)| (n as u32 + 1, s.label(), "")).collect();
    let images: Vec<_> = State::CHOICES.iter().enumerate().map(|(n, s)| (n as u32 + 1, status::bitmap(Mark::State(*s)))).collect();
    let marked = State::CHOICES.iter().position(|s| Some(*s) == current).map_or(0, |n| n as u32 + 1);
    let picked = system::menu_at(h, &items, pt, &images, marked);
    if let Some(s) = State::CHOICES.get((picked as usize).wrapping_sub(1)) {
        run(Act::SetState(*s));
    }
}

pub fn back(a: &mut App) {
    a.go(View::List);
}

fn set_state(a: &mut App, id: u64, state: State) {
    if let Some(p) = a.data.project_mut(id)
        && p.state != state
    {
        p.state = state;
        p.date.clear();
        p.date_notified = false;
        a.save();
    }
    a.open_form(None, None);
}

fn open_reminder(a: &mut App, edit: Option<u64>) {
    let day = edit
        .and_then(|id| a.data.project(current(a)?)?.reminders.iter().find(|r| r.id == id))
        .and_then(|r| Day::parse_iso(&r.at))
        .unwrap_or_else(|| a.today.plus(1));
    a.picked = Some(day);
    a.month = Day { d: 1, ..day };
    a.open_form(Some(Form::Reminder(edit)), Some("rem_text"));
}

/// Entrée dans un champ, ou « Enregistrer ». `key` est le champ, vide pour le bouton.
pub fn submit(a: &mut App, key: &str) -> Option<String> {
    let project = current(a);
    if key == "search" {
        let first = State::LIST.iter().find_map(|s| model::group(&a.data, *s, &a.query).first().map(|p| p.id))?;
        a.go(View::Project(first));
        return None;
    }
    if key == "check" {
        let text = a.field_text("check").trim().to_string();
        if !text.is_empty() {
            let id = a.data.new_id();
            a.data.project_mut(project?)?.checks.push(model::Check { id, text, done: false });
            a.save();
            a.set_field("check", "");
            a.want_focus = Some("check");
            a.relayout();
        } else {
            a.open_form(None, None);
        }
        return None;
    }
    if key == "task" {
        let text = a.field_text("task").trim().to_string();
        if !text.is_empty() {
            let id = a.data.new_id();
            a.data.tasks.push(model::Check { id, text, done: false });
            a.save();
            a.set_field("task", "");
            a.want_focus = Some("task");
            a.relayout();
        } else {
            a.open_form(None, None);
        }
        return None;
    }
    if key == "date" {
        let text = a.field_text("date");
        let day = Day::parse_fr(&text, a.today);
        if day.is_none() && !text.trim().is_empty() {
            return Some("Date non reconnue : écrivez JJ/MM/AAAA.".into());
        }
        let p = a.data.project_mut(project?)?;
        p.date = day.map_or_else(String::new, Day::iso);
        p.date_notified = false;
        a.save();
        a.open_form(None, None);
        return None;
    }
    // Entrée dans le client d'un projet encore sans titre : passer au titre
    if key == "client" && a.field_text("name").trim().is_empty() {
        if let Some(h) = a.fields.get("name") {
            // SAFETY: champ enfant vivant.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(*h) };
        }
        return None;
    }
    match a.form? {
        Form::NewTask | Form::NewCheck => {}
        Form::NewProject => {
            let name = a.field_text("name").trim().to_string();
            if name.is_empty() {
                return None;
            }
            let id = a.data.new_id();
            let client = Some(a.field_text("client").trim().to_string());
            a.data.projects.push(model::Project { id, client, name, ..Default::default() });
            a.save();
            a.go(View::Project(id));
        }
        Form::Rename => {
            let name = a.field_text("name").trim().to_string();
            if !name.is_empty() {
                let client = a.field_text("client").trim().to_string();
                let p = a.data.project_mut(project?)?;
                (p.client, p.name) = (Some(client), name);
                a.save();
            }
            a.open_form(None, None);
        }
        Form::Check(id) => {
            let text = a.field_text("check_edit").trim().to_string();
            if !text.is_empty() {
                a.data.project_mut(project?)?.checks.iter_mut().find(|c| c.id == id)?.text = text;
                a.save();
            }
            a.open_form(None, None);
        }
        Form::Task(id) => {
            let text = a.field_text("task_edit").trim().to_string();
            if !text.is_empty() {
                a.data.tasks.iter_mut().find(|t| t.id == id)?.text = text;
                a.save();
            }
            a.open_form(None, None);
        }
        Form::Link(edit) => {
            let Some(url) = model::clean_url(&a.field_text("link_url")) else {
                return Some("Adresse non reconnue : seules les adresses web (http, https) sont acceptées.".into());
            };
            let name = a.field_text("link_name").trim().to_string();
            let name = if name.is_empty() { model::host_of(&url).to_string() } else { name };
            let id = edit.unwrap_or_else(|| a.data.new_id());
            let p = a.data.project_mut(project?)?;
            match p.links.iter_mut().find(|l| l.id == id) {
                Some(l) => (l.name, l.url) = (name, url),
                None => p.links.push(model::Link { id, name, url, ..Default::default() }),
            }
            a.save();
            a.open_form(None, None);
            a.refresh_icons(project?);
        }
        Form::Reminder(edit) => {
            let text = a.field_text("rem_text").trim().to_string();
            let day = Day::parse_fr(&a.field_text("rem_date"), a.today);
            let time = model::parse_time(&a.field_text("rem_time"));
            let (Some(day), Some(time)) = (day, time) else { return Some("Indiquez une date (JJ/MM/AAAA) et une heure (HH:MM).".into()) };
            if text.is_empty() {
                return Some("Indiquez le texte du rappel.".into());
            }
            let at = format!("{} {time}", day.iso());
            if at <= format!("{} {}", a.today.iso(), system::now().1) {
                return Some("Ce moment est déjà passé.".into());
            }
            let id = edit.unwrap_or_else(|| a.data.new_id());
            let p = a.data.project_mut(project?)?;
            let new = model::Reminder { id, text, at, notified: false };
            match p.reminders.iter_mut().find(|r| r.id == id) {
                Some(r) => *r = new,
                None => p.reminders.push(new),
            }
            a.save();
            a.open_form(None, None);
        }
    }
    None
}

/// Menu du clic droit sur un élément, puis son action.
pub fn context(act: Act) {
    const OPEN: u32 = 1;
    const EDIT: u32 = 2;
    const DELETE: u32 = 3;
    const FOLDER: u32 = 4;
    let open = (OPEN, "Ouvrir", ic::NEW_WINDOW);
    let edit = (EDIT, "Modifier", ic::EDIT);
    let delete = (DELETE, "Supprimer", ic::DELETE);
    let items = match act {
        Act::Open(_) | Act::OpenNote(_) => vec![open, delete],
        Act::OpenLink(_) => vec![open, edit, delete],
        Act::ToggleCheck(_) | Act::ToggleTask(_) | Act::EditReminder(_) => vec![edit, delete],
        Act::OpenPiece(_) => vec![open, (FOLDER, "Afficher dans le dossier", ic::FOLDER_OPEN), delete],
        Act::Rename => vec![(EDIT, "Renommer", ic::RENAME), (DELETE, "Supprimer le projet", ic::DELETE)],
        _ => return,
    };
    let Some(h) = app::with(|a| a.hwnd) else { return };
    match system::menu(h, &items) as u32 {
        OPEN => run(act),
        EDIT => match act {
            Act::OpenLink(id) => _ = app::with(|a| a.open_form(Some(Form::Link(Some(id))), Some("link_name"))),
            Act::ToggleCheck(id) => _ = app::with(|a| a.open_form(Some(Form::Check(id)), Some("check_edit"))),
            Act::ToggleTask(id) => _ = app::with(|a| a.open_form(Some(Form::Task(id)), Some("task_edit"))),
            _ => run(act),
        },
        FOLDER => {
            if let Act::OpenPiece(name) = &act
                && let Some(path) = app::with(|a| current(a).map(|p| store::pieces_dir(&a.dir, p).join(name))).flatten()
            {
                oxyde_common::reveal(&path.to_string_lossy());
            }
        }
        DELETE => delete_item(h, act),
        _ => {}
    }
}

fn delete_item(h: windows_sys::Win32::Foundation::HWND, act: Act) {
    let question = match &act {
        Act::Open(_) | Act::Rename => Some("Supprimer ce projet, avec ses notes et ses pièces jointes ?"),
        Act::OpenNote(_) => Some("Supprimer cette note ?"),
        Act::OpenLink(_) => Some("Supprimer ce lien ?"),
        Act::OpenPiece(_) => Some("Supprimer cette pièce jointe ?"),
        _ => None,
    };
    if question.is_some_and(|q| !dialog::confirm(h, "Gestion de projets", q, "Supprimer", "Annuler", true)) {
        return;
    }
    app::with(|a| {
        if let Act::Open(id) = act {
            remove_project(a, id);
            return;
        }
        if let Act::ToggleTask(id) = act {
            a.data.tasks.retain(|t| t.id != id);
            a.save();
            a.open_form(None, None);
            return;
        }
        let Some(pid) = current(a) else { return };
        match act {
            Act::Rename => return remove_project(a, pid),
            Act::OpenPiece(name) => {
                oxyde_common::guard::ResultExt::log_err(std::fs::remove_file(store::pieces_dir(&a.dir, pid).join(name)), "projets", "suppression d'une pièce jointe");
            }
            other => {
                // la saisie en cours est d'abord enregistrée, sur la note qu'elle concerne
                a.flush_note();
                let deleted_note = matches!(other, Act::OpenNote(_));
                let Some(p) = a.data.project_mut(pid) else { return };
                match other {
                    Act::OpenNote(id) => p.notes.retain(|x| x.id != id),
                    Act::OpenLink(id) => p.links.retain(|x| x.id != id),
                    Act::ToggleCheck(id) => p.checks.retain(|x| x.id != id),
                    Act::EditReminder(id) => p.reminders.retain(|x| x.id != id),
                    _ => {}
                }
                let first = p.notes.first().map(|n| n.id);
                a.save();
                if deleted_note {
                    // l'éditeur ne doit pas rester sur la note supprimée : la saisie suivante serait perdue
                    a.note = first;
                    a.editor = None;
                }
            }
        }
        a.open_form(None, None);
    });
}

fn remove_project(a: &mut App, id: u64) {
    a.data.projects.retain(|p| p.id != id);
    a.save();
    // le dossier peut ne pas exister : un projet sans pièce jointe
    let _ = std::fs::remove_dir_all(store::pieces_dir(&a.dir, id));
    a.go(View::List);
}

/// Déplace un lien à la position `index` de la liste (glisser).
pub fn move_link(a: &mut App, id: u64, index: usize) {
    let Some(pid) = current(a) else { return };
    let Some(p) = a.data.project_mut(pid) else { return };
    let Some(from) = p.links.iter().position(|l| l.id == id) else { return };
    let to = if index > from { index - 1 } else { index };
    if to != from {
        let l = p.links.remove(from);
        p.links.insert(to.min(p.links.len()), l);
        a.save();
    }
    a.relayout();
}

#[cfg(test)]
mod tests;
