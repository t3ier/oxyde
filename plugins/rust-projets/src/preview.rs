//! Aperçu (`OXYDE_PREVIEW=1`) pour les captures : des projets inventés, dans un dossier temporaire.
//! `OXYDE_PROJETS_VIEW` = `liste` (défaut), `projet`, `rappel`, `note`, `ajout` ou `etats`.
use crate::{app::{self, Form, View}, model::*};
use std::path::PathBuf;
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::*};

pub fn dir() -> PathBuf {
    let d = std::env::temp_dir().join("oxyde-projets-apercu");
    let _ = std::fs::remove_dir_all(&d);
    d
}

fn demo(today: Day) -> Data {
    let mut d = Data::default();
    let names = [("Mairie des Tilleuls", "Rénovation du bureau", State::EnCours), ("Famille Martin", "Voyage à Lisbonne", State::Planifie), ("Club de voile", "Site de l'association", State::EnAttente), ("", "Déclaration annuelle", State::PasCommence), ("Famille Martin", "Déménagement", State::Termine)];
    for (client, name, state) in names {
        let id = d.new_id();
        let date = if state.date_label().is_some() { today.plus(12).iso() } else { String::new() };
        d.projects.push(Project { id, client: Some(client.into()), name: name.into(), state, date, ..Default::default() });
    }
    d.tasks = vec![Check { id: 50, text: "Rappeler le plombier".into(), done: false }, Check { id: 51, text: "Acheter des ampoules".into(), done: true }];
    let link = |id, name: &str, url: &str| Link { id, name: name.into(), url: url.into(), ..Default::default() };
    let p = &mut d.projects[0];
    p.links = vec![link(10, "Plan des pièces", "https://example.org/plan"), link(11, "Devis du peintre", "https://example.com/devis")];
    p.checks = vec![Check { id: 20, text: "Choisir la couleur".into(), done: true }, Check { id: 21, text: "Commander la peinture".into(), done: false }, Check { id: 22, text: "Prévenir les voisins des travaux et réserver une place pour la benne devant l'entrée".into(), done: false }];
    p.notes = vec![Note { id: 30, title: "Mesures".into(), text: "Mur nord : 4,20 m. Fenêtre : 1,40 m.".into(), rtf: r"{\rtf1\ansi Mur nord : 4,20 m.\par{\b Fen\'eatre} : 1,40 m.\par}".into() }];
    p.reminders = vec![Reminder { id: 40, text: "Appeler le peintre".into(), at: format!("{} 09:00", today.plus(2).iso()), notified: false }];
    d
}

pub fn start(h: HWND) {
    app::with(|a| {
        a.data = demo(a.today);
        let p = a.data.projects[0].id;
        let pieces = crate::store::pieces_dir(&a.dir, p);
        if std::fs::create_dir_all(&pieces).is_ok() {
            let _ = std::fs::write(pieces.join("Devis peinture.pdf"), [0u8; 48_000]);
        }
    });
    let view = std::env::var("OXYDE_PROJETS_VIEW").unwrap_or_default();
    // SAFETY: fenêtre du fil ; affichée sans prendre le clavier, l'outil de capture la déplace hors de l'écran.
    unsafe {
        SetWindowPos(h, std::ptr::null_mut(), 0, 0, 420, 900, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        ShowWindow(h, SW_SHOWNA);
    }
    app::with(|a| {
        let p = a.data.projects[0].id;
        match view.as_str() {
            "projet" => a.go(View::Project(p)),
            "rappel" => {
                a.go(View::Project(p));
                a.picked = Some(a.today.plus(1));
                a.open_form(Some(Form::Reminder(None)), Some("rem_text"));
            }
            "note" => a.go(View::Note(p, 30)),
            "ajout" => a.open_form(Some(Form::AddMenu), None),
            "etats" => {
                a.go(View::Project(p));
                a.open_form(Some(Form::StateMenu), None);
            }
            _ => a.relayout(),
        }
    });
}
