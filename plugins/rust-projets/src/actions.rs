//! Ce que font les clics, le clavier et les menus.
use crate::{app::{self, current, App, Form, View}, model::{self, Day, State}, scene::{Act, Page}, status::{self, Mark}, store, system, trash::{self, Thing, What}, web};
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen};
use oxyde_common::{design::{self, icon as ic}, dialog};

/// Exécute un élément cliqué.
pub fn run(act: Act) {
    crate::tip::hide();
    // les listes déroulantes ont leur propre boucle de messages : hors de l'emprunt de l'état
    if matches!(act, Act::Add | Act::StateMenu) {
        return dropdown(act);
    }
    // le sélecteur de fichiers et les confirmations ont aussi leur boucle de messages
    match act {
        Act::AddPiece => return pick_pieces(),
        Act::Purge(id) => return purge(Some(id)),
        Act::EmptyTrash => return purge(None),
        _ => {}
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
        Act::Menu => {
            a.menu = !a.menu;
            // le clavier quitte le champ qui va disparaître
            // SAFETY: fenêtre du fil.
            unsafe { windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus(a.hwnd) };
            a.relayout();
        }
        Act::CloseMenu => {
            if a.menu {
                a.menu = false;
                a.relayout();
            }
        }
        Act::Show(page) => a.go(match page {
            Page::List => View::List,
            Page::Today => View::Today,
            Page::Trash => View::Trash,
        }),
        Act::Inert | Act::AddPiece | Act::Purge(_) | Act::EmptyTrash => {}
        Act::Restore(id) => return restore(a, id),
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
    let to = if matches!(a.view, View::Project(_)) { a.origin } else { View::List };
    a.go(to);
}

fn pick_pieces() {
    let Some(Some((h, project))) = app::with(|a| current(a).map(|p| (a.hwnd, p))) else { return };
    let files = system::pick_files(h);
    if !files.is_empty() {
        app::with(|a| {
            a.folded.remove("Pièces jointes");
            a.attach(project, files, false);
        });
    }
}

/// Supprime définitivement une entrée de la corbeille, ou toutes (`None`), après confirmation.
fn purge(id: Option<u64>) {
    let Some(h) = app::with(|a| a.hwnd) else { return };
    let question = if id.is_some() { "Supprimer définitivement cet élément ?" } else { "Vider la corbeille ? Son contenu sera supprimé définitivement." };
    if !dialog::confirm(h, "Gestion de projets", question, "Supprimer", "Annuler", true) {
        return;
    }
    app::with(|a| {
        let ids: Vec<u64> = id.map_or_else(|| a.data.trash.iter().map(|t| t.id).collect(), |x| vec![x]);
        let gone: Vec<_> = ids.into_iter().flat_map(|x| trash::purge(&mut a.data, x)).collect();
        a.save();
        // les fichiers ne partent qu'une fois les données enregistrées
        if !a.save_failed {
            for t in gone {
                let folder = match t.thing {
                    Thing::Project(p) => store::pieces_dir(&a.dir, p.id),
                    Thing::Piece(_) => store::binned_dir(&a.dir, t.id),
                    _ => continue,
                };
                let _ = std::fs::remove_dir_all(folder);
            }
        }
        a.relayout();
    });
}

fn restore(a: &mut App, id: u64) -> Option<String> {
    let (today, time) = system::now();
    let mut error = None;
    for t in trash::restore(&mut a.data, id, &format!("{} {time}", today.iso())) {
        let (Thing::Piece(name), Some(project)) = (&t.thing, t.project) else { continue };
        let from = store::binned_dir(&a.dir, t.id).join(name);
        if let Err(e) = store::move_file(&from, &store::pieces_dir(&a.dir, project)) {
            oxyde_common::guard::crash_log("projets", &format!("restauration d'une pièce jointe : {e}"));
            error = Some(format!("« {name} » n'a pas pu être restaurée : {e}"));
            // le fichier est toujours à la corbeille : son entrée y reste
            a.data.trash.push(t);
            continue;
        }
        let _ = std::fs::remove_dir(store::binned_dir(&a.dir, t.id));
    }
    a.save();
    a.relayout();
    error
}

/// Dépose une tâche ou une case devant `before` (`None` : en dernier).
pub fn move_row(a: &mut App, held: Act, before: Option<u64>) {
    let moved = match held {
        Act::ToggleTask(id) => model::move_before(&mut a.data.tasks, |x| x.id, id, before),
        Act::ToggleCheck(id) => current(a).and_then(|p| a.data.project_mut(p)).is_some_and(|p| model::move_before(&mut p.checks, |x| x.id, id, before)),
        _ => false,
    };
    if moved {
        a.save();
    }
    a.relayout();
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
        // dans « Aujourd'hui », la ligne est un rappel ou une date : « Supprimer » viserait tout le projet
        Act::Open(_) if app::with(|a| a.view == View::Today) == Some(true) => vec![open],
        Act::Open(_) | Act::OpenNote(_) => vec![open, delete],
        Act::OpenLink(_) => vec![open, edit, delete],
        Act::ToggleCheck(_) | Act::ToggleTask(_) | Act::EditReminder(_) => vec![edit, delete],
        Act::OpenPiece(_) => vec![open, (FOLDER, "Afficher dans le dossier", ic::FOLDER_OPEN), delete],
        Act::Rename => vec![(EDIT, "Renommer", ic::RENAME), (DELETE, "Supprimer le projet", ic::DELETE)],
        _ => return,
    };
    let Some(h) = app::with(|a| a.hwnd) else { return };
    crate::tip::hide();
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

/// Met un élément à la corbeille. Un projet demande confirmation : il quitte l'écran avec tout son contenu.
fn delete_item(h: windows_sys::Win32::Foundation::HWND, act: Act) {
    if matches!(act, Act::Open(_) | Act::Rename) && !dialog::confirm(h, "Gestion de projets", "Mettre ce projet à la corbeille ?", "Supprimer", "Annuler", true) {
        return;
    }
    let error = app::with(|a| {
        // la saisie en cours est d'abord enregistrée, sur la note qu'elle concerne
        a.flush_note();
        let today = a.today.iso();
        let pid = current(a);
        let what = match (&act, pid) {
            (Act::Open(id), _) => What::Project(*id),
            (Act::ToggleTask(id), _) => What::Task(*id),
            (Act::Rename, Some(p)) => What::Project(p),
            (Act::OpenNote(id), Some(p)) => What::Note(p, *id),
            (Act::OpenLink(id), Some(p)) => What::Link(p, *id),
            (Act::ToggleCheck(id), Some(p)) => What::Check(p, *id),
            (Act::EditReminder(id), Some(p)) => What::Reminder(p, *id),
            (Act::OpenPiece(name), Some(p)) => return bin_piece(a, p, name),
            _ => return None,
        };
        if trash::bin(&mut a.data, what, &today).is_none() {
            return None;
        }
        a.save();
        match what {
            What::Project(_) if pid.is_some() => {
                a.go(View::List);
                return None;
            }
            What::Note(p, _) => {
                // l'éditeur ne doit pas rester sur la note supprimée : la saisie suivante serait perdue
                a.note = a.data.project(p).and_then(|p| p.notes.first()).map(|n| n.id);
                a.editor = None;
            }
            _ => {}
        }
        a.open_form(None, None);
        None
    });
    if let Some(Some(e)) = error {
        alert(&e);
    }
}

fn bin_piece(a: &mut App, project: u64, name: &str) -> Option<String> {
    let mut error = None;
    let entry = trash::put(&mut a.data, Some(project), Thing::Piece(name.to_string()), &a.today.iso());
    if let Err(e) = store::move_file(&store::pieces_dir(&a.dir, project).join(name), &store::binned_dir(&a.dir, entry)) {
        oxyde_common::guard::crash_log("projets", &format!("pièce jointe à la corbeille : {e}"));
        error = Some(format!("« {name} » n'a pas pu être supprimée : {e}"));
        a.data.trash.retain(|t| t.id != entry);
    }
    a.save();
    a.open_form(None, None);
    error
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
