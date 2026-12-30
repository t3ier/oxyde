//! Contenu servi par le protocole `auditmedia`.
//!
//! Sous Tauri l'interface demande `http://auditmedia.localhost/<chemin>` : ce qui était l'hôte
//! (`charte`, `session`) est devenu le premier segment du chemin. Le gestionnaire de protocole
//! de la caisse d'application ne fait que traduire [`Media`] en réponse HTTP.

use std::borrow::Cow;

use percent_encoding::percent_decode_str;

use crate::Sessions;

/// Une image à renvoyer.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Media {
    /// `image/png`, `image/jpeg`, `image/svg+xml` ou `image/gif` — indispensable pour les SVG.
    pub type_mime: &'static str,
    /// Octets embarqués (charte) ou lus dans le dossier de la session.
    pub octets: Cow<'static, [u8]>,
}

/// Résout le chemin d'une requête (`/charte/logo-sud.png`, `/session/<id>/images/<nom>`),
/// segments décodés en pourcentage ; `None` → réponse 404 à corps vide.
/// - `charte/<fichier>` : image **embarquée** ([`crate::embarque::charte`]), premier niveau
///   seulement (`apercu/…` et `polices/…` ne sont pas servis)
///   cherché dans le dossier de données.
/// - `session/<id>/images/<fichier>` : fichier du dossier de travail ; `None` si la session est
///   inconnue, si le dossier n'est pas exactement `images`, si le nom est vide ou porte un
///   séparateur, ou si le fichier manque. Les segments suivants sont ignorés.
pub fn servir(sessions: &Sessions, chemin: &str) -> Option<Media> {
    let mut segments = chemin.trim_start_matches('/').split('/').map(decoder);
    match segments.next()??.as_str() {
        "charte" => {
            let nom = nom_simple(segments.next()??)?;
            // une police est un fichier de premier niveau pour personne : seules les images sortent
            let type_mime = type_mime(&nom);
            // sans tenir compte de la casse : l'existant lisait le dossier Charte de Windows
            let octets = crate::embarque::modele().charte
                .iter()
                .find(|(fichier, _)| fichier.eq_ignore_ascii_case(&nom))
                .map(|(_, octets)| *octets)
                .filter(|_| type_mime.starts_with("image/"))?;
            Some(Media { type_mime, octets: Cow::Borrowed(octets) })
        }
        "session" => {
            let session = sessions.obtenir(&segments.next()??).ok()?;
            if segments.next()??.as_str() != "images" {
                return None;
            }
            let nom = nom_simple(segments.next()??)?;
            let octets = std::fs::read(session.dossier.join("images").join(&nom)).ok()?;
            Some(Media { type_mime: type_mime(&nom), octets: Cow::Owned(octets) })
        }
        _ => None,
    }
}

/// Segment d'URL décodé ; `None` s'il n'est pas de l'UTF-8 valide.
fn decoder(segment: &str) -> Option<String> {
    percent_decode_str(segment).decode_utf8().ok().map(Cow::into_owned)
}

/// Nom de fichier nu : ni vide, ni séparateur (même venu d'un `%2F` décodé), ni remontée, ni
/// lecteur (`C:x.png` lirait dans le dossier courant ; l'existant le refusait aussi, car
/// `path.basename('C:x.png')` vaut `x.png`).
fn nom_simple(nom: String) -> Option<String> {
    (!nom.contains(['/', '\\']) && crate::fichiers::nom_de_fichier_seul(&nom)).then_some(nom)
}

/// Type de contenu d'après l'extension du nom (sans tenir compte de la casse).
pub fn type_mime(nom: &str) -> &'static str {
    let extension = nom.rsplit_once('.').map(|(_, e)| e.to_ascii_lowercase()).unwrap_or_default();
    match extension.as_str() {
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "svg" => "image/svg+xml",
        "gif" => "image/gif",
        _ => "application/octet-stream",
    }
}
