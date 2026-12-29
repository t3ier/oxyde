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
        tasks_folded: false,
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

    perform(&mut a, Act::NewTask);
    a.set_field("task", "Une tâche");
    assert_eq!(submit(&mut a, "task"), None);
    let task = a.data.tasks[0].id;
    perform(&mut a, Act::ToggleTask(task));
    assert!(a.data.tasks[0].done);
    perform(&mut a, Act::ToggleTasks);
    assert!(!a.fields.contains_key("task"), "repliée");
    perform(&mut a, Act::ToggleTasks);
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
    assert_eq!(a.data.projects[0].state, State::Termine);
    perform(&mut a, Act::SetState(State::EnCours));
    assert_eq!(a.data.projects[0].state, State::EnCours);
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
fn a_piece_goes_to_the_trash_and_back_and_a_failed_move_keeps_it_visible() {
    let h = host();
    let mut a = app(h);
    a.dir = std::env::temp_dir().join(format!("oxyde-projets-corbeille-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&a.dir);
    a.data.projects.push(model::Project { id: 1, name: "Un".into(), ..Default::default() });
    let folder = store::pieces_dir(&a.dir, 1);
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("devis.pdf"), b"x").unwrap();

    assert_eq!(bin_piece(&mut a, 1, "devis.pdf"), None);
    let entry = a.data.trash[0].id;
    assert!(store::binned_dir(&a.dir, entry).join("devis.pdf").is_file() && store::pieces(&a.dir, 1).is_empty());

    // le dossier du projet remplacé par un fichier : le déplacement échoue, l'entrée reste
    std::fs::remove_dir_all(&folder).unwrap();
    std::fs::write(&folder, b"").unwrap();
    assert!(restore(&mut a, entry).is_some());
    assert_eq!(a.data.trash.len(), 1);

    std::fs::remove_file(&folder).unwrap();
    assert_eq!(restore(&mut a, entry), None);
    assert!(a.data.trash.is_empty() && folder.join("devis.pdf").is_file());

    // un fichier absent : rien à la corbeille, et l'utilisateur le sait
    assert!(bin_piece(&mut a, 1, "absent.pdf").is_some() && a.data.trash.is_empty());
    let _ = std::fs::remove_dir_all(&a.dir);
    // SAFETY: fenêtre du test.
    unsafe { DestroyWindow(h) };
}
