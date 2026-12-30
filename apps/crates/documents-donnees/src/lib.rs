//! Données du Hub pour les audits : tout ce que le logiciel lit et écrit hors rendu et hors réseau.
//!
//! Ce que l'utilisateur modifie (config.json, bibliothèque de préconisations, audits, récents,
//! copies .audit.bak) vit dans le dossier de données ([`chemins`]) ; le reste est embarqué dans l'exe.
//!
//! | Module | Contenu |
//! |---|---|
//! | [`chemins`] | emplacements |
//! | [`embarque`] | fichiers livrés dans l'exe |
//! | [`demarrage`] | préparation du dossier de données, objet renvoyé par `init` |
//! | [`fichiers`] | lecture JSON tolérante, écriture atomique, noms de fichiers |
//! | [`config`] | config.json |
//! | [`recents`] | audits récents |
//! | [`bibliotheque`] | préconisations.json, export, import |
//! | [`session`] | table des sessions et dossiers de travail |
//! | [`audit_fichier`] | archive .audit (zip) |
//! | [`sauvegardes`] | copies .audit.bak |
//! | [`audits`] | créer, ouvrir, enregistrer, reprendre un audit |
//! | [`images`] | images ajoutées à un audit |
//! | [`media`] | contenu servi par le protocole `auditmedia` |

pub mod audit_fichier;
pub mod audits;
pub mod bibliotheque;
pub mod chemins;
pub mod config;
pub mod demarrage;
pub mod embarque;
pub mod erreur;
pub mod fichiers;
pub mod heic;
pub mod images;
mod js;
pub mod media;
pub mod messages;
pub mod recents;
pub mod sauvegardes;
pub mod session;

pub use audits::{AuditOuvert, Enregistre, SessionCreee};
pub use bibliotheque::ImportBibliotheque;
pub use chemins::Chemins;
pub use demarrage::Demarrage;
pub use erreur::{Erreur, Resultat};
pub use media::Media;
pub use recents::{Recent, RecentBrut};
pub use session::{attendre_les_enregistrements, SessionOuverte, Sessions};

/// Valeur JSON opaque : l'audit, la configuration et la bibliothèque traversent le côté Rust
/// sans être typés, pour ne perdre ni champ inconnu ni ordre des clés.
pub type Json = serde_json::Value;
