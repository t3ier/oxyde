//! Aperçu (`OXYDE_PREVIEW=1`) pour les captures : des projets inventés, dans un dossier temporaire.
//! `OXYDE_PROJETS_VIEW` = `liste` (défaut), `projet`, `projet-termine`, `rappel`, `nouveau`, `lien`, `renommer`, `taches`, `annuler`, `accueil`, `accueil-tache`, `accueil-rappel`, `accueil-recherche`, `rappels`, `termines`, `corbeille`, `menu`, `bulle`, `charge` (bas de page : `OXYDE_PROJETS_BAS=1`) ou `vide`.
use crate::{app::{self, Form, View}, model::*, trash::What};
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
        let date = match state {
            State::Planifie | State::EnAttente => today.plus(12).iso(),
            State::Termine => Day { d: 1, ..today }.iso(),
            _ => String::new(),
        };
        d.projects.push(Project { id, client: Some(client.into()), name: name.into(), state, date, ..Default::default() });
    }
    let done = |id, text: &str, done_at| Check { id, text: text.into(), done: true, done_at };
    d.tasks = vec![Check { id: 50, text: "Rappeler le plombier".into(), ..Default::default() }, done(51, "Acheter des ampoules", 1), done(52, "Payer la facture d'eau", 2), Check { id: 53, text: "Réserver la salle pour la réunion du mois prochain et prévenir tous les participants".into(), ..Default::default() }];
    let link = |id, name: &str, url: &str| Link { id, name: name.into(), url: url.into(), ..Default::default() };
    let p = &mut d.projects[0];
    p.links = vec![link(10, "Plan des pièces", "https://example.org/plan"), link(11, "Devis du peintre", "https://example.com/devis")];
    p.checks = vec![Check { id: 20, text: "Choisir la couleur".into(), done: true, ..Default::default() }, Check { id: 21, text: "Commander la peinture".into(), done: false, ..Default::default() }, Check { id: 22, text: "Prévenir les voisins des travaux et réserver une place pour la benne devant l'entrée".into(), done: false, ..Default::default() }];
    p.notes = vec![Note { id: 30, title: "Mesures".into(), text: "Mur nord : 4,20 m. Fenêtre : 1,40 m.".into(), rtf: r"{\rtf1\ansi Mur nord : 4,20 m.\par{\b Fen\'eatre} : 1,40 m.\par}".into() }];
    p.reminders = vec![Reminder { id: 40, text: "Appeler le peintre".into(), at: format!("{} 09:00", today.plus(2).iso()), ..Default::default() }];
    let own = |id, text: &str, day: Day, notified, done| Reminder { id, text: text.into(), at: format!("{} 09:00", day.iso()), notified, done, done_at: 0 };
    d.reminders = vec![own(70, "Renouveler l'assurance", today.plus(4), false, false), own(71, "Appeler la banque", today, true, false), own(72, "Sortir les poubelles", Day { d: 1, ..today }, true, true)];
    d
}

unsafe extern "system" fn hover_button(h: HWND, _: u32, id: usize, _: u32) {
    // SAFETY: minuterie de la fenêtre.
    unsafe { KillTimer(h, id) };
    app::with(|a| {
        a.hover = a.scene.items.iter().position(|i| if a.view == View::Trash { matches!(i.act, Some(crate::scene::Act::Restore(_))) } else { i.act == Some(crate::scene::Act::Pin) });
        a.repaint();
    });
}

/// L'icône à pastille telle qu'elle part vers Windows, agrandie dans un PNG sur fond gris.
fn save_badge(file: &std::path::Path) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    const PNG: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    let size = 32;
    let Some(mut px) = crate::badge::pixels(oxyde_common::win::app_icon(size), size) else { return };
    // SAFETY: les pixels vivent jusqu'à la destruction du bitmap ; les objets GDI+ sont détruits ici.
    unsafe {
        let (mut src, mut out, mut g): (*mut GpBitmap, *mut GpBitmap, *mut GpGraphics) = (std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null_mut());
        GdipCreateBitmapFromScan0(size, size, size * 4, 0x0026_200A, px.as_mut_ptr() as *mut u8, &mut src);
        GdipCreateBitmapFromScan0(size * 6, size * 6, 0, 0x0026_200A, std::ptr::null_mut(), &mut out);
        GdipGetImageGraphicsContext(out as *mut GpImage, &mut g);
        GdipGraphicsClear(g, 0xFF80_8080);
        GdipSetInterpolationMode(g, InterpolationModeNearestNeighbor);
        GdipDrawImageRectI(g, src as *mut GpImage, 0, 0, size * 6, size * 6);
        GdipSaveImageToFile(out as *mut GpImage, oxyde_common::wstr::wide(&file.to_string_lossy()).as_ptr(), &PNG, std::ptr::null());
        GdipDeleteGraphics(g);
        GdipDisposeImage(src as *mut GpImage);
        GdipDisposeImage(out as *mut GpImage);
    }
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
        a.go(View::List);
        match view.as_str() {
            "projet" => a.go(View::Project(p)),
            "projet-termine" => a.go(View::Project(a.data.projects[4].id)),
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
                project.reminders.push(Reminder { id: 41, text: "Envoyer le devis signé".into(), at: format!("{} 08:30", today.iso()), notified: true, ..Default::default() });
                a.go(View::Project(p));
                if std::env::var_os("OXYDE_PROJETS_BAS").is_some() {
                    a.scroll = i32::MAX / 2;
                    a.relayout();
                }
            }
            "termines" => {
                a.data.projects.push(Project { id: 62, name: "Inventaire".into(), state: State::Termine, date: a.today.iso(), ..Default::default() });
                a.data.projects.push(Project { id: 63, name: "Fin non datée".into(), state: State::Termine, ..Default::default() });
                a.collapsed.clear();
                a.relayout();
            }
            "taches" | "annuler" | "accueil" | "accueil-tache" | "accueil-rappel" | "accueil-recherche" | "rappels" | "corbeille" | "menu" => {
                let today = a.today;
                let project = &mut a.data.projects[0];
                project.reminders.push(Reminder { id: 41, text: "Envoyer le devis signé".into(), at: format!("{} 23:00", today.iso()), ..Default::default() });
                for (id, client, name, date) in [(60, "Boulangerie Petit", "Nouvelle vitrine", today.plus(3)), (61, "", "Contrat d'entretien de la chaudière et des radiateurs du premier étage", today.plus(1))] {
                    a.data.projects.push(Project { id, client: Some(client.into()), name: name.into(), state: State::Planifie, date: date.iso(), ..Default::default() });
                }
                for what in [What::Task(51), What::Project(a.data.projects[4].id), What::Task(52)] {
                    crate::trash::bin(&mut a.data, what, &today.iso());
                }
                match view.as_str() {
                    "accueil" => a.go(View::Home),
                    "rappels" => a.go(View::Reminders),
                    "accueil-rappel" => {
                        a.go(View::Home);
                        crate::actions::perform(a, crate::scene::Act::NewReminder);
                    }
                    "accueil-tache" => {
                        a.go(View::Home);
                        crate::actions::perform(a, crate::scene::Act::NewTask);
                    }
                    "accueil-recherche" => {
                        a.go(View::Home);
                        a.set_field("search", "a");
                        a.query = "a".into();
                        a.relayout();
                    }
                    "taches" => a.go(View::Tasks),
                    "annuler" => {
                        a.go(View::Tasks);
                        crate::actions::perform(a, crate::scene::Act::ToggleTask(50));
                    }
                    "corbeille" => {
                        a.go(View::Trash);
                        // SAFETY: minuterie de la fenêtre.
                        unsafe { SetTimer(h, 99, 900, Some(hover_button)) };
                    }
                    _ => {
                        a.relayout();
                        a.menu = true;
                        a.relayout();
                    }
                }
            }
            // l'infobulle de l'épingle, au-dessus de la recherche
            // différée : la mise en place de la capture redimensionne la fenêtre, ce qui retire tout survol
            "bulle" => unsafe {
                SetTimer(h, 99, 900, Some(hover_button));
            },
            "pastille" => {
                if let Some(file) = std::env::var_os("OXYDE_PROJETS_PNG") {
                    save_badge(std::path::Path::new(&file));
                }
                a.relayout();
            }
            "vide" => {
                a.data = Data::default();
                a.relayout();
            }
            _ => a.relayout(),
        }
    });
}
