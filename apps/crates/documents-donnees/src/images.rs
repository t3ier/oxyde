//! Images ajoutées à un audit.

use crate::{fichiers, heic, messages, Erreur, Resultat, Sessions};

/// Extensions admises, après mise en minuscules et réduction aux lettres `a-z` ; `heic` et
/// `heif` (0.31) sont converties en JPEG ([`crate::heic`]).
pub const EXTENSIONS: [&str; 7] = ["png", "jpg", "jpeg", "svg", "gif", "heic", "heif"];

/// Commande `image_save` : `ext` est mis en minuscules et réduit aux lettres `a-z` ; hors de
/// [`EXTENSIONS`] → [`crate::messages::FORMAT_IMAGE`]. Écrit
/// `<session>\images\<16 caractères hexadécimaux aléatoires>.<ext>` (`jpeg` devient `jpg`) et
/// renvoie le chemin relatif `images/<nom>` : c'est cette chaîne qui est rangée dans l'audit.
/// Les octets arrivent en corps brut de la requête, jamais en JSON.
pub fn enregistrer(sessions: &Sessions, identifiant: &str, ext: &str, octets: &[u8]) -> Resultat<String> {
    // la session est contrôlée avant le format, comme l'existant
    let session = sessions.obtenir(identifiant)?;
    let extension: String = ext.to_lowercase().chars().filter(char::is_ascii_lowercase).collect();
    if !EXTENSIONS.contains(&extension.as_str()) {
        return Err(Erreur::message(messages::FORMAT_IMAGE));
    }
    // photo HEIC / HEIF : seul le JPEG converti est gardé ; illisible → rien n'est écrit
    let converti;
    let octets = if heic::est_heic(&extension) {
        converti = heic::en_jpeg(octets).map_err(|_| Erreur::message(messages::HEIC_ILLISIBLE))?;
        &converti[..]
    } else {
        octets
    };
    let extension = heic::extension_gardee(&extension);
    let nom = format!("{}.{extension}", fichiers::hexa_aleatoire()?);
    std::fs::write(session.dossier.join("images").join(&nom), octets)?;
    Ok(format!("images/{nom}"))
}
