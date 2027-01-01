//! Rendu du rapport par Typst lié en bibliothèque : aperçu page à page et export PDF.
//!
//! La caisse ne connaît ni Tauri ni `ua-donnees` : le gabarit, la charte et les polices de
//! marque lui sont remis à la construction ([`Ressources`]) ; les polices de Windows (liste de
//! `render.cjs` puis toutes celles du système, comme le moteur d'origine) sont lues sur le poste.
//!
//! | Module | Contenu |
//! |---|---|
//! | [`moteur`] | fil dédié, file d'attente, socle préparé au démarrage, préchauffage, libération |
//! | [`monde`] | fichiers vus par le gabarit, écriture des entrées |
//! | [`polices`] | polices chargées une fois par processus |
//! | [`apercu`] | pages SVG, empreintes, aperçu partiel (`wanted`), repères de chapitres |
//! | [`pdf`] | export PDF et écriture du fichier |
//! | [`vignettes`] | copies réduites des photos pour l'aperçu, cache local du poste |

pub mod apercu;
pub mod erreur;
pub mod messages;
pub mod moteur;
pub mod monde;
pub mod pdf;
pub mod polices;
pub mod vignettes;

pub use apercu::{Apercu, PageApercu};
pub use erreur::{Erreur, Resultat};
pub use monde::{Charge, Graphique};
pub use moteur::{Moteur, Ressources};

/// Typst sait dessiner cette image. Une seule image refusée empêcherait l'aperçu et l'export de tout
/// le document : elle est contrôlée à l'import, avec le format que Typst déduit de l'extension.
pub fn image_lisible(ext: &str, octets: &[u8]) -> bool {
    use typst::foundations::Bytes;
    use typst::visualize::{ExchangeFormat, RasterImage, SvgImage};
    let donnees = Bytes::new(octets.to_vec());
    let format = match ext {
        "svg" => return SvgImage::new(donnees).is_ok(),
        "png" => ExchangeFormat::Png,
        "gif" => ExchangeFormat::Gif,
        _ => ExchangeFormat::Jpg,
    };
    RasterImage::plain(donnees, format).is_ok()
}

/// Valeur JSON opaque : `data.json` et les repères `<chap>` ne sont pas typés côté Rust.
pub type Json = serde_json::Value;
