//! Aperçu (`OXYDE_PREVIEW=1`) pour les captures : des projets inventés, dans un dossier temporaire.
//! `OXYDE_PROJETS_VIEW` = `liste` (défaut), `projet`, `rappel`, `nouveau`, `lien`, `renommer`, `charge` (bas de page : `OXYDE_PROJETS_BAS=1`) ou `vide`.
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
            "nouveau" => a.open_form(Some(Form::NewProject), Some("client")),
            "lien" => {
                a.go(View::Project(p));
                a.open_form(Some(Form::Link(None)), Some("link_name"));
            }
            "renommer" => {
                a.go(View::Project(a.data.projects[1].id));
                a.open_form(Some(Form::Rename), Some("name"));
            }
            // une fiche chargée : titre long, dix liens, trois notes, un rappel passé
            "charge" => {
                let (today, p) = (a.today, a.data.projects[0].id);
                let dir = crate::store::pieces_dir(&a.dir, p);
                for name in ["Photo de la façade.jpg", "Plans complets de la rénovation du bureau et de la salle de réunion.zip"] {
                    let _ = std::fs::write(dir.join(name), [0u8; 3_000]);
                }
                let project = &mut a.data.projects[0];
                project.name = "Rénovation complète du bureau, de la salle de réunion et de l'accueil".into();
                project.links = (0..12).map(|i| Link { id: 100 + i, name: format!("Lien {i}"), url: format!("https://example.org/{i}"), ..Default::default() }).collect();
                for (id, text) in [(31, "Fournisseurs à rappeler"), (32, "Budget")] {
                    project.notes.push(Note { id, text: text.into(), rtf: format!("{{\\rtf1\\ansi {text}}}"), ..Default::default() });
                }
                project.reminders.push(Reminder { id: 41, text: "Envoyer le devis signé".into(), at: format!("{} 08:30", today.iso()), notified: true });
                a.go(View::Project(p));
                if std::env::var_os("OXYDE_PROJETS_BAS").is_some() {
                    a.scroll = i32::MAX / 2;
                    a.relayout();
                }
            }
            "vide" => {
                a.data = Data::default();
                a.relayout();
            }
            _ => a.relayout(),
        }
    });
}
