// Diagrammes : la coquille Tauri. Le dessin et l'édition sont dans l'interface ; ici la fenêtre,
// les fichiers et l'export PDF. L'interface ne lit et n'écrit que des fichiers choisis par
// l'utilisateur (dialogue, double-clic, fichiers récents).
#![windows_subsystem = "windows"]

mod pdf;

use std::collections::HashSet;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::Mutex;

use serde_json::{json, Value};
use tauri::{Emitter, Manager, State, WebviewUrl, WebviewWindowBuilder, WindowEvent};
use tauri_plugin_dialog::DialogExt;

const EXTENSION: &str = "oxydiag";
const RECENTS: usize = 8;

struct Etat {
    donnees: PathBuf,
    permis: Mutex<HashSet<PathBuf>>,
    demarrage: Mutex<Option<PathBuf>>,
    demandes: AtomicU32,
    accuses: AtomicU32,
    demande_depuis: std::sync::Mutex<Option<std::time::Instant>>,
}

fn essai() -> bool {
    std::env::var_os("OXYDE_PREVIEW").is_some_and(|v| v == "1")
}

/// `%LOCALAPPDATA%\Oxyde Diagrammes`, ou `OXYDE_DIAGRAMMES_HOME` (essais).
fn dossier_donnees() -> PathBuf {
    std::env::var_os("OXYDE_DIAGRAMMES_HOME").filter(|v| !v.is_empty()).map(PathBuf::from).unwrap_or_else(|| dirs::data_local_dir().unwrap_or_else(std::env::temp_dir).join("Oxyde Diagrammes"))
}

/// Écriture par fichier temporaire puis renommage : le fichier d'avant reste entier en cas d'échec.
fn ecrire(chemin: &Path, octets: &[u8]) -> Result<(), String> {
    use std::io::Write;
    let echec = |e: std::io::Error| format!("Écriture impossible ({}) : {e}", chemin.display());
    if let Some(parent) = chemin.parent() {
        std::fs::create_dir_all(parent).map_err(echec)?;
    }
    let mut temporaire = chemin.as_os_str().to_owned();
    temporaire.push(".tmp");
    let temporaire = PathBuf::from(temporaire);
    let ecrit = std::fs::File::create(&temporaire).and_then(|mut f| f.write_all(octets).and_then(|()| f.sync_all()));
    ecrit.and_then(|()| std::fs::rename(&temporaire, chemin)).map_err(|e| {
        let _ = std::fs::remove_file(&temporaire);
        echec(e)
    })
}

fn recents(etat: &Etat) -> Vec<String> {
    let lu = std::fs::read_to_string(etat.donnees.join("recents.json")).ok().and_then(|t| serde_json::from_str::<Vec<String>>(&t).ok()).unwrap_or_default();
    lu.into_iter().filter(|c| Path::new(c).is_file()).collect()
}

fn autoriser(etat: &Etat, chemin: &Path) {
    if let Ok(mut p) = etat.permis.lock() {
        p.insert(chemin.to_path_buf());
    }
}

fn permis(etat: &Etat, chemin: &str) -> Result<PathBuf, String> {
    let c = PathBuf::from(chemin);
    if etat.permis.lock().is_ok_and(|p| p.contains(&c)) {
        Ok(c)
    } else {
        Err("Ce fichier n'a pas été choisi.".into())
    }
}

fn noter_recent(etat: &Etat, chemin: &str) {
    let mut liste = recents(etat);
    liste.retain(|c| c != chemin);
    liste.insert(0, chemin.to_string());
    liste.truncate(RECENTS);
    if let Ok(t) = serde_json::to_string(&liste) {
        // la liste des fichiers récents n'est qu'un confort
        let _ = ecrire(&etat.donnees.join("recents.json"), t.as_bytes());
    }
}

fn contenu(etat: &Etat, chemin: &Path) -> Result<Value, String> {
    let texte = std::fs::read_to_string(chemin).map_err(|e| format!("Lecture impossible ({}) : {e}", chemin.display()))?;
    autoriser(etat, chemin);
    let c = chemin.to_string_lossy().into_owned();
    noter_recent(etat, &c);
    Ok(json!({ "chemin": c, "texte": texte }))
}

#[tauri::command]
fn init(etat: State<Etat>) -> Value {
    let fichier = etat.demarrage.lock().ok().and_then(|mut d| d.take());
    let ouvert = fichier.map(|f| contenu(&etat, &f));
    let liste = recents(&etat);
    liste.iter().for_each(|c| autoriser(&etat, Path::new(c)));
    let brouillon = std::fs::read_to_string(etat.donnees.join("brouillon.oxydiag")).ok();
    let (ouvert, erreur) = match ouvert {
        Some(Ok(v)) => (Some(v), None),
        Some(Err(e)) => (None, Some(e)),
        None => (None, None),
    };
    json!({ "ouvert": ouvert, "erreur": erreur, "recents": liste, "brouillon": brouillon })
}

#[tauri::command]
fn lire(etat: State<Etat>, chemin: String) -> Result<Value, String> {
    let c = permis(&etat, &chemin)?;
    contenu(&etat, &c)
}

/// Un diagramme, ou un schéma réseau exporté en JSON (lu seulement : il n'est jamais réécrit).
#[tauri::command]
async fn choisir_ouverture(app: tauri::AppHandle, fenetre: tauri::WebviewWindow, etat: State<'_, Etat>) -> Result<Option<Value>, String> {
    if essai() {
        return Ok(None);
    }
    let Some(choix) = app.dialog().file().set_parent(&fenetre).add_filter("Diagramme ou schéma réseau", &[EXTENSION, "json"]).blocking_pick_file() else { return Ok(None) };
    let chemin = choix.into_path().map_err(|e| e.to_string())?;
    if chemin.extension().is_some_and(|e| e.eq_ignore_ascii_case("json")) {
        let texte = std::fs::read_to_string(&chemin).map_err(|e| format!("Lecture impossible : {e}"))?;
        return Ok(Some(json!({ "chemin": chemin.to_string_lossy(), "texte": texte })));
    }
    contenu(&etat, &chemin).map(Some)
}

/// Où enregistrer ; `None` si l'utilisateur renonce.
#[tauri::command]
async fn choisir_destination(app: tauri::AppHandle, fenetre: tauri::WebviewWindow, etat: State<'_, Etat>, nom: String, extension: String) -> Result<Option<String>, String> {
    let propre: String = nom.chars().map(|c| if "\\/:*?\"<>|".contains(c) || c.is_control() { '-' } else { c }).collect();
    let fichier = format!("{propre}.{extension}");
    let chemin = if essai() {
        etat.donnees.join("enregistrements").join(fichier)
    } else {
        let Some(choix) = app.dialog().file().set_parent(&fenetre).set_file_name(&fichier).add_filter(extension.to_uppercase(), &[extension.as_str()]).blocking_save_file() else { return Ok(None) };
        choix.into_path().map_err(|e| e.to_string())?
    };
    autoriser(&etat, &chemin);
    Ok(Some(chemin.to_string_lossy().into_owned()))
}

#[tauri::command]
fn enregistrer(etat: State<Etat>, chemin: String, texte: String) -> Result<(), String> {
    let c = permis(&etat, &chemin)?;
    ecrire(&c, texte.as_bytes())?;
    noter_recent(&etat, &chemin);
    Ok(())
}

#[tauri::command]
fn exporter(etat: State<Etat>, chemin: String, octets: Vec<u8>) -> Result<(), String> {
    ecrire(&permis(&etat, &chemin)?, &octets)
}

#[tauri::command]
async fn exporter_pdf(etat: State<'_, Etat>, chemin: String, pages: Vec<pdf::PageSvg>) -> Result<(), String> {
    let c = permis(&etat, &chemin)?;
    ecrire(&c, &pdf::pdf(&pages)?)
}

/// Le travail d'un diagramme pas encore enregistré, repris au lancement suivant ; `None` l'efface.
#[tauri::command]
fn brouillon(etat: State<Etat>, texte: Option<String>) -> Result<(), String> {
    let chemin = etat.donnees.join("brouillon.oxydiag");
    match texte {
        Some(t) => ecrire(&chemin, t.as_bytes()),
        None => {
            let _ = std::fs::remove_file(chemin);
            Ok(())
        }
    }
}

#[tauri::command]
fn fermeture_recue(etat: State<Etat>) {
    etat.accuses.store(etat.demandes.load(Ordering::SeqCst), Ordering::SeqCst);
}

#[tauri::command]
fn fenetre_fermer(fenetre: tauri::Window) -> Result<(), String> {
    fenetre.destroy().map_err(|e| e.to_string())
}

fn fichier_demande(args: impl Iterator<Item = String>) -> Option<String> {
    args.skip(1).find(|a| !a.starts_with('-'))
}

fn main() {
    let mut application = tauri::Builder::default().plugin(tauri_plugin_dialog::init()).plugin(tauri_plugin_opener::init());
    if !essai() {
        application = application.plugin(tauri_plugin_single_instance::init(|app, args, cwd| {
            if let Some(f) = fichier_demande(args.into_iter()) {
                let chemin = PathBuf::from(cwd).join(f);
                autoriser(&app.state::<Etat>(), &chemin);
                let _ = app.emit("ouvrir-fichier", chemin.to_string_lossy());
            }
            if let Some(f) = app.get_webview_window("main") {
                let _ = f.unminimize();
                let _ = f.set_focus();
            }
        }));
    }
    let resultat = application
        .setup(|app| {
            app.manage(Etat {
                donnees: dossier_donnees(),
                permis: Mutex::default(),
                demarrage: Mutex::new(fichier_demande(std::env::args()).map(PathBuf::from)),
                demandes: AtomicU32::new(0),
                accuses: AtomicU32::new(0),
                demande_depuis: Default::default(),
            });
            let mut fenetre = WebviewWindowBuilder::new(app, "main", WebviewUrl::default())
                .title("Blueprint")
                .inner_size(1280.0, 800.0)
                .min_inner_size(900.0, 560.0)
                .decorations(false)
                .shadow(true)
                .disable_drag_drop_handler();
            if essai() {
                fenetre = fenetre.position(-4000.0, -4000.0).focused(false).skip_taskbar(true);
                if let Ok(port) = std::env::var("OXYDE_DIAGRAMMES_DEBOGAGE") {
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
                let sans_accuse = etat.demandes.fetch_add(1, Ordering::SeqCst) > etat.accuses.load(Ordering::SeqCst);
                let mut depuis = etat.demande_depuis.lock().unwrap_or_else(|e| e.into_inner());
                // interface bloquée : une nouvelle demande ne ferme d'office que passé 4 s
                if !(sans_accuse && depuis.is_some_and(|d| d.elapsed().as_secs() >= 4)) {
                    if !sans_accuse || depuis.is_none() {
                        *depuis = Some(std::time::Instant::now());
                    }
                    api.prevent_close();
                    let _ = fenetre.emit("fenetre-fermeture", ());
                }
            }
        })
        .invoke_handler(tauri::generate_handler![init, lire, choisir_ouverture, choisir_destination, enregistrer, exporter, exporter_pdf, brouillon, fermeture_recue, fenetre_fermer])
        .run(tauri::generate_context!());
    if resultat.is_err() {
        std::process::exit(1);
    }
}
