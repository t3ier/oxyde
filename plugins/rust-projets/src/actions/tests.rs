//! Les parcours de la fenêtre, sur une fenêtre jamais affichée : vrais champs de saisie et vrai éditeur, rien sur le disque.
use super::*;
use crate::scene::Format;
use oxyde_common::wstr::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{Foundation::HWND, System::LibraryLoader::GetModuleHandleW, UI::WindowsAndMessaging::*};

fn host() -> HWND {
    // SAFETY: fenêtre système cachée, détruite à la fin du test.
    unsafe { CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 420, 900, null_mut(), null_mut(), GetModuleHandleW(null()), null()) }
}

fn app(hwnd: HWND) -> App {
    let today = Day { y: 2030, m: 6, d: 15 };
    App {
        hwnd,
        dir: std::env::temp_dir().join("oxyde-projets-parcours"),
        preview: true,
        data: Default::default(),
        settings: Default::default(),
        view: View::List,
        origin: View::List,
        menu: false,
        drag_y: 0,
        form: None,
        query: String::new(),
        collapsed: Default::default(),
        scroll: 0,
        toast: None,
        today,
        month: today,
        picked: None,
        scene: Default::default(),
        fields: Default::default(),
        want_focus: None,
        editor: None,
        note_dirty: false,
            note: None,
            folded: Default::default(),
        hover: None,
        focus: None,
        press: None,
        dragging: false,
        notified: None,
        tried_icons: Default::default(),
        backup_day: String::new(),
        backup_running: false,
        save_failed: false,
        blurred: None,
    }
}

#[test]
fn a_project_is_created_filled_and_searched() {
    let h = host();
    let mut a = app(h);
    a.relayout();
    assert!(a.fields.contains_key("search"));

    a.go(View::Tasks);
    perform(&mut a, Act::NewTask);
    a.set_field("task", "Une tâche");
    assert_eq!(submit(&mut a, "task"), None);
    let task = a.data.tasks[0].id;
    perform(&mut a, Act::ToggleTask(task));
    assert!(a.data.tasks[0].done);
    a.go(View::List);
    assert!(!a.scene.items.iter().any(|i| i.act == Some(Act::ToggleTask(task))), "pas de tâche dans « Projets »");
    assert!(a.data.projects.is_empty(), "une tâche n'est pas un projet");

    perform(&mut a, Act::NewProject);
    a.set_field("name", "  Essai  ");
    assert_eq!(submit(&mut a, "name"), None);
    let id = a.data.projects[0].id;
    assert_eq!((a.view, a.data.projects[0].name.as_str()), (View::Project(id), "Essai"));

    perform(&mut a, Act::AddLink);
    a.set_field("link_url", "file:///c:/x");
    assert!(submit(&mut a, "link_url").is_some(), "seul le web est accepté");
    a.set_field("link_url", "example.org/a");
    assert_eq!(submit(&mut a, ""), None);
    perform(&mut a, Act::AddLink);
    a.set_field("link_name", "Second");
    a.set_field("link_url", "https://example.com");
    assert_eq!(submit(&mut a, ""), None);
    let links: Vec<_> = a.data.projects[0].links.iter().map(|l| (l.name.clone(), l.id)).collect();
    assert_eq!(links[0].0, "example.org");
    move_link(&mut a, links[1].1, 0);
    assert_eq!(a.data.projects[0].links[0].name, "Second");

    perform(&mut a, Act::AddCheck);
    a.set_field("check", "Une case");
    assert_eq!(submit(&mut a, "check"), None);
    let check = a.data.projects[0].checks[0].id;
    perform(&mut a, Act::ToggleCheck(check));
    assert!(a.data.projects[0].checks[0].done);
    assert_eq!(a.field_text("check"), "");

    perform(&mut a, Act::SetState(State::Planifie));
    a.set_field("date", "20/6");
    assert_eq!(submit(&mut a, "date"), None);
    assert_eq!(a.data.projects[0].date, "2030-06-20");

    a.set_field("date", "15/6");
    assert_eq!(submit(&mut a, "date"), None);
    assert_eq!((a.data.projects[0].state, a.data.projects[0].date_notified), (State::EnCours, true), "la date est déjà là");

    perform(&mut a, Act::AddReminder);
    assert_eq!(a.field_text("rem_date"), "16/06/2030", "demain par défaut");
    perform(&mut a, Act::PickDay("2030-07-01".into()));
    a.set_field("rem_time", "14h30");
    assert!(submit(&mut a, "rem_text").is_some(), "texte obligatoire");
    a.set_field("rem_text", "Rappeler");
    assert_eq!(submit(&mut a, "rem_text"), None);
    assert_eq!(a.data.projects[0].reminders[0].at, "2030-07-01 14:30");

    back(&mut a);
    a.query = "rappeler".into();
    assert_eq!(submit(&mut a, "search"), None);
    assert_eq!(a.view, View::Project(id), "Entrée ouvre le premier résultat");

    perform(&mut a, Act::SetState(State::Termine));
    assert_eq!((a.data.projects[0].state, a.data.projects[0].date.as_str()), (State::Termine, "2030-06-15"), "la fin est datée");
    a.set_field("date", "20/12");
    assert_eq!(submit(&mut a, "date"), None);
    assert_eq!(a.data.projects[0].date, "2029-12-20", "une fin sans année est passée");
    perform(&mut a, Act::SetState(State::EnCours));
    assert_eq!((a.data.projects[0].state, a.data.projects[0].date.as_str()), (State::EnCours, ""));
    // SAFETY: fenêtre créée par ce test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_formatted_note_round_trips_and_an_empty_one_is_dropped() {
    let h = host();
    let mut a = app(h);
    a.data.projects.push(model::Project { id: 1, name: "P".into(), ..Default::default() });
    a.go(View::Project(1));
    perform(&mut a, Act::AddNote);
    let note = a.note.expect("la note s'ouvre dans la fiche");
    a.data.projects[0].notes[0].title = "Titre".into();
    let e = a.editor.as_ref().expect("éditeur RichEdit").hwnd;
    // un fichier lâché sur l'éditeur remonte à la fenêtre : il n'a ni dépôt accepté ni cible OLE à lui
    // SAFETY: fenêtre enfant vivante.
    unsafe {
        assert_eq!(GetWindowLongW(e, GWL_EXSTYLE) as u32 & WS_EX_ACCEPTFILES, 0);
        assert!(GetPropW(e, wide("OleDropTargetInterface").as_ptr()).is_null());
    }
    // SAFETY: `text` vit pendant l'envoi synchrone ; EM_REPLACESEL = 0x00C2, EM_SETSEL = 0x00B1.
    unsafe {
        let text = wide("Été en gras");
        SendMessageW(e, 0x00C2, 0, text.as_ptr() as isize);
        SendMessageW(e, 0x00B1, 0, -1);
    }
    perform(&mut a, Act::Format(Format::Bold));
    perform(&mut a, Act::Format(Format::Bullets));
    back(&mut a);
    let n = a.data.projects[0].notes.iter().find(|n| n.id == note).expect("note gardée").clone();
    assert_eq!((n.title.as_str(), n.text.trim()), ("Titre", "Été en gras"));
    assert!(n.rtf.starts_with("{\\rtf") && n.rtf.contains("\\b") && n.rtf.contains("\\pntext"), "{}", n.rtf);
    // relue puis réécrite, la mise en forme reste
    a.go(View::Project(1));
    let again = a.editor.as_ref().unwrap().rtf();
    assert!(again.contains("\\b") && again.contains("\\pntext"), "{again}");

    a.go(View::Project(1));
    perform(&mut a, Act::AddNote);
    back(&mut a);
    assert_eq!(a.data.projects[0].notes.len(), 1, "une note vide n'est pas gardée");
    // SAFETY: fenêtre créée par ce test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn the_parts_of_a_project_are_deleted_for_good() {
    let h = host();
    let mut a = app(h);
    a.dir = std::env::temp_dir().join(format!("oxyde-projets-suppression-{}", std::process::id()));
    let note = |id| model::Note { id, text: format!("N{id}"), ..Default::default() };
    a.data.projects.push(model::Project {
        id: 1,
        name: "Un".into(),
        checks: vec![model::Check { id: 2, ..Default::default() }],
        links: vec![model::Link { id: 3, ..Default::default() }],
        reminders: vec![model::Reminder { id: 4, ..Default::default() }],
        notes: vec![note(5), note(6)],
        ..Default::default()
    });
    let folder = store::pieces_dir(&a.dir, 1);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("devis.pdf"), b"x").unwrap();
    a.go(View::Project(1));
    for act in [Act::ToggleCheck(2), Act::OpenLink(3), Act::EditReminder(4), Act::OpenNote(5), Act::OpenPiece("devis.pdf".into())] {
        assert_eq!(delete(&mut a, &act), None, "{act:?}");
    }
    let p = &a.data.projects[0];
    assert!(p.checks.is_empty() && p.links.is_empty() && p.reminders.is_empty() && a.data.trash.is_empty());
    assert_eq!((p.notes.len(), a.note), (1, Some(6)), "l'éditeur passe à la note restante");
    assert!(store::pieces(&a.dir, 1).is_empty());
    assert!(delete(&mut a, &Act::OpenPiece("absent.pdf".into())).is_some(), "un échec est dit");
    let _ = std::fs::remove_dir_all(&a.dir);
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_new_task_field_left_empty_goes_away() {
    let h = host();
    let mut a = app(h);
    a.data.projects.push(model::Project { id: 1, name: "P".into(), ..Default::default() });
    for (view, act, key) in [(View::Home, Act::NewTask, "task"), (View::Tasks, Act::NewTask, "task"), (View::Project(1), Act::AddCheck, "check")] {
        a.go(view);
        perform(&mut a, act);
        a.set_field(key, "Brouillon");
        a.drop_empty_field();
        assert!(a.fields.contains_key(key), "un texte commencé n'est pas perdu");
        a.set_field(key, "  ");
        a.drop_empty_field();
        assert!(a.form.is_none() && !a.fields.contains_key(key));
    }
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_home_reminder_is_created_checked_edited_and_deleted() {
    let h = host();
    let mut a = app(h);
    a.today = system::now().0;
    let tomorrow = a.today.plus(1);
    a.data.tasks = vec![model::Check { id: 1, text: "T".into(), ..Default::default() }];
    a.data.projects = vec![model::Project { id: 2, name: "P".into(), state: State::EnCours, ..Default::default() }];
    a.go(View::Home);
    perform(&mut a, Act::NewReminder);
    a.set_field("rem_text", "Appeler la banque");
    a.set_field("rem_date", &tomorrow.fr());
    a.set_field("rem_time", "10h");
    assert_eq!(submit(&mut a, "rem_text"), None);
    let (id, at) = (a.data.reminders[0].id, a.data.reminders[0].at.clone());
    assert_eq!(at, format!("{} 10:00", tomorrow.iso()));

    // sur l'accueil : entre les tâches et les projets
    let top = |a: &App, act: Act| a.scene.items.iter().find(|i| i.act.as_ref() == Some(&act)).map(|i| i.r.top);
    assert!(top(&a, Act::ToggleTask(1)) < top(&a, Act::ToggleReminder(id)) && top(&a, Act::ToggleReminder(id)) < top(&a, Act::Open(2)));

    perform(&mut a, Act::ToggleReminder(id));
    assert!(a.data.reminders[0].done && a.data.reminders[0].done_at > 0 && top(&a, Act::ToggleReminder(id)).is_none());
    perform(&mut a, Act::Undo);
    assert!(!a.data.reminders[0].done && top(&a, Act::ToggleReminder(id)).is_some());

    // terminé depuis longtemps : le décocher demande une nouvelle date
    a.data.reminders[0] = model::Reminder { at: "2020-01-01 09:00".into(), notified: true, done: true, done_at: 1, ..a.data.reminders[0].clone() };
    a.go(View::Reminders);
    perform(&mut a, Act::ToggleReminder(id));
    assert_eq!((a.form, a.data.reminders[0].done), (Some(Form::OwnReminder(Some(id))), true));
    a.set_field("rem_date", &tomorrow.fr());
    assert_eq!(submit(&mut a, ""), None);
    let r = &a.data.reminders[0];
    assert!(!r.done && !r.notified && r.at.starts_with(&tomorrow.iso()));

    assert_eq!(delete(&mut a, &Act::ToggleReminder(id)), None);
    assert!(a.data.reminders.is_empty() && a.data.trash.is_empty());
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn the_menu_is_in_alphabetical_order_with_the_trash_last() {
    let h = host();
    let mut a = app(h);
    perform(&mut a, Act::Menu);
    let at: Vec<usize> = (0..a.scene.items.len()).filter(|n| matches!(a.scene.items[*n].act, Some(Act::Show(_)))).collect();
    let mut labels: Vec<String> = at.iter().filter_map(|n| a.scene.items[*n..].iter().find_map(|i| if let crate::scene::Draw::Text { s, .. } = &i.draw { Some(model::fold(s)) } else { None })).collect();
    assert_eq!(labels.pop().as_deref(), Some("corbeille"));
    assert!(labels.len() == 4 && labels.is_sorted(), "{labels:?}");
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn pieces_are_icons_with_their_name_as_a_tip_and_notes_come_last() {
    let h = host();
    let mut a = app(h);
    a.dir = std::env::temp_dir().join(format!("oxyde-projets-icones-{}", std::process::id()));
    a.data.projects.push(model::Project { id: 1, name: "P".into(), ..Default::default() });
    let folder = store::pieces_dir(&a.dir, 1);
    std::fs::create_dir_all(&folder).unwrap();
    for name in ["Devis.pdf", "Plan.png"] {
        std::fs::write(folder.join(name), b"x").unwrap();
    }
    a.go(View::Project(1));
    let place = |act: Act| a.scene.items.iter().find(|i| i.act.as_ref() == Some(&act)).unwrap().r;
    let (devis, plan) = (Act::OpenPiece("Devis.pdf".into()), Act::OpenPiece("Plan.png".into()));
    assert!(a.scene.tips.contains(&(devis.clone(), "Devis.pdf".into())));
    assert_eq!(place(devis.clone()).top, place(plan).top, "côte à côte");
    let order = [place(Act::Fold("Tâches")).top, place(Act::Fold("Rappels")).top, place(Act::Fold("Pièces jointes")).top, place(Act::Fold("Notes")).top];
    assert!(order.is_sorted());
    // replié, puis la fiche rouverte : tout est de nouveau déplié
    perform(&mut a, Act::Fold("Notes"));
    assert!(a.folded.contains("Notes"));
    a.go(View::List);
    a.go(View::Project(1));
    assert!(a.folded.is_empty());
    let _ = std::fs::remove_dir_all(&a.dir);
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_trash_row_stays_lit_under_its_buttons() {
    let h = host();
    let mut a = app(h);
    a.data.tasks = (1..=2).map(|id| model::Check { id, text: format!("T{id}"), ..Default::default() }).collect();
    for id in 1..=2 {
        delete(&mut a, &Act::ToggleTask(id));
    }
    a.go(View::Trash);
    let at = |act: &Act| a.scene.items.iter().position(|i| i.act.as_ref() == Some(act)).unwrap();
    let entry = a.data.trash.last().unwrap().id;
    let rows: Vec<usize> = (0..a.scene.items.len()).filter(|n| a.scene.items[*n].act == Some(Act::Row)).collect();
    for act in [Act::Restore(entry), Act::Purge(entry)] {
        assert_eq!(rows.iter().map(|n| a.scene.lit(*n, Some(at(&act)))).collect::<Vec<_>>(), [true, false]);
    }
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_finished_or_deleted_task_can_be_taken_back() {
    let h = host();
    let mut a = app(h);
    a.data.tasks = (1..=3).map(|id| model::Check { id, text: format!("T{id}"), ..Default::default() }).collect();
    a.go(View::Tasks);
    let ids = |a: &App| a.data.tasks.iter().map(|t| (t.id, t.done)).collect::<Vec<_>>();
    let start = ids(&a);

    perform(&mut a, Act::ToggleTask(2));
    assert!(a.data.tasks[1].done && a.data.tasks[1].done_at > 0);
    assert!(a.scene.items.iter().any(|i| i.act == Some(Act::Undo)));
    perform(&mut a, Act::Undo);
    assert_eq!((ids(&a), a.data.tasks[1].done_at), (start.clone(), 0));
    assert!(a.toast.is_none() && !a.scene.items.iter().any(|i| i.act == Some(Act::Undo)));

    // décochée à la main : plus rien à annuler
    perform(&mut a, Act::ToggleTask(2));
    perform(&mut a, Act::ToggleTask(2));
    assert!(a.toast.is_none());

    // supprimée, elle revient à sa place, la dernière comprise
    for id in [2, 3] {
        delete(&mut a, &Act::ToggleTask(id));
        assert_eq!((a.data.tasks.len(), a.data.trash.len()), (2, 1));
        perform(&mut a, Act::Undo);
        assert_eq!((ids(&a), a.data.trash.len()), (start.clone(), 0));
    }

    // la fiche d'un projet n'a pas de bandeau : l'éditeur de note le couvrirait
    perform(&mut a, Act::ToggleTask(1));
    a.data.projects.push(model::Project { id: 9, name: "P".into(), ..Default::default() });
    a.go(View::Project(9));
    assert!(a.toast.is_none());
    // SAFETY: fenêtre créée par ce test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn the_home_page_adds_searches_and_folds_without_touching_the_other_pages() {
    let h = host();
    let mut a = app(h);
    a.data.tasks = vec![model::Check { id: 1, text: "Tâche".into(), ..Default::default() }];
    a.data.projects = vec![model::Project { id: 2, name: "Toiture".into(), state: State::EnCours, ..Default::default() }, model::Project { id: 3, name: "Cave".into(), state: State::Termine, ..Default::default() }];
    let shown = |a: &App, act: Act| a.scene.items.iter().any(|i| i.act.as_ref() == Some(&act));
    a.go(View::Home);
    assert!(a.fields.contains_key("search") && shown(&a, Act::AddMenu));
    assert!(shown(&a, Act::ToggleTask(1)) && shown(&a, Act::Open(2)) && !shown(&a, Act::Open(3)));

    perform(&mut a, Act::Toggle(Page::Home, Mark::State(State::EnCours)));
    perform(&mut a, Act::Toggle(Page::Home, Mark::Task(false)));
    assert!(!shown(&a, Act::ToggleTask(1)) && !shown(&a, Act::Open(2)));
    a.go(View::List);
    assert!(shown(&a, Act::Open(2)), "chaque page garde ses propres groupes repliés");

    // le groupe replié s'ouvre pour montrer le champ
    a.go(View::Home);
    perform(&mut a, Act::NewTask);
    assert!(a.fields.contains_key("task"));
    a.set_field("task", "Autre");
    assert_eq!(submit(&mut a, "task"), None);
    assert_eq!(a.data.tasks.len(), 2);

    a.query = "cave".into();
    assert_eq!(submit(&mut a, "search"), None);
    assert_eq!(a.view, View::Project(3), "la recherche porte sur tous les projets");
    back(&mut a);
    assert_eq!(a.view, View::Home);
    // SAFETY: fenêtre créée par ce test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn the_add_button_shows_its_field_even_from_the_bottom_of_a_long_page() {
    let h = host();
    let mut a = app(h);
    a.data.tasks = (1..=60).map(|id| model::Check { id, text: format!("T{id}"), done: id > 1, done_at: id }).collect();
    a.data.projects = (100..160).map(|id| model::Project { id, name: format!("P{id}"), state: State::EnCours, ..Default::default() }).collect();
    for (view, act, key) in [(View::Tasks, Act::NewTask, "task"), (View::List, Act::NewProject, "client"), (View::Home, Act::NewProject, "client")] {
        a.go(view);
        a.scroll = i32::MAX / 2;
        a.relayout();
        assert!(a.scroll > 0);
        perform(&mut a, act);
        let r = a.scene.fields.iter().find(|f| f.key == key).expect("champ ouvert").outer;
        assert!(r.top - a.scroll >= a.header() && r.bottom - a.scroll <= a.client().bottom, "{key} hors de la vue");
    }
    // SAFETY: fenêtre créée par ce test.
    unsafe { DestroyWindow(h) };
}

#[test]
fn a_date_left_without_enter_is_kept() {
    let h = host();
    let mut a = app(h);
    a.data.projects.push(model::Project { id: 1, name: "P".into(), state: State::Planifie, ..Default::default() });
    a.go(View::Project(1));
    a.set_field("date", "20/6");
    a.leave_date();
    assert_eq!((a.data.projects[0].date.as_str(), a.field_text("date").as_str()), ("2030-06-20", "20/06/2030"));
    a.set_field("date", "n'importe quoi");
    a.leave_date();
    assert_eq!(a.data.projects[0].date, "2030-06-20", "une saisie illisible ne touche à rien");
    a.set_field("date", "25/6");
    back(&mut a);
    assert_eq!(a.data.projects[0].date, "2030-06-25");
    drop(a);
    // SAFETY: fenêtre créée par `host`.
    unsafe { DestroyWindow(h) };
}
