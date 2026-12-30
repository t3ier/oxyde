//! Préparation du dossier de données au lancement et objet renvoyé par `init`.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};

use serde::Serialize;

use crate::bibliotheque::{Installation, MiseAJourBibliotheque};
use crate::{bibliotheque, chemins, config, embarque, fichiers, messages, recents, session, Chemins, Erreur, Json, Recent, Resultat};

/// Objet de démarrage renvoyé à l'interface.
#[derive(Debug, Clone, Serialize)]
#[serde(rename_all = "camelCase")]
pub struct Demarrage {
    /// Configuration complète, champs inconnus compris ([`crate::config::charger`]).
    pub config: Json,
    pub recents: Vec<Recent>,
    /// Chemin absolu du dossier de données, `%LOCALAPPDATA%\Documents techniques\Documents`
    /// (affiché dans les Réglages).
    pub data_dir: String,
    /// Chemin absolu de `<données>\Audits`.
    pub audits_dir: String,
    /// Tableau de modèles de préconisations, `[]` si le fichier manque.
    pub library: Json,
    /// `fonctionnement.json` embarqué, à défaut `{ "items": [] }`.
    pub fonctionnement: Json,
    /// `constats.json` embarqué, à défaut `{ "items": [] }`.
    pub constats: Json,
    /// `.audit` passé en argument au lancement, sinon `null`.
    pub startup_file: Option<String>,
    /// `"<version> du <JJ/MM/AAAA HH:MM>"`, affiché tel quel sur l'accueil.
    pub version: String,
    /// Bibliothèque du poste remplacée par celle de l'exe à ce lancement (message discret de
    /// l'accueil), sinon `null`.
    pub library_update: Option<MiseAJourBibliotheque>,
}

/// Remplacements faits par [`preparer`] dans ce processus, par dossier de données (un seul en
/// usage réel ; plusieurs pendant les essais, qui tournent en parallèle) ; relus par
/// [`initialiser`] : chaque `init` du même lancement renvoie le message.
static MISES_A_JOUR: Mutex<Vec<(PathBuf, MiseAJourBibliotheque)>> = Mutex::new(Vec::new());

fn mises_a_jour() -> MutexGuard<'static, Vec<(PathBuf, MiseAJourBibliotheque)>> {
    MISES_A_JOUR.lock().unwrap_or_else(|empoisonne| empoisonne.into_inner())
}

/// Remplacement noté pour ce dossier de données.
fn mise_a_jour_de(chemins: &Chemins) -> Option<MiseAJourBibliotheque> {
    mises_a_jour().iter().find(|(donnees, _)| *donnees == chemins.donnees).map(|(_, mise_a_jour)| mise_a_jour.clone())
}

/// Prépare le dossier de données, une fois, avant la création de la fenêtre
/// (le dossier de données est celui de
/// [`crate::chemins`], plus « Documents\Documents techniques ») :
/// 1. reprise de l'ancienne installation si `dossier_exe` est donné ([`reprendre_ancienne_installation`]) ;
/// 2. création de `Audits`, `Audits\Sauvegardes`, `Bibliotheque` ;
/// 3. bibliothèque de préconisations ([`installer_bibliotheque`]) : écrite depuis l'exe si elle
///    est absente ; au premier lancement d'une nouvelle version de la bibliothèque livrée
///    ([`config::VERSION_PRECONISATIONS`]), l'ancienne est copiée dans
///    `Bibliotheque\Sauvegardes` puis remplacée ;
/// 4. lecture, normalisation (logos `.jpg` → `.png`) et réécriture de `config.json`
///    (versions notées comprises) ;
/// 5. suppression **synchrone** de la racine des sessions ([`crate::session::purger_racine`]).
///
/// Une erreur ici est rapportée par `init` (« Démarrage impossible : … »).
pub fn preparer(chemins: &Chemins, dossier_exe: Option<&Path>) -> Resultat<()> {
    preparer_a(chemins, dossier_exe, &bibliotheque::horodatage_maintenant())
}

/// [`preparer`] avec l'horodatage des copies de bibliothèque donné (essais).
pub(crate) fn preparer_a(chemins: &Chemins, dossier_exe: Option<&Path>, horodatage: &str) -> Resultat<()> {
    if let Some(dossier_exe) = dossier_exe {
        reprendre_ancienne_installation(chemins, dossier_exe)?;
    }
    std::fs::create_dir_all(&chemins.audits)?;
    std::fs::create_dir_all(&chemins.sauvegardes)?;
    let remplacement = {
        let _lecture_puis_ecriture = config::verrou();
        // config.json absent ou illisible : la version notée est perdue, pas forcément ancienne
        let config_lue = matches!(fichiers::lire_json(&chemins.config), Some(Json::Object(_)));
        let mut reglages = config::charger(chemins);
        config::marquer_versions(&mut reglages);
        let remplacement = installer_bibliotheque(chemins, &mut reglages, config_lue, horodatage)?;
        config::enregistrer(chemins, &reglages)?;
        remplacement
    };
    {
        let mut notes = mises_a_jour();
        notes.retain(|(donnees, _)| *donnees != chemins.donnees);
        if let Some(mise_a_jour) = remplacement {
            notes.push((chemins.donnees.clone(), mise_a_jour));
        }
    }
    session::purger_racine(chemins);
    Ok(())
}

/// Bibliothèque livrée avec chaque exe. Version notée dans
/// `reglages` égale ou plus récente (exe plus ancien relancé) : la bibliothèque du poste reste,
/// elle n'est écrite que si elle manque. Sinon : [`bibliotheque::installer_livree`], puis la
/// version est notée — sauf si le remplacement est reporté (fichier tenu), pour réessayer au
/// lancement suivant. Renvoie le remplacement à signaler, s'il y en a eu un. Les audits ne sont
/// jamais touchés.
///
/// `config_lue` faux (config.json absent, abîmé ou remis par défaut) alors qu'une bibliothèque
/// existe : on ne sait pas quelle version elle est, elle est gardée et la version livrée est
/// notée (jamais de remplacement sur une simple perte de réglages).
fn installer_bibliotheque(chemins: &Chemins, reglages: &mut Json, config_lue: bool, horodatage: &str) -> Resultat<Option<MiseAJourBibliotheque>> {
    let livree = config::VERSION_PRECONISATIONS;
    let a_jour = config::version_preconisations(reglages) >= f64::from(livree);
    if a_jour || (!config_lue && chemins.bibliotheque.exists()) {
        if !chemins.bibliotheque.exists() {
            fichiers::ecrire_atomique(&chemins.bibliotheque, embarque::modele().bibliotheque)?;
        }
        if !a_jour {
            if let Json::Object(reglages) = reglages {
                reglages.insert(config::CLE_VERSION_PRECONISATIONS.to_string(), Json::from(livree));
            }
        }
        return Ok(None);
    }
    let remplacement = match bibliotheque::installer_livree(chemins, livree, horodatage)? {
        Installation::Reportee => return Ok(None),
        Installation::Posee => None,
        Installation::Remplacee(mise_a_jour) => Some(mise_a_jour),
    };
    if let Json::Object(reglages) = reglages {
        reglages.insert(config::CLE_VERSION_PRECONISATIONS.to_string(), Json::from(livree));
    }
    Ok(remplacement)
}

/// Ce qui est repris d'une ancienne installation ; la charte, les modèles et l'application
/// qu'elle contenait sont désormais dans l'exe.
const A_REPRENDRE: [&str; 3] = ["Audits", "Bibliotheque", "config.json"];

/// Reprise des données de l'ancienne version : si
/// `<dossier_exe>\Documents techniques` existe et que `chemins.donnees` n'existe pas encore, copie une
/// fois `Audits`, `Bibliotheque` et `config.json`, sans rien supprimer dans l'ancien dossier.
/// Renvoie `true` si une copie a eu lieu. Les récents qui désignaient un fichier de l'ancien
/// dossier désignent ensuite sa copie ([`reorienter_les_recents`]) : sinon l'accueil ouvrirait
/// les anciennes copies, que l'on modifierait alors que les copies reprises resteraient figées.
/// Les autres récents (audits rangés ailleurs) gardent leur chemin.
pub fn reprendre_ancienne_installation(chemins: &Chemins, dossier_exe: &Path) -> Resultat<bool> {
    let ancien = dossier_exe.join(chemins::NOM_DOSSIER);
    if chemins.donnees.exists() || !ancien.is_dir() {
        return Ok(false);
    }
    // un dossier du même nom sans rien de ces trois-là n'est pas une ancienne installation
    // (par exemple %LOCALAPPDATA%\Documents techniques si l'exe est posé dans %LOCALAPPDATA%)
    let presents: Vec<&str> = A_REPRENDRE.into_iter().filter(|nom| ancien.join(nom).exists()).collect();
    if presents.is_empty() {
        return Ok(false);
    }
    // Copie dans un dossier voisin, renommé à la fin : une copie interrompue ne laisse pas un
    // dossier de données à moitié rempli que le lancement suivant prendrait pour complet.
    let mut provisoire = chemins.donnees.as_os_str().to_os_string();
    provisoire.push(".reprise");
    let provisoire = PathBuf::from(provisoire);
    fichiers::supprimer_au_mieux(&provisoire);
    let copie = std::fs::create_dir_all(&provisoire)
        .and_then(|()| presents.iter().try_for_each(|nom| copier(&ancien.join(nom), &provisoire.join(nom))))
        .and_then(|()| std::fs::rename(&provisoire, &chemins.donnees));
    match copie {
        Ok(()) => {
            reorienter_les_recents(chemins, &ancien)?;
            Ok(true)
        }
        Err(erreur) => {
            fichiers::supprimer_au_mieux(&provisoire);
            Err(Erreur::message(format!("{}{} : {erreur}", messages::REPRISE_IMPOSSIBLE, ancien.display())))
        }
    }
}

/// Après la reprise : chaque récent `<ancien>\<reste>` (casse ignorée, comme Windows) devient
/// `<données>\<reste>` si cette copie existe. `config.json` repris est réécrit seulement si un
/// chemin a changé ; illisible, il est laissé tel quel (le démarrage le remet par défaut).
fn reorienter_les_recents(chemins: &Chemins, ancien: &Path) -> Resultat<()> {
    let Some(mut reglages) = fichiers::lire_json(&chemins.config) else { return Ok(()) };
    let Some(Json::Array(recents)) = reglages.get_mut("recents") else { return Ok(()) };
    let prefixe: Vec<char> = format!("{}\\", fichiers::texte_chemin(ancien)).to_lowercase().chars().collect();
    let mut change = false;
    for recent in recents.iter_mut() {
        let Some(Json::String(chemin)) = recent.get_mut("path") else { continue };
        let caracteres: Vec<char> = chemin.chars().collect();
        if caracteres.len() <= prefixe.len() {
            continue;
        }
        let debut: String = caracteres[..prefixe.len()].iter().collect();
        if debut.to_lowercase().chars().ne(prefixe.iter().copied()) {
            continue;
        }
        let reste: String = caracteres[prefixe.len()..].iter().collect();
        let copie = chemins.donnees.join(&reste);
        if copie.is_file() {
            *chemin = fichiers::texte_chemin(&copie);
            change = true;
        }
    }
    if change {
        config::enregistrer(chemins, &reglages)?;
    }
    Ok(())
}

/// Copie d'un fichier ou d'un dossier entier ; la source n'est jamais modifiée.
fn copier(source: &Path, destination: &Path) -> std::io::Result<()> {
    if !source.is_dir() {
        return std::fs::copy(source, destination).map(|_| ());
    }
    std::fs::create_dir_all(destination)?;
    for entree in std::fs::read_dir(source)? {
        let entree = entree?;
        copier(&entree.path(), &destination.join(entree.file_name()))?;
    }
    Ok(())
}

/// Commande `init` : lecture seule, toutes les lectures ont un repli.
/// `version` est fournie par la caisse d'application (date injectée à la compilation).
pub fn initialiser(chemins: &Chemins, fichier_demarrage: Option<String>, version: &str) -> Resultat<Demarrage> {
    let (fonctionnement, constats) = modeles_livres();
    Ok(Demarrage {
        config: config::charger(chemins),
        recents: recents::lister(chemins),
        data_dir: fichiers::texte_chemin(&chemins.donnees),
        audits_dir: fichiers::texte_chemin(&chemins.audits),
        library: bibliotheque::charger(chemins),
        fonctionnement,
        constats,
        startup_file: fichier_demarrage,
        version: version.to_string(),
        library_update: mise_a_jour_de(chemins),
    })
}

/// `(fonctionnement, constats)` embarqués, BOM retiré ; `{ "items": [] }` si un fichier est
/// illisible.
pub fn modeles_livres() -> (Json, Json) {
    let lire = |octets: &[u8]| -> Json {
        std::str::from_utf8(octets)
            .ok()
            .map(|texte| texte.strip_prefix('\u{feff}').unwrap_or(texte))
            .and_then(|texte| serde_json::from_str(texte).ok())
            .unwrap_or_else(|| serde_json::json!({ "items": [] }))
    };
    (lire(crate::embarque::modele().fonctionnement), lire(crate::embarque::modele().constats))
}
