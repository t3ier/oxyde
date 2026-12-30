//! Messages d'erreur du rendu, à reproduire mot pour mot.

/// Fonction non disponible.
pub const PAS_DISPONIBLE: &str = "Fonction pas encore disponible dans cette version.";

/// `render.cjs:81` — échec sans diagnostic.
pub const ERREUR_INCONNUE: &str = "Erreur de compilation inconnue";
/// `main.cjs:78` — le fil de rendu s'est arrêté (panique capturée).
pub const FIL_ARRETE: &str = "Le fil de compilation s'est arrêté.";
/// `main.cjs:675` — écriture refusée parce que le PDF est ouvert ailleurs.
pub const PDF_OUVERT: &str = "Le PDF est ouvert dans un autre programme. Fermez-le puis relancez l'export.";
