//! Créer, ouvrir, enregistrer, reprendre, fermer un audit : une fonction par commande ; la caisse
//! d'application ouvre les boîtes de dialogue et passe ici le chemin choisi.

use std::io::Write as _;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use serde::Serialize;

use crate::{audit_fichier, fichiers, js, messages, sauvegardes, session, Chemins, Erreur, Json, Resultat, Sessions};

/// Titre de la boîte « Enregistrer sous » de `audit_save_as`.
pub const TITRE_COPIE: &str = "Enregistrer une copie sous";
/// Nom du filtre des boîtes d'audit (extension [`EXTENSION`]).
pub const NOM_FILTRE: &str = "Document technique";
/// Extension des audits, sans le point.
pub const EXTENSION: &str = "oxydoc";
/// Ancienne extension, toujours lue.
pub const ANCIENNE_EXTENSION: &str = "audit";
/// Titre de la boîte « Enregistrer sous » de l'export PDF (`render_pdf`).
pub const TITRE_PDF: &str = "Exporter le rapport en PDF";

/// Extension des audits avec son point, telle qu'elle est ajoutée aux noms.
const POINT_AUDIT: &str = ".oxydoc";

/// `{ sessionId, path }` (`Session`).
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct SessionCreee {
    pub session_id: String,
    pub path: String,
}

/// `{ sessionId, path, audit }` renvoyé par `audit_open`.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct AuditOuvert {
    pub session_id: String,
    pub path: String,
    /// L'audit tel qu'il est dans le fichier (la normalisation est faite par l'interface).
    pub audit: Json,
}

/// `{ path, savedAt }` ; `savedAt` = instant de l'écriture, ISO UTC.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Enregistre {
    pub path: String,
    pub saved_at: String,
}

/// Chemin proposé pour un nouvel audit : `chemin_unique(Audits, nom_sur("<clientName> - <title || 'Document technique'>"), ".audit")`.
/// Lève le message « meta » si la rubrique manque.
fn propose_sans_verrou(chemins: &Chemins, audit: &Json) -> Resultat<PathBuf> {
    let meta = meta(audit)?;
    let titre = meta.get("title");
    let titre = if js::vrai(titre) { js::texte(titre) } else { "Document technique".to_string() };
    let nom = fichiers::nom_sur(&format!("{} - {titre}", js::texte(meta.get("clientName"))));
    Ok(fichiers::chemin_unique(&chemins.audits, &nom, POINT_AUDIT))
}

/// Commande `audit_new` après le choix du fichier (01 § 3.1) : ajoute `.audit` s'il manque ;
/// fichier d'un audit ouvert → [`messages::FICHIER_OUVERT`] (il serait écrasé sous l'audit en
/// cours) ; fichier déjà là (la boîte Windows a demandé confirmation) → copie de sécurité, puis
/// écrasement ; crée la session, écrit l'archive tout de suite, met à jour les récents. Si
/// l'écriture échoue, la session est refermée.
pub fn creer(chemins: &Chemins, sessions: &Sessions, audit: &Json, destination: &Path) -> Resultat<SessionCreee> {
    // ordre des verrous : dossiers, puis nom (toujours le même), sinon deux commandes s'attendent
    let _un_enregistrement_a_la_fois = session::verrou_des_dossiers();
    let _un_nom_a_la_fois = fichiers::verrou(&CHOIX_DU_NOM);
    creer_verrouille(chemins, sessions, audit, destination)
}

/// [`creer`], les deux verrous déjà pris par l'appelant.
fn creer_verrouille(chemins: &Chemins, sessions: &Sessions, audit: &Json, destination: &Path) -> Resultat<SessionCreee> {
    meta(audit)?;
    let fichier = destination_confirmee(destination);
    if sessions.fichier_ouvert(&fichier) {
        return Err(Erreur::message(messages::FICHIER_OUVERT));
    }
    sauvegardes::copie_de_securite(chemins, &fichier);
    let identifiant = sessions.creer(chemins, Some(&fichier))?;
    let ecriture = sessions.obtenir(&identifiant).and_then(|session| ecrire_et_noter(chemins, &session.dossier, audit, &fichier));
    match ecriture {
        Ok(_) => Ok(SessionCreee { session_id: identifiant, path: fichiers::texte_chemin(&fichier) }),
        Err(erreur) => {
            sessions.fermer(&identifiant);
            Err(erreur)
        }
    }
}

/// Création sans boîte, au nom proposé ([`propose_sans_verrou`] puis [`creer`]) : essais et
/// oracle différentiel. Le nom est choisi et le fichier créé sous le même verrou : deux
/// créations simultanées ne peuvent pas prendre le même nom libre.
pub fn nouveau(chemins: &Chemins, sessions: &Sessions, audit: &Json) -> Resultat<SessionCreee> {
    let _un_enregistrement_a_la_fois = session::verrou_des_dossiers();
    let _un_nom_a_la_fois = fichiers::verrou(&CHOIX_DU_NOM);
    let fichier = propose_sans_verrou(chemins, audit)?;
    creer_verrouille(chemins, sessions, audit, &fichier)
}

/// Création au chemin choisi par l'utilisateur.
pub fn nouveau_dans(chemins: &Chemins, sessions: &Sessions, audit: &Json, destination: &Path) -> Resultat<SessionCreee> {
    let _un_enregistrement_a_la_fois = session::verrou_des_dossiers();
    creer_verrouille(chemins, sessions, audit, destination)
}

/// Commande `audit_open` une fois le fichier connu (01 § 3.3) : fichier inexistant →
/// [`crate::messages::FICHIER_INTROUVABLE`] suivi du chemin ; puis, dans l'ordre, copie de
/// sécurité, création de la session, lecture de l'archive (images extraites dans la session),
/// récents (au mieux, voir [`noter_dans_les_recents`]). Si la lecture échoue, la session est
/// refermée et l'erreur remonte.
pub fn ouvrir(chemins: &Chemins, sessions: &Sessions, fichier: &Path) -> Resultat<AuditOuvert> {
    if !fichier.exists() {
        return Err(Erreur::message(format!("{}{}", messages::FICHIER_INTROUVABLE, fichier.display())));
    }
    let identifiant = sessions.creer(chemins, Some(fichier))?;
    let lecture = sessions.obtenir(&identifiant).and_then(|session| {
        let audit = audit_fichier::lire(fichier, &session.dossier)?;
        // la copie de sécurité seulement une fois le fichier lu : rouvrir dix fois un audit abîmé
        // ne doit pas chasser les dix bonnes copies
        sauvegardes::copie_de_securite(chemins, fichier);
        noter_dans_les_recents(chemins, fichier, &audit);
        Ok(audit)
    });
    match lecture {
        Ok(audit) => Ok(AuditOuvert { session_id: identifiant, path: fichiers::texte_chemin(fichier), audit }),
        Err(erreur) => {
            sessions.fermer(&identifiant);
            Err(erreur)
        }
    }
}

/// Commande `audit_save` (01 § 3.4) : session inconnue → message de session ; session sans
/// fichier → [`crate::messages::AUCUN_EMPLACEMENT`] ; écrit l'archive (atomique), met à jour
/// les récents. Trace `[enregistrement] <ms> ms, <Ko> Ko` si `OXYDE_DOCUMENTS_TRACE` est défini.
pub fn enregistrer(chemins: &Chemins, sessions: &Sessions, identifiant: &str, audit: &Json) -> Resultat<Enregistre> {
    // la session est lue sous le verrou : fermée entre-temps, son dossier peut déjà être vide
    let _un_enregistrement_a_la_fois = session::verrou_des_dossiers();
    let session = sessions.obtenir(identifiant)?;
    let fichier = session.fichier.ok_or_else(|| Erreur::message(messages::AUCUN_EMPLACEMENT))?;
    let debut = std::time::Instant::now();
    audit_fichier::ecrire(&session.dossier, audit, &fichier)?;
    if std::env::var_os("OXYDE_DOCUMENTS_TRACE").is_some_and(|valeur| !valeur.is_empty()) {
        let octets = std::fs::metadata(&fichier).map(|metadonnees| metadonnees.len()).unwrap_or(0);
        // sans console (exe lancé par double-clic), l'écriture échoue : ce n'est pas une erreur
        let _ = writeln!(std::io::stdout(), "[enregistrement] {} ms, {} Ko", debut.elapsed().as_millis(), (octets + 512) / 1024);
    }
    noter_dans_les_recents(chemins, &fichier, audit);
    Ok(enregistre(&fichier))
}

/// Chemin proposé par la boîte de `audit_save_as` (01 § 3.5) : le fichier de la session s'il
/// existe, sinon `<Audits>\<nom_sur(clientName)> - Document technique.audit`. Lève le message de
/// session **avant** que la boîte ne s'ouvre.
pub fn chemin_propose_copie(chemins: &Chemins, sessions: &Sessions, identifiant: &str, audit: &Json) -> Resultat<PathBuf> {
    if let Some(fichier) = sessions.obtenir(identifiant)?.fichier {
        // avec l'extension écrite à la fin : la boîte de Windows demande s'il faut remplacer ce nom-là
        return Ok(avec_extension(&fichier));
    }
    let client = meta(audit)?.get("clientName");
    // safeName(x) commence par `String(x || '')` : un client absent donne « Audit »
    let client = if js::vrai(client) { js::texte(client) } else { String::new() };
    Ok(chemins.audits.join(format!("{} - Document technique{POINT_AUDIT}", fichiers::nom_sur(&client))))
}

/// Commande `audit_save_as` après le choix du fichier (01 § 3.5) : ajoute `.audit` si le nom
/// ne finit pas ainsi (sans tenir compte de la casse) et écrit l'archive.
///
/// C'est une **copie** : la session reste sur le fichier ouvert, où vont les enregistrements suivants.
pub fn enregistrer_sous(sessions: &Sessions, identifiant: &str, audit: &Json, destination: &Path) -> Resultat<Enregistre> {
    let _un_enregistrement_a_la_fois = session::verrou_des_dossiers();
    let session = sessions.obtenir(identifiant)?;
    let fichier = destination_confirmee(destination);
    audit_fichier::ecrire(&session.dossier, audit, &fichier)?;
    Ok(enregistre(&fichier))
}

/// Chemin proposé par la boîte de l'export PDF (01 § 4.2, 03 § 12) :
/// `<dossier du .audit de la session, sinon Audits>\<nom_sur(nom)>.pdf`. Lève le message de
/// session **avant** que la boîte ne s'ouvre.
pub fn chemin_propose_pdf(chemins: &Chemins, sessions: &Sessions, identifiant: &str, nom: &str) -> Resultat<PathBuf> {
    let dossier = match sessions.obtenir(identifiant)?.fichier {
        Some(fichier) => fichier.parent().map(Path::to_path_buf).unwrap_or_default(),
        None => chemins.audits.clone(),
    };
    Ok(dossier.join(format!("{}.pdf", fichiers::nom_sur(nom))))
}

/// Entre le choix d'un nom libre et l'écriture du fichier, personne d'autre ne doit choisir
/// (deux créations peuvent se croiser).
static CHOIX_DU_NOM: Mutex<()> = Mutex::new(());

/// `audit.meta` : l'existant levait une erreur du moteur quand il manquait (`undefined` ou
/// `null`) ; une rubrique d'un autre type est lue comme un objet sans propriété.
fn meta(audit: &Json) -> Resultat<&Json> {
    match audit.get("meta") {
        None | Some(Json::Null) => Err(Erreur::message(messages::AUDIT_SANS_META)),
        Some(meta) => Ok(meta),
    }
}

/// `/\.audit$/i.test(chemin) ? chemin : chemin + '.audit'`
fn avec_extension(destination: &Path) -> PathBuf {
    let octets = destination.as_os_str().as_encoded_bytes();
    let deja = octets.len() >= POINT_AUDIT.len() && octets[octets.len() - POINT_AUDIT.len()..].eq_ignore_ascii_case(POINT_AUDIT.as_bytes());
    if deja {
        return destination.to_path_buf();
    }
    // un ancien `.audit` copié devient un `.oxydoc`, pas un `.audit.oxydoc`
    if destination.extension().is_some_and(|e| e.eq_ignore_ascii_case("audit")) {
        return destination.with_extension(EXTENSION);
    }
    let mut complet = destination.as_os_str().to_os_string();
    complet.push(POINT_AUDIT);
    PathBuf::from(complet)
}

/// Fichier à écrire pour le choix de l'utilisateur. La boîte de Windows n'a demandé confirmation que
/// pour le nom choisi : si l'extension ajoutée désigne un autre fichier déjà là, un nom libre est pris.
fn destination_confirmee(destination: &Path) -> PathBuf {
    let fichier = avec_extension(destination);
    if fichier == destination || !fichier.exists() {
        return fichier;
    }
    let base = fichier.file_stem().unwrap_or_default().to_string_lossy();
    fichiers::chemin_unique(fichier.parent().unwrap_or(Path::new("")), &base, POINT_AUDIT)
}

/// Écrit l'archive, place l'audit en tête des récents, date l'enregistrement.
fn ecrire_et_noter(chemins: &Chemins, dossier_session: &Path, audit: &Json, fichier: &Path) -> Resultat<Enregistre> {
    audit_fichier::ecrire(dossier_session, audit, fichier)?;
    noter_dans_les_recents(chemins, fichier, audit);
    Ok(enregistre(fichier))
}

/// plus rien ne lit les récents (l'accueil d'Audit est retiré, les audits s'ouvrent
/// depuis la fiche du client). Ils ne sont donc plus notés : `config.json` n'est plus réécrit à chaque
/// ouverture ni à chaque enregistrement automatique. [`crate::recents`] reste pour relire ceux
/// d'une ancienne configuration (format de `config.json` inchangé).
fn noter_dans_les_recents(_chemins: &Chemins, _fichier: &Path, _audit: &Json) {}

fn enregistre(fichier: &Path) -> Enregistre {
    Enregistre { path: fichiers::texte_chemin(fichier), saved_at: fichiers::maintenant_iso() }
}

#[cfg(test)]
mod essais {
    use super::*;
    use serde_json::json;

    fn preparer(nom: &str) -> (PathBuf, Chemins, Sessions) {
        let base = std::env::temp_dir().join(format!("oxyde-documents-{nom}-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let chemins = Chemins::depuis_donnees(&base.join("données"), &base.join("temp"));
        std::fs::create_dir_all(&chemins.sauvegardes).expect("dossier");
        (base, chemins, Sessions::nouvelle())
    }

    #[test]
    fn un_document_et_ses_images_se_relisent_malgre_les_accents() {
        let (base, chemins, sessions) = preparer("accents");
        let fichier = base.join("Étude d'été – réseau").join("Çà et là.oxydoc");
        let creee = nouveau_dans(&chemins, &sessions, &json!({ "meta": {} }), &fichier).expect("création");
        let image = crate::images::enregistrer(&sessions, &creee.session_id, "svg", b"<svg/>").expect("image");
        let document = json!({ "meta": { "title": "Œuvre" }, "items": [{ "file": image }] });
        enregistrer(&chemins, &sessions, &creee.session_id, &document).expect("écriture");
        sessions.fermer(&creee.session_id);
        let ouvert = ouvrir(&chemins, &sessions, &fichier).expect("ouverture");
        assert_eq!(ouvert.audit, document);
        let dossier = sessions.obtenir(&ouvert.session_id).expect("session").dossier;
        assert_eq!(std::fs::read(dossier.join(image)).expect("image relue"), b"<svg/>");
        sessions.fermer_toutes();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn la_copie_d_un_ancien_audit_ne_remplace_pas_un_oxydoc_sans_le_demander() {
        let (base, chemins, sessions) = preparer("copie");
        let (ancien, voisin) = (base.join("Rapport.audit"), base.join("Rapport.oxydoc"));
        let document = json!({ "meta": {} });
        let id = sessions.creer(&chemins, Some(&ancien)).expect("session");
        std::fs::write(&voisin, "un autre document").expect("voisin");
        assert_eq!(chemin_propose_copie(&chemins, &sessions, &id, &document).expect("nom"), voisin);
        // « Rapport » ou « Rapport.audit » saisi à la main : la boîte n'a rien demandé pour le .oxydoc
        for choisi in [&ancien, &base.join("Rapport")] {
            let copie = enregistrer_sous(&sessions, &id, &document, choisi).expect("copie");
            assert!(Path::new(&copie.path) != voisin && Path::new(&copie.path).is_file());
        }
        assert_eq!(std::fs::read(&voisin).expect("voisin"), b"un autre document");
        // le nom confirmé dans la boîte est bien remplacé
        assert_eq!(Path::new(&enregistrer_sous(&sessions, &id, &document, &voisin).expect("copie").path), voisin);
        sessions.fermer_toutes();
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn fichier_en_lecture_seule_refuse_et_fichier_disparu_recree() {
        let (base, chemins, sessions) = preparer("lecture-seule");
        let fichier = base.join("a.oxydoc");
        let id = nouveau_dans(&chemins, &sessions, &json!({ "meta": {} }), &fichier).expect("création").session_id;
        let avant = std::fs::read(&fichier).expect("lu");
        let mut droits = std::fs::metadata(&fichier).expect("droits").permissions();
        droits.set_readonly(true);
        std::fs::set_permissions(&fichier, droits.clone()).expect("droits");
        let suite = json!({ "meta": { "title": "suite" } });
        assert!(enregistrer(&chemins, &sessions, &id, &suite).is_err());
        assert_eq!(std::fs::read(&fichier).expect("lu"), avant);
        #[allow(clippy::permissions_set_readonly_false)]
        droits.set_readonly(false);
        std::fs::set_permissions(&fichier, droits).expect("droits");
        std::fs::remove_file(&fichier).expect("suppression");
        enregistrer(&chemins, &sessions, &id, &suite).expect("recréé");
        assert!(fichier.is_file());
        sessions.fermer_toutes();
        let _ = std::fs::remove_dir_all(&base);
    }
}
