//! Emplacements des données.
//!
//! Tout ce que
//! l'utilisateur modifie vit dans `%LOCALAPPDATA%\Documents techniques\Documents`. Rien n'est jamais écrit
//! à côté de l'exe, ni dans le dossier Documents de Windows (souvent synchronisé par OneDrive).
//! Dans le Hub, le dossier technique de WebView2 est celui de l'application (`Etat.technique`).
//!
//! Si `OXYDE_DOCUMENTS_HOME` est définie (tests) : données dans `<valeur>\Documents techniques`.

use std::path::{Path, PathBuf};

use crate::{Erreur, Resultat};

/// Nom du dossier de l'application sous `%LOCALAPPDATA%`, et du dossier de données sous
/// `OXYDE_DOCUMENTS_HOME`.
pub const NOM_DOSSIER: &str = "Oxyde Documents";
/// Sous-dossier des données de l'utilisateur dans `%LOCALAPPDATA%\Documents techniques`.
pub const NOM_DONNEES: &str = "Documents";
/// Variable qui remplace `%LOCALAPPDATA%` comme base (tests) ; elle désactive aussi l'instance unique.
pub const VARIABLE_BASE: &str = "OXYDE_DOCUMENTS_HOME";
/// Racine des dossiers de session sous `%TEMP%`, propre au Hub : le logiciel d'origine vide la sienne
/// (`oxyde-documents-sessions`) à chaque lancement, la partager ferait perdre les images d'un audit ouvert.
pub const NOM_SESSIONS: &str = "oxyde-documents-sessions";

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Chemins {
    /// Dossier de données — renvoyé par `init` (`dataDir`), ouvert par `open_data_dir`.
    pub donnees: PathBuf,
    /// `<données>\Audits` — renvoyé par `init` (`auditsDir`).
    pub audits: PathBuf,
    /// `<données>\Audits\Sauvegardes` — copies `.audit.bak`.
    pub sauvegardes: PathBuf,
    /// `<données>\config.json`
    pub config: PathBuf,
    /// `<données>\Bibliotheque\preconisations.json`
    pub bibliotheque: PathBuf,
    /// `<données>\Bibliotheque\preconisations.avant-import.json`
    pub bibliotheque_avant_import: PathBuf,
    /// `<%TEMP%>\oxyde-documents-sessions` ([`NOM_SESSIONS`]) — un sous-dossier de travail par audit ouvert.
    pub sessions: PathBuf,
}

impl Chemins {
    /// Chemins pour un dossier de données donné ; `temp` = dossier temporaire du système.
    pub fn depuis_donnees(donnees: &Path, temp: &Path) -> Self {
        let donnees = donnees.to_path_buf();
        let audits = donnees.join("Audits");
        let bibliotheque = donnees.join("Bibliotheque");
        Chemins {
            sauvegardes: audits.join("Sauvegardes"),
            config: donnees.join("config.json"),
            bibliotheque_avant_import: bibliotheque.join("preconisations.avant-import.json"),
            bibliotheque: bibliotheque.join("preconisations.json"),
            sessions: temp.join(NOM_SESSIONS),
            audits,
            donnees,
        }
    }

    /// chemins des audits d'**un client**. Les réglages et la bibliothèque de
    /// préconisations, communs à tous les clients, restent dans `donnees` ; les audits du client
    /// et leurs copies de sauvegarde vont dans son dossier (`clients\<identifiant>\Audits`), qui
    /// porte le n° de la société : une société renommée garde ses audits.
    pub fn pour_client(donnees: &Path, dossier_client: &Path, temp: &Path) -> Self {
        let audits = dossier_client.join("Audits");
        Chemins { sauvegardes: audits.join("Sauvegardes"), audits, ..Self::depuis_donnees(donnees, temp) }
    }

    /// Chemins réels du poste (voir l'en-tête du module).
    pub fn resoudre() -> Resultat<Self> {
        let donnees = dossier_donnees(base_de_test().as_deref(), dossier_local().as_deref())
            .ok_or_else(|| Erreur::message("Le dossier de données de Windows (%LOCALAPPDATA%) est introuvable."))?;
        Ok(Self::depuis_donnees(&donnees, &std::env::temp_dir()))
    }
}

/// Dossier de données : `<base de test>\Documents techniques`, sinon `<local>\Documents techniques\Documents`.
pub fn dossier_donnees(base_de_test: Option<&Path>, local: Option<&Path>) -> Option<PathBuf> {
    match base_de_test {
        Some(base) => Some(base.join(NOM_DOSSIER)),
        None => local.map(|local| local.join(NOM_DOSSIER).join(NOM_DONNEES)),
    }
}

/// Valeur de `OXYDE_DOCUMENTS_HOME` si elle est définie et non vide.
pub fn base_de_test() -> Option<PathBuf> {
    std::env::var_os(VARIABLE_BASE).filter(|v| !v.is_empty()).map(PathBuf::from)
}

/// `%LOCALAPPDATA%` tel que Windows le connaît (`FOLDERID_LocalAppData`) : jamais itinérant,
/// jamais synchronisé.
pub fn dossier_local() -> Option<PathBuf> {
    dirs::data_local_dir()
}

/// Dossier Documents connu de Windows (`FOLDERID_Documents`). Aucune donnée n'y vit plus : il
/// ne sert que de dossier de départ aux boîtes d'export et d'import de la bibliothèque.
pub fn dossier_documents() -> Option<PathBuf> {
    dirs::document_dir()
}
