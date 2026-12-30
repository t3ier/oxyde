//! Messages d'erreur affichés tels quels par l'interface : à reproduire mot pour mot.

/// Fonction non disponible.
pub const PAS_DISPONIBLE: &str = "Fonction pas encore disponible dans cette version.";

/// `main.cjs:269`
pub const SESSION_INTROUVABLE: &str = "Session introuvable. Rouvrez le fichier.";
/// `main.cjs:309`
pub const AUDIT_INVALIDE: &str = "Ce fichier n'est pas un document valide (audit.json manquant).";
/// `main.cjs:613` — suivi du chemin.
pub const FICHIER_INTROUVABLE: &str = "Fichier introuvable : ";
/// `main.cjs:619`
pub const AUCUN_EMPLACEMENT: &str = "Aucun emplacement d'enregistrement.";
/// `audit:new` de `main.cjs` : destination choisie = fichier d'un audit ouvert (audit rapide
/// en cours de conversion, par exemple), qui serait écrasé.
pub const FICHIER_OUVERT: &str = "Ce fichier est ouvert dans Documents techniques : choisissez un autre nom.";
/// `main.cjs:646`
pub const FORMAT_IMAGE: &str = "Format d'image non pris en charge (PNG, JPG, SVG, GIF).";
/// 0.31 : photo HEIC / HEIF que WIC ne sait pas lire (extension HEIF de Windows absente,
/// fichier abîmé) ; rien n'est importé de cette photo.
pub const HEIC_ILLISIBLE: &str =
    "Photo HEIC illisible : installez « Extensions d'images HEIF » depuis le Microsoft Store, ou convertissez la photo en JPEG.";
/// `main.cjs:573`
pub const BIBLIOTHEQUE_INVALIDE: &str =
    "Ce fichier ne contient pas de modèles de préconisations (il doit venir du bouton « Exporter »).";

// --- Messages sans équivalent français dans l'existant

/// L'existant laissait sortir l'erreur du moteur (« Cannot read properties of undefined ») quand
/// l'audit reçu n'avait pas de rubrique `meta` ; l'interface en envoie toujours une.
pub const AUDIT_SANS_META: &str = "Audit incomplet : la rubrique « meta » manque.";
/// Reprise des données de la version précédente — suivi du dossier et de l'erreur du système.
pub const REPRISE_IMPOSSIBLE: &str = "Reprise des données de l'ancienne version impossible depuis ";
