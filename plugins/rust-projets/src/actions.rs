//! Ce que font les clics, le clavier et les menus.
use crate::{agenda, app::{self, current, App, Form, View}, model::{self, Day, State}, scene::{Act, Page}, status::{self, Mark}, store, system, toast::Undo, trash::{self, Thing, What}, web};
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ClientToScreen};
use oxyde_common::{design::{self, icon as ic}, dialog};

/// Exécute un élément cliqué.
pub fn run(act: Act) {
    crate::tip::hide();
    // les menus, le sélecteur de fichiers et les confirmations ont leur boucle de messages : hors de l'emprunt de l'état
    match act {
        Act::StateMenu => return state_menu(),
        Act::AddMenu => return add_menu(),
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
        dialog::alert(h, "Pilot", text);
    }
}

/// `Some(message)` : une erreur à montrer, une fois l'état relâché.
pub fn perform(a: &mut App, act: Act) -> Option<String> {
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
            Page::Tasks => View::Tasks,
            Page::Reminders => View::Reminders,
            Page::Home => View::Home,
            Page::Trash => View::Trash,
        }),
        Act::Inert | Act::Row | Act::StateMenu | Act::AddMenu | Act::AddPiece | Act::Purge(_) | Act::EmptyTrash => {}
        Act::Restore(id) => restore(a, id),
        Act::ClearSearch => {
            a.query.clear();
            a.set_field("search", "");
            a.want_focus = Some("search");
            a.relayout();
        }
        Act::NewProject => {
            a.scroll = 0;
            a.open_form(Some(Form::NewProject), Some("client"));
        }
        Act::NewTask => {
            // filtrée par une recherche, la nouvelle tâche ne se verrait pas
            a.query.clear();
            a.collapsed.retain(|(_, mark)| *mark != Mark::Task(false));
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
            a.folded.remove("Tâches");
            a.open_form(Some(Form::NewCheck), Some("check"));
        }
        Act::Toggle(page, mark) => {
            if !a.collapsed.remove(&(page, mark)) {
                a.collapsed.insert((page, mark));
            }
            a.relayout();
        }
        Act::Open(id) => a.go(View::Project(id)),
        Act::ToggleTask(id) => toggle_task(a, id)?,
        Act::Undo => undo(a)?,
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
            open_reminder(a, Form::Reminder(None));
        }
        Act::EditReminder(id) => open_reminder(a, Form::Reminder(Some(id))),
        Act::NewReminder => {
            // comme pour une tâche : le nouveau rappel doit se voir
            a.query.clear();
            a.collapsed.retain(|(_, mark)| *mark != Mark::Reminder(false));
            a.scroll = 0;
            open_reminder(a, Form::OwnReminder(None));
        }
        Act::ToggleReminder(id) => toggle_reminder(a, id)?,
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

/// Le point de l'écran d'où se déroule le menu d'un bouton.
fn below(a: &App, act: Act) -> Option<POINT> {
    let r = a.on_screen(a.scene.items.iter().find(|i| i.act.as_ref() == Some(&act))?);
    let mut pt = POINT { x: r.left, y: r.bottom + a.sc(design::ESP_4) };
    // SAFETY: fenêtre du fil ; `pt` est converti sur place.
    unsafe { ClientToScreen(a.hwnd, &mut pt) };
    Some(pt)
}

fn add_menu() {
    let Some(Some((h, pt))) = app::with(|a| Some((a.hwnd, below(a, Act::AddMenu)?))) else { return };
    match system::menu_at(h, &[(1, "Nouvelle tâche", ic::CHECKBOX_DONE), (2, "Nouveau rappel", ic::BELL), (3, "Nouveau projet", ic::FOLDER)], pt, &[], 0) {
        1 => run(Act::NewTask),
        2 => run(Act::NewReminder),
        3 => run(Act::NewProject),
        _ => {}
    }
}

/// Le menu déroulé sous le bouton d'état : une fenêtre flottante, rien n'est poussé dans la page.
fn state_menu() {
    let Some(Some((h, pt, current))) = app::with(|a| {
        let current = crate::app::current(a).and_then(|id| a.data.project(id)).map(|p| p.state);
        Some((a.hwnd, below(a, Act::StateMenu)?, current))
    }) else {
        return;
    };
    let items: Vec<(u32, &str, &'static str)> = State::CHOICES.iter().enumerate().map(|(n, s)| (n as u32 + 1, s.label(), "")).collect();
    let images: Vec<_> = State::CHOICES.iter().enumerate().map(|(n, s)| (n as u32 + 1, status::bitmap(Mark::State(*s)))).collect();
    let marked = State::CHOICES.iter().position(|s| Some(*s) == current).map_or(0, |n| n as u32 + 1);
    let picked = system::menu_at(h, &items, pt, &images, marked);
    if let Some(s) = State::CHOICES.get((picked as usize).wrapping_sub(1)) {
        run(Act::SetState(*s));
    }
}

pub fn back(a: &mut App) {
    let to = if matches!(a.view, View::Project(_)) { a.origin } else { View::Home };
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
    if !dialog::confirm(h, "Pilot", question, "Supprimer", "Annuler", true) {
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

fn restore(a: &mut App, id: u64) {
    let (today, time) = system::now();
    trash::restore(&mut a.data, id, &format!("{} {time}", today.iso()));
    a.save();
    a.relayout();
}

/// Coche ou décoche une tâche ; terminée, elle peut être reprise par le bandeau.
fn toggle_task(a: &mut App, id: u64) -> Option<()> {
    let t = a.data.tasks.iter_mut().find(|t| t.id == id)?;
    t.done = !t.done;
    t.done_at = if t.done { system::now_ms() } else { 0 };
    if t.done {
        a.show_toast(Undo::Done(id));
    } else if a.toast.as_ref().is_some_and(|t| t.undo == Undo::Done(id)) {
        a.toast = None;
    }
    a.save();
    a.relayout();
    Some(())
}

/// Coche ou décoche un rappel de l'accueil. Passé depuis plus d'un jour, il se terminerait aussitôt : on demande une nouvelle date.
fn toggle_reminder(a: &mut App, id: u64) -> Option<()> {
    let (today, time) = system::now();
    let r = a.data.reminders.iter_mut().find(|r| r.id == id)?;
    if r.done && r.expired(&format!("{} {time}", today.iso())) {
        a.scroll = 0;
        open_reminder(a, Form::OwnReminder(Some(id)));
        return Some(());
    }
    r.done = !r.done;
    r.done_at = if r.done { system::now_ms() } else { 0 };
    if r.done {
        a.show_toast(Undo::ReminderDone(id));
    } else if a.toast.as_ref().is_some_and(|t| t.undo == Undo::ReminderDone(id)) {
        a.toast = None;
    }
    a.save();
    a.relayout();
    Some(())
}

/// Le bouton du bandeau : la tâche redevient active, ou sort de la corbeille et reprend sa place.
fn undo(a: &mut App) -> Option<()> {
    match a.toast.take()?.undo {
        Undo::Done(id) => {
            if let Some(t) = a.data.tasks.iter_mut().find(|t| t.id == id) {
                (t.done, t.done_at) = (false, 0);
            }
        }
        Undo::ReminderDone(id) => {
            if let Some(r) = a.data.reminders.iter_mut().find(|r| r.id == id) {
                (r.done, r.done_at) = (false, 0);
            }
        }
        Undo::Deleted { entry, task, before } => {
            // une tâche n'a pas de rappel : l'heure de la restauration ne sert pas
            trash::restore(&mut a.data, entry, "");
            model::move_before(&mut a.data.tasks, |t| t.id, task, before);
        }
    }
    a.save();
    a.relayout();
    Some(())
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
    let date = if state == State::Termine { a.today.iso() } else { String::new() };
    if let Some(p) = a.data.project_mut(id)
        && p.state != state
    {
        p.state = state;
        p.date = date;
        p.date_notified = false;
        a.save();
    }
    a.open_form(None, None);
}

/// Les rappels que concerne la saisie : ceux du projet ouvert, ou ceux de l'accueil.
fn reminders_of(a: &mut App, form: Form) -> Option<&mut Vec<model::Reminder>> {
    match form {
        Form::OwnReminder(_) => Some(&mut a.data.reminders),
        _ => current(a).and_then(|p| a.data.project_mut(p)).map(|p| &mut p.reminders),
    }
}

fn open_reminder(a: &mut App, form: Form) {
    let edit = match form {
        Form::Reminder(id) | Form::OwnReminder(id) => id,
        _ => return,
    };
    let day = edit
        .and_then(|id| reminders_of(a, form)?.iter().find(|r| r.id == id))
        .and_then(|r| Day::parse_iso(&r.at))
        .unwrap_or_else(|| a.today.plus(1));
    a.picked = Some(day);
    a.month = Day { d: 1, ..day };
    a.open_form(Some(form), Some("rem_text"));
}

/// Enregistre la date de l'état telle qu'elle est écrite dans son champ : `Some(true)` si elle a changé, `None` si elle ne se lit pas.
pub fn save_date(a: &mut App) -> Option<bool> {
    let Some(project) = current(a).filter(|_| a.fields.contains_key("date")) else { return Some(false) };
    let text = a.field_text("date");
    let Some(p) = a.data.project_mut(project) else { return Some(false) };
    let day = if p.state == State::Termine { Day::parse_fr_past(&text, a.today) } else { Day::parse_fr(&text, a.today) };
    if day.is_none() && !text.trim().is_empty() {
        return None;
    }
    if day == Day::parse_iso(&p.date) {
        return Some(false);
    }
    p.date = day.map_or_else(String::new, Day::iso);
    // une date déjà arrivée fait passer le projet « En cours » sous les yeux de l'utilisateur : rien à annoncer
    p.date_notified = day.is_some_and(|d| d <= a.today);
    model::start_due(&mut a.data, a.today);
    a.save();
    Some(true)
}

/// Entrée dans un champ, ou « Enregistrer ». `key` est le champ, vide pour le bouton.
pub fn submit(a: &mut App, key: &str) -> Option<String> {
    let project = current(a);
    if key == "search" {
        let first = match a.view {
            View::List => State::LIST.iter().find_map(|s| model::group(&a.data, *s, &a.query).first().map(|p| p.id))?,
            View::Home => agenda::projects(&a.data, a.today, &a.query).first()?.1.first()?.id,
            _ => return None,
        };
        a.go(View::Project(first));
        return None;
    }
    if key == "check" {
        let text = a.field_text("check").trim().to_string();
        if !text.is_empty() {
            let id = a.data.new_id();
            a.data.project_mut(project?)?.checks.push(model::Check { id, text, ..Default::default() });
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
            a.data.tasks.push(model::Check { id, text, ..Default::default() });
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
        if save_date(a).is_none() {
            return Some("Date non reconnue : écrivez JJ/MM/AAAA.".into());
        }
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
    let form = a.form?;
    match form {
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
        Form::Reminder(edit) | Form::OwnReminder(edit) => {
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
            let new = model::Reminder { id, text, at, ..Default::default() };
            let list = reminders_of(a, form)?;
            match list.iter_mut().find(|r| r.id == id) {
                Some(r) => *r = new,
                None => list.push(new),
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
        Act::ToggleCheck(_) | Act::ToggleTask(_) | Act::ToggleReminder(_) | Act::EditReminder(_) => vec![edit, delete],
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
            Act::ToggleReminder(id) => {
                app::with(|a| {
                    a.scroll = 0;
                    open_reminder(a, Form::OwnReminder(Some(id)));
                });
            }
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

/// Met un projet ou une tâche à la corbeille ; ce qui compose un projet est supprimé pour de bon. Seule une tâche, que le bandeau
/// peut reprendre, part sans confirmation.
fn delete_item(h: windows_sys::Win32::Foundation::HWND, act: Act) {
    let question = match act {
        Act::ToggleTask(_) => None,
        Act::Open(_) | Act::Rename => Some("Mettre ce projet à la corbeille ?"),
        _ => Some("Supprimer définitivement cet élément ?"),
    };
    if question.is_some_and(|q| !dialog::confirm(h, "Pilot", q, "Supprimer", "Annuler", true)) {
        return;
    }
    if let Some(Some(e)) = app::with(|a| delete(a, &act)) {
        alert(&e);
    }
}

fn delete(a: &mut App, act: &Act) -> Option<String> {
    // la saisie en cours est d'abord enregistrée, sur la note qu'elle concerne
    a.flush_note();
    let today = a.today.iso();
    let pid = current(a);
    let what = match (act, pid) {
        (Act::Open(id), _) => What::Project(*id),
        (Act::ToggleTask(id), _) => What::Task(*id),
        (Act::Rename, Some(p)) => What::Project(p),
        (Act::ToggleReminder(id), _) => {
            a.data.reminders.retain(|r| r.id != *id);
            a.save();
            a.open_form(None, None);
            return None;
        }
        (_, Some(p)) => return delete_part(a, p, act),
        _ => return None,
    };
    let before = match what {
        What::Task(id) => a.data.tasks.iter().skip_while(|t| t.id != id).nth(1).map(|t| t.id),
        _ => None,
    };
    let entry = trash::bin(&mut a.data, what, &today)?;
    a.save();
    match what {
        What::Project(_) if pid.is_some() => {
            back(a);
            return None;
        }
        What::Task(task) => a.show_toast(Undo::Deleted { entry, task, before }),
        _ => {}
    }
    a.open_form(None, None);
    None
}

/// Supprime un élément du projet `project`.
fn delete_part(a: &mut App, project: u64, act: &Act) -> Option<String> {
    if let Act::OpenPiece(name) = act {
        let gone = std::fs::remove_file(store::pieces_dir(&a.dir, project).join(name));
        a.open_form(None, None);
        return gone.err().map(|e| format!("« {name} » n'a pas pu être supprimée : {e}"));
    }
    let p = a.data.project_mut(project)?;
    match act {
        Act::OpenNote(id) => {
            p.notes.retain(|n| n.id != *id);
            // l'éditeur ne doit pas rester sur la note supprimée : la saisie suivante serait perdue
            a.note = p.notes.first().map(|n| n.id);
            a.editor = None;
        }
        Act::OpenLink(id) => p.links.retain(|l| l.id != *id),
        Act::ToggleCheck(id) => p.checks.retain(|c| c.id != *id),
        Act::EditReminder(id) => p.reminders.retain(|r| r.id != *id),
        _ => return None,
    }
    a.save();
    a.open_form(None, None);
    None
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
