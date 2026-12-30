//! Erreur de la caisse : son texte est affiché tel quel par l'interface, dans le bandeau de
//! l'aperçu ou dans la notification « Export impossible : … ».

use crate::messages;

#[derive(Debug, thiserror::Error)]
pub enum Erreur {
    #[error("{}", messages::PAS_DISPONIBLE)]
    PasDisponible,
    /// Diagnostics de compilation (une ligne par diagnostic) ou message de [`crate::messages`].
    #[error("{0}")]
    Message(String),
    /// Erreur du système de fichiers, relayée avec le message du système.
    #[error("{0}")]
    Es(#[from] std::io::Error),
}

impl Erreur {
    pub fn message(texte: impl Into<String>) -> Self {
        Erreur::Message(texte.into())
    }
}

pub type Resultat<T> = Result<T, Erreur>;
