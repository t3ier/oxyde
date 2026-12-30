//! Sessions d'édition : un audit ouvert = un dossier de travail temporaire.
//!
//! Le dossier de travail ne contient plus que ce qui change : `images/`, `previews/`,
//! `charts/`, `data.json`. Le gabarit et la charte sont lus dans l'exe par le rendu ; le préchauffage et la libération du rendu sont déclenchés par la caisse
//! d'application, qui connaît les deux bibliothèques.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::Mutex;

use crate::{fichiers, messages, Chemins, Erreur, Resultat};

/// Une session ouverte.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SessionOuverte {
    /// Dossier de travail : `<%TEMP%>\oxyde-documents-sessions\<identifiant>`.
    pub dossier: PathBuf,
    /// Fichier `.audit` associé ; `None` pour une session sans fichier (autotest).
    pub fichier: Option<PathBuf>,
}

/// Table des sessions, partagée par toutes les commandes (état de l'application).
#[derive(Debug, Default)]
pub struct Sessions {
    table: Mutex<HashMap<String, SessionOuverte>>,
}

impl Sessions {
    pub fn nouvelle() -> Self {
        Self::default()
    }

    /// `createSession` : identifiant = 8 octets aléatoires en hexadécimal (16 caractères),
    /// dossier `<chemins.sessions>\<identifiant>` avec ses sous-dossiers `images` et `charts`.
    /// Renvoie l'identifiant.
    pub fn creer(&self, chemins: &Chemins, fichier: Option<&Path>) -> Resultat<String> {
        let identifiant = fichiers::hexa_aleatoire()?;
        let dossier = chemins.sessions.join(&identifiant);
        std::fs::create_dir_all(dossier.join("images"))?;
        std::fs::create_dir_all(dossier.join("charts"))?;
        self.verrou().insert(identifiant.clone(), SessionOuverte { dossier, fichier: fichier.map(Path::to_path_buf) });
        Ok(identifiant)
    }

    /// `getSession` : identifiant inconnu → [`messages::SESSION_INTROUVABLE`].
    pub fn obtenir(&self, identifiant: &str) -> Resultat<SessionOuverte> {
        self.verrou()
            .get(identifiant)
            .cloned()
            .ok_or_else(|| Erreur::message(messages::SESSION_INTROUVABLE))
    }

    /// Rattache la session à un autre fichier (`audit:saveAs`, `audit:adopt`).
    pub fn rattacher(&self, identifiant: &str, fichier: &Path) -> Resultat<()> {
        match self.verrou().get_mut(identifiant) {
            Some(session) => {
                session.fichier = Some(fichier.to_path_buf());
                Ok(())
            }
            None => Err(Erreur::message(messages::SESSION_INTROUVABLE)),
        }
    }

    /// `closeSession` : sans effet si l'identifiant est inconnu ; sinon retire la session
    /// et supprime son dossier en arrière-plan (récursif, erreurs ignorées). Renvoie le dossier
    /// pour que l'appelant libère le rendu de cette session.
    pub fn fermer(&self, identifiant: &str) -> Option<PathBuf> {
        let session = self.verrou().remove(identifiant)?;
        let dossier = session.dossier.clone();
        // plusieurs centaines de Mo d'images parfois : l'interface n'attend pas ; un
        // enregistrement encore en cours sur cette session finit d'abord
        std::thread::spawn(move || {
            let _apres_les_enregistrements = verrou_des_dossiers();
            fichiers::supprimer_au_mieux(&dossier)
        });
        Some(session.dossier)
    }

    /// Ferme toutes les sessions (`close-now`) ; renvoie leurs dossiers.
    /// Ici la suppression est faite avant de rendre la main : l'application quitte aussitôt
    /// après, et un fil d'arrière-plan serait coupé avant d'avoir fini. Un enregistrement en
    /// cours est attendu.
    pub fn fermer_toutes(&self) -> Vec<PathBuf> {
        let _apres_les_enregistrements = verrou_des_dossiers();
        let sessions: Vec<SessionOuverte> = self.verrou().drain().map(|(_, session)| session).collect();
        sessions
            .into_iter()
            .map(|session| {
                fichiers::supprimer_au_mieux(&session.dossier);
                session.dossier
            })
            .collect()
    }

    /// Une session ouverte porte ce fichier (comparaison sans tenir compte de la casse, chemins
    /// rendus absolus, comme le faisait l'ancienne version).
    pub fn fichier_ouvert(&self, fichier: &Path) -> bool {
        let cle = |p: &Path| std::path::absolute(p).unwrap_or_else(|_| p.to_path_buf()).to_string_lossy().replace('/', "\\").to_lowercase();
        let cherche = cle(fichier);
        self.verrou().values().any(|session| session.fichier.as_deref().is_some_and(|f| cle(f) == cherche))
    }

    /// Identifiants des sessions ouvertes.
    pub fn identifiants(&self) -> Vec<String> {
        self.verrou().keys().cloned().collect()
    }

    fn verrou(&self) -> std::sync::MutexGuard<'_, HashMap<String, SessionOuverte>> {
        // une panique pendant qu'un autre fil tenait le verrou ne doit pas bloquer les sessions
        self.table.lock().unwrap_or_else(|empoisonne| empoisonne.into_inner())
    }
}

/// Les commandes tournent en parallèle ; ce verrou, tenu pendant tout un enregistrement (de la
/// lecture de la session au renommage du fichier) et avant de supprimer le dossier d'une session
/// fermée, les ordonne : deux enregistrements ne se
/// croisent plus (le plus ancien ne peut plus écraser le plus récent) et une fermeture ne retire
/// plus les images d'une archive en cours de construction.
pub(crate) fn verrou_des_dossiers() -> std::sync::MutexGuard<'static, ()> {
    fichiers::verrou(&ENREGISTREMENTS)
}

/// Verrou de [`verrou_des_dossiers`].
static ENREGISTREMENTS: Mutex<()> = Mutex::new(());

/// Attend, au plus `delai`, qu'aucun enregistrement (ni suppression de dossier de session) ne
/// soit en cours : la fermeture forcée de la fenêtre ne doit pas couper l'écriture d'un audit.
/// Regarde toutes les 50 ms sans prendre la main durablement ; un verrou empoisonné (panique
/// pendant un enregistrement) compte comme libre. `false` si le délai est écoulé.
pub fn attendre_les_enregistrements(delai: std::time::Duration) -> bool {
    let fin = std::time::Instant::now() + delai;
    loop {
        match ENREGISTREMENTS.try_lock() {
            Ok(_) | Err(std::sync::TryLockError::Poisoned(_)) => return true,
            Err(std::sync::TryLockError::WouldBlock) => {}
        }
        let maintenant = std::time::Instant::now();
        if maintenant >= fin {
            return false;
        }
        std::thread::sleep((fin - maintenant).min(std::time::Duration::from_millis(50)));
    }
}

/// Suppression **synchrone** de la racine des sessions au démarrage, erreurs ignorées :
/// une suppression différée effacerait le dossier d'un audit ouvert par double-clic.
pub fn purger_racine(chemins: &Chemins) {
    fichiers::supprimer_au_mieux(&chemins.sessions);
}
