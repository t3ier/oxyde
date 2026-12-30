//! Archive `.audit` : format d'le logiciel d'origine, lisible dans les deux sens.

use std::collections::HashSet;
use std::io::{Cursor, Read, Write};
use std::path::Path;

use chrono::{Datelike, Timelike};
use zip::result::ZipError;
use zip::write::SimpleFileOptions;
use zip::{CompressionMethod, ZipArchive, ZipWriter};

use crate::{fichiers, js, messages, Erreur, Json, Resultat};

/// Message quand le fichier n'est pas une archive zip (l'existant relayait un message anglais
/// de la bibliothèque zip.
pub const PAS_UNE_ARCHIVE: &str = "Ce fichier n'est pas un document valide (archive illisible).";

/// Message quand `audit.json` n'est pas du JSON (l'existant relayait l'erreur anglaise de
/// `JSON.parse`).
pub const JSON_ILLISIBLE: &str = "Ce fichier n'est pas un document valide (audit.json illisible).";

/// Nom de l'entrée qui porte l'audit.
const ENTREE_AUDIT: &str = "audit.json";
/// Préfixe des entrées d'images, et des références d'images dans l'audit.
const PREFIXE_IMAGES: &str = "images/";

/// `collectImages` : parcours récursif de l'audit ; est retenue toute **valeur de
/// propriété d'objet** de type chaîne qui correspond à `^images/[\w.-]+$` (`\w` = `[A-Za-z0-9_]`).
/// Une chaîne placée directement dans un tableau n'est pas examinée. Sans doublon, dans l'ordre
/// de première rencontre.
pub fn images_referencees(audit: &Json) -> Vec<String> {
    let mut references = Vec::new();
    let mut vues = HashSet::new();
    collecter(audit, &mut references, &mut vues);
    references
}

fn collecter<'a>(noeud: &'a Json, references: &mut Vec<String>, vues: &mut HashSet<&'a str>) {
    match noeud {
        Json::Array(elements) => elements.iter().for_each(|element| collecter(element, references, vues)),
        Json::Object(objet) => {
            for (_, valeur) in js::entrees(objet) {
                match valeur {
                    Json::String(texte) if est_reference(texte) => {
                        if vues.insert(texte) {
                            references.push(texte.clone());
                        }
                    }
                    autre => collecter(autre, references, vues),
                }
            }
        }
        _ => {}
    }
}

/// `/^images\/[\w.-]+$/`
fn est_reference(texte: &str) -> bool {
    texte
        .strip_prefix(PREFIXE_IMAGES)
        .is_some_and(|nom| !nom.is_empty() && nom.bytes().all(|octet| octet.is_ascii_alphanumeric() || matches!(octet, b'_' | b'.' | b'-')))
}

/// `writeAuditFile` : archive zip avec `audit.json` (JSON compact, UTF-8, compressé) et,
/// pour chaque image référencée **présente** dans `<dossier_session>\images`, une entrée
/// `images/<nom>` stockée sans compression (méthode 0). Construite en mémoire, écrite de façon
/// atomique. Une image référencée mais absente est ignorée en silence.
pub fn ecrire(dossier_session: &Path, audit: &Json, fichier: &Path) -> Resultat<()> {
    let archive = construire(dossier_session, audit).map_err(erreur_d_ecriture)?;
    fichiers::ecrire_atomique(fichier, &archive)
}

fn construire(dossier_session: &Path, audit: &Json) -> Result<Vec<u8>, ZipError> {
    let mut images: Vec<(String, std::path::PathBuf)> = images_referencees(audit)
        .into_iter()
        .map(|reference| {
            let source = dossier_session.join(&reference);
            (reference, source)
        })
        // absente (ou « images/.. », qui désigne un dossier) : ignorée en silence
        .filter(|(_, source)| source.is_file())
        .collect();
    // la bibliothèque zip de l'existant rangeait les entrées par nom avant d'écrire
    images.sort_by_cached_key(|(nom, _)| rang_de_tri(nom));

    let mut archive = ZipWriter::new(Cursor::new(Vec::new()));
    let compresse = SimpleFileOptions::default().compression_method(CompressionMethod::Deflated);
    archive.start_file(ENTREE_AUDIT, compresse.last_modified_time(date_dos(chrono::Local::now())))?;
    archive.write_all(&js::ecrire(audit, false))?;
    // JPEG et PNG ne gagnent rien à être recompressés
    let stocke = SimpleFileOptions::default().compression_method(CompressionMethod::Stored);
    for (nom, source) in images {
        let octets = std::fs::read(&source)?;
        let modifie = std::fs::metadata(&source).and_then(|m| m.modified()).map(chrono::DateTime::<chrono::Local>::from);
        archive.start_file(nom, stocke.last_modified_time(modifie.map(date_dos).unwrap_or_default()))?;
        archive.write_all(&octets)?;
    }
    Ok(archive.finish()?.into_inner())
}

/// Ordre de `String.prototype.localeCompare` sur les noms en minuscules, pour les seuls
/// caractères possibles dans un nom d'image référencé : `_` puis `-` puis `.`, les chiffres,
/// les lettres.
fn rang_de_tri(nom: &str) -> Vec<u8> {
    nom.bytes()
        .map(|octet| match octet.to_ascii_lowercase() {
            b'_' => 0,
            b'-' => 1,
            b'.' => 2,
            chiffre @ b'0'..=b'9' => 3 + (chiffre - b'0'),
            lettre @ b'a'..=b'z' => 13 + (lettre - b'a'),
            // « / » de « images/ », commun à tous les noms
            _ => 39,
        })
        .collect()
}

/// Date d'une entrée, heure locale à deux secondes près (format MS-DOS des archives zip) ;
/// 1980 si la date ne s'y écrit pas.
fn date_dos(instant: chrono::DateTime<chrono::Local>) -> zip::DateTime {
    let champ = |valeur: u32| u8::try_from(valeur).unwrap_or(0);
    u16::try_from(instant.year())
        .ok()
        .and_then(|annee| zip::DateTime::from_date_and_time(annee, champ(instant.month()), champ(instant.day()), champ(instant.hour()), champ(instant.minute()), champ(instant.second())).ok())
        .unwrap_or_default()
}

fn erreur_d_ecriture(erreur: ZipError) -> Erreur {
    match erreur {
        ZipError::Io(erreur) => Erreur::Es(erreur),
        autre => Erreur::message(format!("L'archive du document n'a pas pu être construite : {autre}")),
    }
}

/// `readAuditFile` : ouvre l'archive ([`PAS_UNE_ARCHIVE`] si ce n'en est pas une) ;
/// sans entrée `audit.json` → [`crate::messages::AUDIT_INVALIDE`] ; chaque entrée non-dossier
/// dont le nom commence par `images/` est écrite dans `<dossier_session>\images\<nom de base>`
/// — jamais un chemin venant de l'archive. Renvoie l'audit tel quel (pas de normalisation).
pub fn lire(fichier: &Path, dossier_session: &Path) -> Resultat<Json> {
    let illisible = || Erreur::message(PAS_UNE_ARCHIVE);
    // lue d'un trait, comme l'existant : le fichier n'est pas tenu ouvert pendant l'extraction
    let mut archive = ZipArchive::new(Cursor::new(std::fs::read(fichier)?)).map_err(|_| illisible())?;
    // deux entrées du même nom : l'existant refusait l'archive, on ne saurait pas laquelle croire
    if archive.has_duplicate_names() {
        return Err(illisible());
    }

    let audit = {
        let mut entree = match archive.by_name(ENTREE_AUDIT) {
            Ok(entree) => entree,
            Err(ZipError::FileNotFound) => return Err(Erreur::message(messages::AUDIT_INVALIDE)),
            Err(_) => return Err(illisible()),
        };
        let mut octets = Vec::new();
        entree.read_to_end(&mut octets).map_err(|_| illisible())?;
        // pas de retrait du BOM ici, comme l'existant
        fichiers::analyser(&octets, false).ok_or_else(|| Erreur::message(JSON_ILLISIBLE))?
    };

    let images = dossier_session.join("images");
    for rang in 0..archive.len() {
        let mut entree = archive.by_index(rang).map_err(|_| illisible())?;
        // noms lus en UTF-8, comme l'existant, que l'archive le déclare ou non
        let nom = String::from_utf8_lossy(entree.name_raw()).into_owned();
        if nom.ends_with(['/', '\\']) || !nom.starts_with(PREFIXE_IMAGES) {
            continue;
        }
        let Some(nom) = nom_de_base(&nom) else { continue };
        let mut octets = Vec::new();
        entree.read_to_end(&mut octets).map_err(|_| illisible())?;
        std::fs::write(images.join(nom), octets)?;
    }
    Ok(audit)
}

/// `path.basename` de Windows : ce qui suit le dernier `/` ou `\`. `None` pour un nom qui ne
/// désigne pas un fichier du dossier (`..`, `.`, ni `C:nom`).
fn nom_de_base(nom: &str) -> Option<&str> {
    let base = nom.rsplit(['/', '\\']).next().unwrap_or(nom);
    crate::fichiers::nom_de_fichier_seul(base).then_some(base)
}
