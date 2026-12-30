//! Erreur de la caisse : son texte est ce que l'interface affiche, tel quel.

use crate::messages;

#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    /// Corps provisoire d'un lot qui n'est pas encore écrit.
    #[error("{}", messages::PAS_DISPONIBLE)]
    PasDisponible,
    /// Message français destiné à l'utilisateur (voir [`crate::messages`]).
    #[error("{0}")]
    Message(String),
    /// Erreur du système de fichiers, relayée avec le message du système (comme l'existant).
    #[error("{0}")]
    Es(#[from] std::io::Error),
}

impl Erreur {
    pub fn message(texte: impl Into<String>) -> Self {
        Erreur::Message(texte.into())
    }
}

pub type Resultat<T> = Result<T, Erreur>;
