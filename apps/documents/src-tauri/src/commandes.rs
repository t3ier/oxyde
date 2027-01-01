//! Commandes de l'interface, une par méthode de `window.api`. Chacune renvoie `Result<T, String>` :
//! message français affiché tel quel. Ne fait que brancher dialogues et fils.

use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering;
use std::sync::Arc;

use documents_donnees::{audits, bibliotheque, chemins, config, demarrage, images};
use documents_donnees::{AuditOuvert, Demarrage, Enregistre, ImportBibliotheque, Json, SessionCreee};
use documents_rendu::{Apercu, Charge};
use tauri::ipc::{InvokeBody, Request};
use tauri::{AppHandle, State, Window};
use tauri_plugin_dialog::{DialogExt, FileDialogBuilder};
use tauri_plugin_opener::OpenerExt;

use crate::Etat;

type Reponse<T> = Result<T, String>;

const ARRET: &str = "Le traitement s'est arrêté.";

/// Traitement hors du fil de l'interface.
async fn hors_fil<T: Send + 'static>(travail: impl FnOnce() -> Reponse<T> + Send + 'static) -> Reponse<T> {
    tauri::async_runtime::spawn_blocking(travail).await.unwrap_or_else(|_| Err(ARRET.to_string()))
}

fn texte(e: impl std::fmt::Display) -> String {
    e.to_string()
}

fn en_texte(chemin: &Path) -> String {
    chemin.to_string_lossy().into_owned()
}

/// Boîte « Enregistrer sous » ; `None` = annulé. En essai : `<données>\enregistrements`.
fn choisir_destination(dialogue: FileDialogBuilder<tauri::Wry>, fenetre: &Window, propose: &Path) -> Option<PathBuf> {
    if crate::essai() {
        let dossier = crate::dossier_donnees().join("enregistrements");
        let _ = std::fs::create_dir_all(&dossier);
        return propose.file_name().map(|n| dossier.join(n));
    }
    let mut dialogue = dialogue.set_parent(fenetre);
    if let Some(dossier) = propose.parent().filter(|d| !d.as_os_str().is_empty()) {
        dialogue = dialogue.set_directory(dossier);
    }
    if let Some(nom) = propose.file_name() {
        dialogue = dialogue.set_file_name(nom.to_string_lossy());
    }
    dialogue.blocking_save_file().and_then(|choix| choix.into_path().ok())
}

/// Boîte « Ouvrir » ; `None` = annulé (toujours, en essai).
fn choisir_fichier(dialogue: FileDialogBuilder<tauri::Wry>, fenetre: &Window) -> Option<PathBuf> {
    if crate::essai() {
        return None;
    }
    dialogue.set_parent(fenetre).blocking_pick_file().and_then(|choix| choix.into_path().ok())
}

/// Dossier proposé pour les documents : « Documents » de l'utilisateur.
fn dossier_propose() -> PathBuf {
    chemins::dossier_documents().unwrap_or_default()
}

#[tauri::command]
pub async fn init(app: AppHandle, etat: State<'_, Etat>) -> Reponse<Demarrage> {
    etat.preparation.clone()?;
    etat.rendu.preparer_socle();
    let chemins = Arc::clone(&etat.chemins);
    let fichier = etat.demarrage.lock().unwrap_or_else(|e| e.into_inner()).take();
    etat.pret.store(true, Ordering::SeqCst);
    let version = app.package_info().version.to_string();
    hors_fil(move || demarrage::initialiser(&chemins, fichier, &version).map_err(texte)).await
}

#[tauri::command]
pub async fn config_save(etat: State<'_, Etat>, cfg: Json) -> Reponse<Json> {
    let chemins = Arc::clone(&etat.chemins);
    hors_fil(move || config::enregistrer_reglages(&chemins, cfg).map_err(texte)).await
}

#[tauri::command]
pub async fn library_save(etat: State<'_, Etat>, list: Json) -> Reponse<bool> {
    let chemins = Arc::clone(&etat.chemins);
    hors_fil(move || bibliotheque::enregistrer(&chemins, &list).map_err(texte)).await
}

#[tauri::command]
pub async fn library_export(app: AppHandle, fenetre: Window, etat: State<'_, Etat>) -> Reponse<Option<String>> {
    let chemins = Arc::clone(&etat.chemins);
    hors_fil(move || {
        let propose = dossier_propose().join(bibliotheque::NOM_EXPORT);
        let dialogue = app.dialog().file().set_title(bibliotheque::TITRE_EXPORT).add_filter(bibliotheque::NOM_FILTRE, &["json"]);
        match choisir_destination(dialogue, &fenetre, &propose) {
            Some(destination) => bibliotheque::exporter(&chemins, &destination).map(Some).map_err(texte),
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
pub async fn library_pick(app: AppHandle, fenetre: Window) -> Reponse<Option<ImportBibliotheque>> {
    hors_fil(move || {
        let dialogue = app.dialog().file().set_title(bibliotheque::TITRE_IMPORT).add_filter(bibliotheque::NOM_FILTRE, &["json"]);
        match choisir_fichier(dialogue, &fenetre) {
            Some(fichier) => bibliotheque::lire_import(&fichier).map(Some).map_err(texte),
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
pub async fn library_replace(etat: State<'_, Etat>, list: Json) -> Reponse<bool> {
    let chemins = Arc::clone(&etat.chemins);
    hors_fil(move || bibliotheque::remplacer(&chemins, &list).map_err(texte)).await
}

/// Nouveau document : l'emplacement est choisi avant que rien ne soit créé.
#[tauri::command]
pub async fn audit_new(app: AppHandle, fenetre: Window, etat: State<'_, Etat>, audit: Json) -> Reponse<Option<SessionCreee>> {
    let (chemins, sessions, rendu) = (Arc::clone(&etat.chemins), Arc::clone(&etat.sessions), Arc::clone(&etat.rendu));
    hors_fil(move || {
        let client = audit["meta"]["clientName"].as_str().unwrap_or_default();
        let nom: String = client.chars().filter(|c| !c.is_control() && !"\\/:*?\"<>|".contains(*c)).take(120).collect();
        let propose = dossier_propose().join(format!("{} - Document technique.{}", nom.trim(), audits::EXTENSION));
        let dialogue = app.dialog().file().set_title("Nouveau document").add_filter(audits::NOM_FILTRE, &[audits::EXTENSION]);
        let Some(destination) = choisir_destination(dialogue, &fenetre, &propose) else { return Ok(None) };
        let creee = audits::nouveau_dans(&chemins, &sessions, &audit, &destination).map_err(texte)?;
        if let Ok(session) = sessions.obtenir(&creee.session_id) {
            rendu.prechauffer(&session.dossier);
        }
        Ok(Some(creee))
    })
    .await
}

/// Ouvre le fichier donné, ou celui que la boîte désigne.
#[tauri::command]
pub async fn audit_open(app: AppHandle, fenetre: Window, etat: State<'_, Etat>, file: Option<String>) -> Reponse<Option<AuditOuvert>> {
    let (chemins, sessions, rendu) = (Arc::clone(&etat.chemins), Arc::clone(&etat.sessions), Arc::clone(&etat.rendu));
    hors_fil(move || {
        let fichier = match file.filter(|f| !f.is_empty()) {
            Some(f) => PathBuf::from(f),
            None => {
                let dialogue = app.dialog().file().set_title("Ouvrir un document").add_filter(audits::NOM_FILTRE, &[audits::EXTENSION, audits::ANCIENNE_EXTENSION]);
                match choisir_fichier(dialogue, &fenetre) {
                    Some(f) => f,
                    None => return Ok(None),
                }
            }
        };
        let ouvert = audits::ouvrir(&chemins, &sessions, &fichier).map_err(texte)?;
        if let Ok(session) = sessions.obtenir(&ouvert.session_id) {
            rendu.prechauffer(&session.dossier);
        }
        Ok(Some(ouvert))
    })
    .await
}

#[tauri::command]
pub async fn audit_save(etat: State<'_, Etat>, session_id: String, audit: Json) -> Reponse<Enregistre> {
    let (chemins, sessions) = (Arc::clone(&etat.chemins), Arc::clone(&etat.sessions));
    hors_fil(move || audits::enregistrer(&chemins, &sessions, &session_id, &audit).map_err(texte)).await
}

#[tauri::command]
pub async fn audit_save_as(app: AppHandle, fenetre: Window, etat: State<'_, Etat>, session_id: String, audit: Json) -> Reponse<Option<Enregistre>> {
    let (chemins, sessions) = (Arc::clone(&etat.chemins), Arc::clone(&etat.sessions));
    hors_fil(move || {
        let propose = audits::chemin_propose_copie(&chemins, &sessions, &session_id, &audit).map_err(texte)?;
        let dialogue = app.dialog().file().set_title(audits::TITRE_COPIE).add_filter(audits::NOM_FILTRE, &[audits::EXTENSION]);
        match choisir_destination(dialogue, &fenetre, &propose) {
            Some(destination) => audits::enregistrer_sous(&sessions, &session_id, &audit, &destination).map(Some).map_err(texte),
            None => Ok(None),
        }
    })
    .await
}

#[tauri::command]
pub async fn audit_close(etat: State<'_, Etat>, session_id: String) -> Reponse<()> {
    let (sessions, rendu) = (Arc::clone(&etat.sessions), Arc::clone(&etat.rendu));
    hors_fil(move || {
        if let Ok(session) = sessions.obtenir(&session_id) {
            rendu.liberer(&session.dossier);
        }
        sessions.fermer(&session_id);
        Ok(())
    })
    .await
}

/// L'image arrive en corps brut ; session et extension en en-têtes.
#[tauri::command]
pub async fn image_save(requete: Request<'_>, etat: State<'_, Etat>) -> Reponse<String> {
    let entete = |nom: &str| requete.headers().get(nom).and_then(|v| v.to_str().ok()).unwrap_or_default().to_string();
    let (session, ext) = (entete("x-session"), entete("x-ext"));
    let repli;
    let octets: &[u8] = match requete.body() {
        InvokeBody::Raw(octets) => octets,
        InvokeBody::Json(valeur) => {
            repli = serde_json::from_value::<Vec<u8>>(valeur.clone()).map_err(|_| "Image illisible.".to_string())?;
            &repli
        }
    };
    // le HEIC est converti par `images` ; un format inconnu y a son propre message
    if ["png", "jpg", "jpeg", "gif", "svg"].contains(&ext.as_str()) && !documents_rendu::image_lisible(&ext, octets) {
        return Err("image illisible ou abîmée.".to_string());
    }
    images::enregistrer(&etat.sessions, &session, &ext, octets).map_err(texte)
}

#[tauri::command]
pub async fn render_preview(etat: State<'_, Etat>, session_id: String, payload: Charge, known: Json, wanted: Option<Json>) -> Reponse<Apercu> {
    let session = etat.sessions.obtenir(&session_id).map_err(texte)?;
    let rendu = Arc::clone(&etat.rendu);
    let connues = serde_json::from_value::<Vec<String>>(known).unwrap_or_default();
    let voulues = documents_rendu::apercu::pages_voulues(wanted.as_ref());
    hors_fil(move || rendu.apercu_partiel(&session.dossier, payload, connues, voulues).map_err(texte)).await
}

/// Export PDF : l'emplacement d'abord, puis la compilation et l'ouverture.
#[tauri::command]
pub async fn render_pdf(app: AppHandle, fenetre: Window, etat: State<'_, Etat>, session_id: String, payload: Charge, name: String) -> Reponse<Option<String>> {
    let (chemins, sessions, rendu) = (Arc::clone(&etat.chemins), Arc::clone(&etat.sessions), Arc::clone(&etat.rendu));
    hors_fil(move || {
        let session = sessions.obtenir(&session_id).map_err(texte)?;
        let propose = audits::chemin_propose_pdf(&chemins, &sessions, &session_id, &name).map_err(texte)?;
        let dialogue = app.dialog().file().set_title(audits::TITRE_PDF).add_filter("PDF", &["pdf"]);
        let Some(fichier) = choisir_destination(dialogue, &fenetre, &propose) else { return Ok(None) };
        let octets = rendu.pdf(&session.dossier, payload).map_err(texte)?;
        documents_rendu::pdf::ecrire(&fichier, &octets).map_err(texte)?;
        if !crate::essai() {
            // l'absence de lecteur PDF n'est pas une erreur d'export
            let _ = app.opener().open_path(en_texte(&fichier), None::<&str>);
        }
        Ok(Some(en_texte(&fichier)))
    })
    .await
}

#[tauri::command]
pub async fn open_data_dir(app: AppHandle) -> Reponse<()> {
    let _ = app.opener().open_path(en_texte(&crate::dossier_donnees()), None::<&str>);
    Ok(())
}

#[tauri::command]
pub async fn show_file(app: AppHandle, file: String) -> Reponse<()> {
    let _ = app.opener().reveal_item_in_dir(file);
    Ok(())
}

/// Choix d'un dossier de modèle ; il remplace l'actuel et l'application redémarre.
#[tauri::command]
pub async fn modele_importer(app: AppHandle, fenetre: Window) -> Reponse<()> {
    let application = app.clone();
    let pris = hors_fil(move || {
        if crate::essai() {
            return Ok(false);
        }
        let dialogue = application.dialog().file().set_title("Dossier du modèle").set_parent(&fenetre);
        let Some(source) = dialogue.blocking_pick_folder().and_then(|c| c.into_path().ok()) else { return Ok(false) };
        crate::modele::importer(&crate::dossier_donnees(), &source).map(|()| true)
    })
    .await?;
    if pris {
        app.restart();
    }
    Ok(())
}

#[tauri::command]
pub fn fermeture_recue(etat: State<Etat>) {
    etat.accuses.fetch_add(1, Ordering::SeqCst);
}

/// L'interface a tout enregistré : les sessions sont fermées et la fenêtre détruite.
#[tauri::command]
pub async fn fenetre_fermer(fenetre: Window, etat: State<'_, Etat>) -> Reponse<()> {
    let sessions = Arc::clone(&etat.sessions);
    hors_fil(move || {
        documents_donnees::attendre_les_enregistrements(std::time::Duration::from_secs(20));
        sessions.fermer_toutes();
        Ok(())
    })
    .await?;
    fenetre.destroy().map_err(texte)
}
