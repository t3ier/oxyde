// Documents techniques : la coquille Tauri. Tout le travail est dans `documents-donnees` et
// `documents-rendu` ; ici la fenêtre, les dialogues et les commandes.
#![windows_subsystem = "windows"]

mod commandes;
mod modele;

use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::{Arc, Mutex};

use documents_donnees::{demarrage, embarque, Chemins, Sessions};
use documents_rendu::{Moteur, Ressources};
use tauri::http::{header, Response, StatusCode};
use tauri::{Emitter, Manager, WebviewUrl, WebviewWindowBuilder, WindowEvent};

pub struct Etat {
    pub chemins: Arc<Chemins>,
    pub sessions: Arc<Sessions>,
    pub rendu: Arc<Moteur>,
    /// Document à ouvrir au premier `init` (fichier donné à l'exe).
    pub demarrage: Mutex<Option<String>>,
    /// L'interface a appelé `init` : elle écoute les ouvertures suivantes.
    pub pret: AtomicBool,
    pub preparation: Result<(), String>,
    /// Demandes de fermeture reçues et celles dont l'interface a accusé réception.
    demandes: AtomicU32,
    demande_depuis: Mutex<Option<std::time::Instant>>,
    pub accuses: AtomicU32,
}

/// Dossier des données : `%LOCALAPPDATA%\Oxyde Documents`, ou `OXYDE_DOCUMENTS_HOME` (essais).
pub fn dossier_donnees() -> PathBuf {
    std::env::var_os("OXYDE_DOCUMENTS_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Oxyde Documents"))
}

/// Essai automatique : fenêtre hors écran, jamais activée, aucune boîte native.
pub fn essai() -> bool {
    std::env::var_os("OXYDE_PREVIEW").is_some_and(|v| v == "1")
}

fn preparer() -> Etat {
    let donnees = dossier_donnees();
    // les images d'un document ouvert : hors de %TEMP%, que le Nettoyage d'Oxyde vide
    let temp = donnees.join("temp");
    let modele = modele::installer(&donnees).and_then(|dossier| embarque::charger(&dossier));
    let chemins = Chemins::depuis_donnees(&donnees, &temp);
    let preparation = modele
        .map_err(|e| format!("Le modèle n'a pas pu être lu : {e}"))
        .and_then(|()| demarrage::preparer(&chemins, None).map(|_| ()).map_err(|e| e.to_string()));
    let m = embarque::modele();
    let rendu = Moteur::nouveau(Ressources { gabarit: m.gabarit, charte: m.charte, polices: m.polices }).avec_cache_vignettes(donnees.join("Cache").join("vignettes"));
    let fichier = std::env::args().skip(1).find(|a| !a.starts_with('-'));
    Etat {
        chemins: Arc::new(chemins),
        sessions: Arc::new(Sessions::nouvelle()),
        rendu: Arc::new(rendu),
        demarrage: Mutex::new(fichier),
        pret: AtomicBool::new(false),
        preparation,
        demandes: AtomicU32::new(0),
        demande_depuis: Mutex::new(None),
        accuses: AtomicU32::new(0),
    }
}

fn main() {
    let mut application = tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_opener::init());
    if !essai() {
        // un second lancement ramène la fenêtre ouverte
        application = application.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(fichier) = args.iter().skip(1).find(|a| !a.starts_with('-')) {
                let chemin = PathBuf::from(cwd).join(fichier).to_string_lossy().into_owned();
                match app.try_state::<Etat>() {
                    // l'interface se charge encore : l'événement se perdrait
                    Some(etat) if !etat.pret.load(Ordering::SeqCst) => *etat.demarrage.lock().unwrap_or_else(|e| e.into_inner()) = Some(chemin),
                    _ => {
                        let _ = app.emit("ouvrir-fichier", chemin);
                    }
                }
            }
            if let Some(f) = app.get_webview_window("main") {
                let _ = f.unminimize();
                let _ = f.set_focus();
            }
        }));
    }
    let resultat = application
        .register_uri_scheme_protocol("docmedia", |contexte, requete| {
            let etat = contexte.app_handle().state::<Etat>();
            let (statut, type_mime, octets) = match documents_donnees::media::servir(&etat.sessions, requete.uri().path()) {
                Some(media) => (StatusCode::OK, media.type_mime, media.octets),
                None => (StatusCode::NOT_FOUND, "text/plain", std::borrow::Cow::Borrowed(&[][..])),
            };
            let mut reponse = Response::new(octets);
            *reponse.status_mut() = statut;
            reponse.headers_mut().insert(header::CONTENT_TYPE, header::HeaderValue::from_static(type_mime));
            reponse.headers_mut().insert(header::ACCESS_CONTROL_ALLOW_ORIGIN, header::HeaderValue::from_static("*"));
            reponse
        })
        .setup(|app| {
            app.manage(preparer());
            let mut fenetre = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Oxyde DocForge")
                .inner_size(1240.0, 780.0)
                .min_inner_size(860.0, 520.0)
                .decorations(false)
                .shadow(true)
                .disable_drag_drop_handler();
            if essai() {
                fenetre = fenetre.position(-4000.0, -4000.0).focused(false).skip_taskbar(true);
                if let Ok(port) = std::env::var("OXYDE_DOCUMENTS_DEBOGAGE") {
                    fenetre = fenetre.additional_browser_args(&format!("--remote-debugging-port={port}"));
                }
            } else {
                fenetre = fenetre.center();
            }
            // la fenêtre ne quitte jamais l'application (lien, fichier déposé)
            fenetre = fenetre.on_navigation(|url| url.scheme() == "tauri" || url.host_str() == Some("tauri.localhost") || (cfg!(debug_assertions) && url.host_str() == Some("localhost")));
            fenetre.build()?;
            Ok(())
        })
        .on_window_event(|fenetre, evenement| {
            // l'interface enregistre avant de fermer ; bloquée, une seconde demande ferme d'office
            if let WindowEvent::CloseRequested { api, .. } = evenement {
                let etat = fenetre.state::<Etat>();
                let demandes = etat.demandes.fetch_add(1, Ordering::SeqCst);
                let mut depuis = etat.demande_depuis.lock().unwrap_or_else(|e| e.into_inner());
                let sans_accuse = demandes > etat.accuses.load(Ordering::SeqCst);
                // interface bloquée : une nouvelle demande ne ferme d'office que passé 4 s
                if !(sans_accuse && depuis.is_some_and(|d| d.elapsed().as_secs() >= 4)) {
                    if !sans_accuse || depuis.is_none() {
                        *depuis = Some(std::time::Instant::now());
                    }
                    api.prevent_close();
                    let _ = fenetre.emit("fenetre-fermeture", ());
                } else {
                    etat.sessions.fermer_toutes();
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            commandes::init,
            commandes::config_save,
            commandes::library_save,
            commandes::library_export,
            commandes::library_pick,
            commandes::library_replace,
            commandes::audit_new,
            commandes::audit_open,
            commandes::audit_save,
            commandes::audit_save_as,
            commandes::audit_close,
            commandes::image_save,
            commandes::render_preview,
            commandes::render_pdf,
            commandes::open_data_dir,
            commandes::show_file,
            commandes::modele_importer,
            commandes::fermeture_recue,
            commandes::fenetre_fermer,
        ])
        .run(tauri::generate_context!());
    if resultat.is_err() {
        std::process::exit(1);
    }
}
