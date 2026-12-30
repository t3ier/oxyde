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

/// Valeur JSON opaque : `data.json` et les repères `<chap>` ne sont pas typés côté Rust.
pub type Json = serde_json::Value;
