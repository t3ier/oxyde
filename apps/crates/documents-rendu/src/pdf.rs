//! Écriture du PDF exporté. La compilation elle-même passe par
//! le fil du moteur ([`crate::Moteur::pdf`]).

use std::path::Path;

use typst::diag::SourceResult;
use typst::foundations::Datetime;
use typst::layout::PagedDocument;
use typst_pdf::{PdfOptions, Timestamp};

use crate::{messages, Erreur, Resultat};

/// `compiler.pdf(doc)` : options par défaut du moteur (PDF 1.7 balisé, aucune
/// norme imposée), avec la date de création — l'heure du poste, exprimée en UTC — que le moteur
/// d'origine inscrivait lui aussi (`/CreationDate (D:…Z)`).
pub(crate) fn exporter(document: &PagedDocument) -> SourceResult<Vec<u8>> {
    typst_pdf::pdf(document, &PdfOptions { timestamp: maintenant_utc(), ..PdfOptions::default() })
}

fn maintenant_utc() -> Option<Timestamp> {
    use chrono::{Datelike, Timelike};
    let utc = chrono::Utc::now();
    let octet = |valeur: u32| u8::try_from(valeur).ok();
    Datetime::from_ymd_hms(utc.year(), octet(utc.month())?, octet(utc.day())?, octet(utc.hour())?, octet(utc.minute())?, octet(utc.second())?).map(Timestamp::new_utc)
}

/// Écriture directe du PDF. Fichier verrouillé par un lecteur — `ERROR_SHARING_VIOLATION` (32),
/// `ERROR_LOCK_VIOLATION` (33) ou accès refusé — → [`crate::messages::PDF_OUVERT`] ; toute
/// autre erreur d'écriture est relayée avec le message du système.
pub fn ecrire(fichier: &Path, octets: &[u8]) -> Resultat<()> {
    std::fs::write(fichier, octets).map_err(|erreur| {
        // codes que node rendait sous les noms EBUSY et EPERM (`main.cjs:675`)
        if matches!(erreur.raw_os_error(), Some(32 | 33 | 5)) || erreur.kind() == std::io::ErrorKind::PermissionDenied {
            Erreur::message(messages::PDF_OUVERT)
        } else {
            Erreur::Es(erreur)
        }
    })
}
