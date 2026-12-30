//! Bibliothèque de préconisations.
//!
//! Les modèles ne sont ni validés ni transformés (sauf le contrôle de l'import) : JSON opaque.
//! Les boîtes de dialogue sont ouvertes par la caisse d'application, qui passe ici le chemin choisi.

use std::path::{Path, PathBuf};

use serde::Serialize;

use crate::{fichiers, js, messages, Chemins, Erreur, Json, Resultat};

/// Titre de la boîte « Enregistrer sous » de l'export.
pub const TITRE_EXPORT: &str = "Exporter les modèles de préconisations";
/// Titre de la boîte « Ouvrir » de l'import.
pub const TITRE_IMPORT: &str = "Importer des modèles de préconisations";
/// Nom du filtre des deux boîtes (extension `json`).
pub const NOM_FILTRE: &str = "Modèles de préconisations";
/// Nom de fichier proposé à l'export, dans le dossier Documents.
pub const NOM_EXPORT: &str = "Modèles de préconisations Oxyde.json";

/// Résultat de `library_pick` : le fichier choisi et son contenu, sans rien remplacer.
#[derive(Debug, Clone, Serialize)]
pub struct ImportBibliotheque {
    pub file: String,
    pub list: Json,
}

/// Commande `library_load` et champ `library` de `init` : contenu de
/// `preconisations.json`, `[]` si le fichier manque ou est illisible. Ne lève jamais.
pub fn charger(chemins: &Chemins) -> Json {
    fichiers::lire_json(&chemins.bibliotheque).unwrap_or_else(|| Json::Array(Vec::new()))
}

/// Commande `library_save` : écriture atomique, JSON indenté de 2 espaces ; renvoie `true`.
/// Un `preconisations.json` illisible en JSON est d'abord copié dans [`DOSSIER_SAUVEGARDES`]
/// ([`fichiers::copie_si_illisible`]).
pub fn enregistrer(chemins: &Chemins, liste: &Json) -> Resultat<bool> {
    fichiers::copie_si_illisible(&chemins.bibliotheque, &dossier_sauvegardes(chemins));
    fichiers::ecrire_atomique(&chemins.bibliotheque, &fichiers::json_indente(liste)?)?;
    Ok(true)
}

/// Commande `library_export` après le choix du fichier : écrit dans `destination`
/// (écriture directe, UTF-8, indenté 2) **le contenu du fichier sur disque**, pas un argument ;
/// renvoie le chemin choisi.
pub fn exporter(chemins: &Chemins, destination: &Path) -> Resultat<String> {
    std::fs::write(destination, fichiers::json_indente(&charger(chemins))?)?;
    Ok(fichiers::texte_chemin(destination))
}

/// Commande `library_pick` après le choix du fichier : lecture tolérante puis contrôle —
/// tableau non vide dont chaque élément est un objet au `title` non vide après rognage ; sinon
/// [`crate::messages::BIBLIOTHEQUE_INVALIDE`] (aussi quand le JSON est illisible). Ne modifie rien.
pub fn lire_import(fichier: &Path) -> Resultat<ImportBibliotheque> {
    let titre_present = |modele: &Json| modele.get("title").and_then(Json::as_str).is_some_and(|titre| !js::rogner(titre).is_empty());
    match fichiers::lire_json(fichier) {
        Some(Json::Array(modeles)) if !modeles.is_empty() && modeles.iter().all(titre_present) => {
            Ok(ImportBibliotheque { file: fichiers::texte_chemin(fichier), list: Json::Array(modeles) })
        }
        _ => Err(Erreur::message(messages::BIBLIOTHEQUE_INVALIDE)),
    }
}

/// Commande `library_replace` : si `preconisations.json` existe, le copie en
/// `preconisations.avant-import.json` (écrase la copie précédente), puis écriture atomique de
/// `liste` ; renvoie `true`.
pub fn remplacer(chemins: &Chemins, liste: &Json) -> Resultat<bool> {
    // l'ancienne liste est gardée à côté, au cas où
    if chemins.bibliotheque.exists() {
        std::fs::copy(&chemins.bibliotheque, &chemins.bibliotheque_avant_import)?;
    }
    enregistrer(chemins, liste)
}

/// Sous-dossier de `Bibliotheque` où sont gardées les bibliothèques remplacées par une
/// bibliothèque livrée.
pub const DOSSIER_SAUVEGARDES: &str = "Sauvegardes";
/// Nombre de bibliothèques remplacées gardées dans [`DOSSIER_SAUVEGARDES`].
pub const SAUVEGARDES_GARDEES: usize = 5;
/// Début du nom des copies : `preconisations.avant-v<N>-<AAAA-MM-JJ-HH-mm-ss>.json`.
const PREFIXE_SAUVEGARDE: &str = "preconisations.avant-v";

/// Remplacement de la bibliothèque du poste par celle de l'exe, renvoyé à l'interface par
/// `init` (champ `libraryUpdate`) pour un message discret.
#[derive(Debug, Clone, PartialEq, Eq, Serialize)]
pub struct MiseAJourBibliotheque {
    /// Version de la bibliothèque livrée ([`crate::config::VERSION_PRECONISATIONS`]).
    pub version: u32,
    /// Chemin absolu de la copie de l'ancienne bibliothèque.
    pub backup: String,
}

/// Ce que [`installer_livree`] a fait.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Installation {
    /// La bibliothèque livrée est en place (fichier absent, ou déjà identique) : rien à signaler.
    Posee,
    /// L'ancienne bibliothèque a été copiée puis remplacée.
    Remplacee(MiseAJourBibliotheque),
    /// Le fichier du poste n'a pu être ni lu ni copié (tenu par un autre programme…) : rien
    /// n'est remplacé sans copie ; la version n'est pas notée, le lancement suivant réessaie.
    Reportee,
}

/// Bibliothèque livrée avec une nouvelle version : la copie
/// `<Bibliotheque>\Sauvegardes\preconisations.avant-v<version>-<horodatage local>.json` est
/// faite d'abord (octet pour octet, même si le fichier est illisible en JSON), puis le fichier
/// du poste est remplacé par [`le modèle`], et seules les
/// [`SAUVEGARDES_GARDEES`] copies les plus récentes sont gardées. Ne décide pas s'il faut le
/// faire : c'est [`crate::demarrage::preparer`] qui compare les versions.
pub fn installer_livree(chemins: &Chemins, version: u32, horodatage: &str) -> Resultat<Installation> {
    let livree = crate::embarque::modele().bibliotheque;
    let ancienne = match std::fs::read(&chemins.bibliotheque) {
        Ok(octets) => octets,
        Err(erreur) if erreur.kind() == std::io::ErrorKind::NotFound => {
            fichiers::ecrire_atomique(&chemins.bibliotheque, livree)?;
            return Ok(Installation::Posee);
        }
        Err(_) => return Ok(Installation::Reportee),
    };
    if ancienne == livree {
        return Ok(Installation::Posee);
    }
    let dossier = dossier_sauvegardes(chemins);
    let copie = (|| -> Resultat<PathBuf> {
        std::fs::create_dir_all(&dossier)?;
        let base = format!("{PREFIXE_SAUVEGARDE}{version}-{horodatage}");
        let mut copie = dossier.join(format!("{base}.json"));
        let mut rang = 2;
        while copie.exists() {
            copie = dossier.join(format!("{base}-{rang}.json"));
            rang += 1;
        }
        fichiers::ecrire_atomique(&copie, &ancienne)?;
        Ok(copie)
    })();
    let Ok(copie) = copie else { return Ok(Installation::Reportee) };
    // fichier tenu au moment du remplacement : l'ancien contenu reste en place, le lancement
    // ne s'arrête pas pour autant
    if fichiers::ecrire_atomique(&chemins.bibliotheque, livree).is_err() {
        return Ok(Installation::Reportee);
    }
    trier_les_sauvegardes(&dossier, &copie);
    Ok(Installation::Remplacee(MiseAJourBibliotheque { version, backup: fichiers::texte_chemin(&copie) }))
}

/// `<données>\Bibliotheque\Sauvegardes`.
pub fn dossier_sauvegardes(chemins: &Chemins) -> PathBuf {
    chemins.bibliotheque.parent().map(|parent| parent.join(DOSSIER_SAUVEGARDES)).unwrap_or_else(|| PathBuf::from(DOSSIER_SAUVEGARDES))
}

/// Horodatage local des copies, triable : `AAAA-MM-JJ-HH-mm-ss`.
pub fn horodatage_maintenant() -> String {
    chrono::Local::now().format("%Y-%m-%d-%H-%M-%S").to_string()
}

/// Ne garde que les [`SAUVEGARDES_GARDEES`] copies les plus récentes, classées par leur
/// horodatage (le numéro de version, de longueur variable, est ignoré). `neuve` (la copie qui
/// vient d'être faite) n'est jamais supprimée, même si l'horloge du poste retarde sur les
/// copies existantes : elle compte parmi les gardées et les plus anciennes des autres partent.
/// Les autres fichiers du dossier ne sont pas touchés ; une suppression impossible est ignorée.
fn trier_les_sauvegardes(dossier: &Path, neuve: &Path) {
    let Ok(entrees) = std::fs::read_dir(dossier) else { return };
    let neuve = neuve.file_name().and_then(|n| n.to_str()).unwrap_or_default().to_string();
    let mut copies: Vec<(String, String)> = entrees
        .flatten()
        .filter_map(|entree| entree.file_name().into_string().ok())
        .filter(|nom| *nom != neuve)
        .filter_map(|nom| {
            let reste = nom.strip_prefix(PREFIXE_SAUVEGARDE)?.strip_suffix(".json")?;
            let (version, horodatage) = reste.split_once('-')?;
            (!version.is_empty() && version.bytes().all(|c| c.is_ascii_digit())).then(|| (horodatage.to_string(), nom.clone()))
        })
        .collect();
    copies.sort();
    // la copie neuve occupe une des places
    let en_trop = copies.len().saturating_sub(SAUVEGARDES_GARDEES.saturating_sub(1));
    for (_, nom) in &copies[..en_trop] {
        let _ = std::fs::remove_file(dossier.join(nom));
    }
}
