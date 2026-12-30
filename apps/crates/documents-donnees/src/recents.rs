//! Audits récents, rangés dans `config.json > recents`.

use std::path::Path;
use std::time::UNIX_EPOCH;

use serde::{Deserialize, Serialize};
use serde_json::json;

use crate::{config, fichiers, js, Chemins, Json, Resultat};

/// Nombre d'entrées gardées.
pub const MAXIMUM: usize = 20;

/// Forme enregistrée dans `config.json`.
#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "camelCase")]
pub struct RecentBrut {
    /// Chemin absolu du fichier `.audit`.
    pub path: String,
    pub client: String,
    pub title: String,
    /// ISO 8601 UTC avec millisecondes.
    pub opened_at: String,
}

/// Forme renvoyée à l'interface (`Recent`) : `{ ...entrée, exists,
/// modifiedAt }` (`main.cjs:249`). L'entrée de `config.json` est rendue telle quelle, dans
/// l'ordre de ses champs, champs inconnus et valeurs d'un autre type compris ; `exists` et
/// `modifiedAt` sont ajoutés à la fin, ou remplacent sur place un champ du même nom.
#[derive(Debug, Clone, PartialEq)]
pub struct Recent {
    /// Champs de l'entrée (`path`, `client`, `title`, `openedAt` d'ordinaire).
    pub entree: serde_json::Map<String, Json>,
    /// Le fichier existe encore ; un récent introuvable reste listé.
    pub exists: bool,
    /// Date de modification du fichier (ISO), `null` s'il est introuvable.
    pub modified_at: Option<String>,
}

impl Recent {
    /// Chemin du fichier `.audit`, vide s'il n'est pas un texte.
    pub fn path(&self) -> &str {
        self.texte("path")
    }

    pub fn client(&self) -> &str {
        self.texte("client")
    }

    pub fn title(&self) -> &str {
        self.texte("title")
    }

    pub fn opened_at(&self) -> &str {
        self.texte("openedAt")
    }

    fn texte(&self, nom: &str) -> &str {
        self.entree.get(nom).and_then(Json::as_str).unwrap_or_default()
    }
}

impl Serialize for Recent {
    fn serialize<S: serde::Serializer>(&self, serialiseur: S) -> Result<S::Ok, S::Error> {
        // l'ordre des clés est gardé (preserve_order) : un champ existant garde sa place
        let mut objet = self.entree.clone();
        objet.insert("exists".to_string(), Json::Bool(self.exists));
        objet.insert("modifiedAt".to_string(), self.modified_at.clone().map_or(Json::Null, Json::String));
        objet.serialize(serialiseur)
    }
}

/// Champs que l'étalement `{ ...r }` de JavaScript tire d'une entrée : ceux d'un objet, les
/// éléments d'un tableau ou les caractères (UTF-16) d'un texte par indice, rien sinon.
fn champs_etales(entree: &Json) -> serde_json::Map<String, Json> {
    js::proprietes_etalees(entree)
}

/// `listRecents` — commande `recents_list`. Ne lève jamais.
pub fn lister(chemins: &Chemins) -> Vec<Recent> {
    let config = config::charger(chemins);
    let Some(Json::Array(recents)) = config.get("recents") else { return Vec::new() };
    recents
        .iter()
        .map(|recent| {
            // `fs.statSync(r.path)` : un chemin qui n'est pas un texte lève, donc introuvable
            let (exists, modified_at) = match recent.get("path").and_then(Json::as_str) {
                Some(chemin) => etat_du_fichier(Path::new(chemin)),
                None => (false, None),
            };
            Recent { entree: champs_etales(recent), exists, modified_at }
        })
        .collect()
}

/// Commande `recents_remove` : retire les entrées dont le chemin est **exactement**
/// `fichier` (sensible à la casse, contrairement à [`toucher`]), enregistre, renvoie la liste.
/// Ne supprime jamais le fichier.
pub fn retirer(chemins: &Chemins, fichier: &str) -> Resultat<Vec<Recent>> {
    {
        let _lecture_puis_ecriture = config::verrou();
        let mut config = config::charger(chemins);
        if let Some(Json::Array(recents)) = config.get_mut("recents") {
            recents.retain(|recent| recent.get("path").and_then(Json::as_str) != Some(fichier));
        }
        config::enregistrer(chemins, &config)?;
    }
    Ok(lister(chemins))
}

/// `touchRecent` : place en tête `{ path, client: audit.meta.clientName || '',
/// title: audit.meta.title || '', openedAt: maintenant }`, retire les autres entrées de même
/// chemin **sans tenir compte de la casse**, garde [`MAXIMUM`] entrées, enregistre.
/// Appelée à chaque création, ouverture, reprise et enregistrement.
pub fn toucher(chemins: &Chemins, fichier: &Path, audit: &Json) -> Resultat<()> {
    let _lecture_puis_ecriture = config::verrou();
    let mut config = config::charger(chemins);
    let chemin = fichiers::texte_chemin(fichier);
    let minuscules = chemin.to_lowercase();
    let meta = audit.get("meta");
    // `x || ''` : une valeur vraie est gardée telle quelle, même si ce n'est pas un texte
    let ou_vide = |nom: &str| {
        let valeur = meta.and_then(|meta| meta.get(nom));
        if js::vrai(valeur) { valeur.cloned().unwrap_or_default() } else { json!("") }
    };
    let mut recents = vec![json!({ "path": chemin, "client": ou_vide("clientName"), "title": ou_vide("title"), "openedAt": fichiers::maintenant_iso() })];
    if let Some(Json::Array(anciens)) = config.get("recents") {
        let autres = anciens.iter().filter(|recent| recent.get("path").and_then(Json::as_str).map(str::to_lowercase).as_deref() != Some(&minuscules));
        recents.extend(autres.take(MAXIMUM - 1).cloned());
    }
    if let Json::Object(config) = &mut config {
        config.insert("recents".to_string(), Json::Array(recents));
    }
    config::enregistrer(chemins, &config)
}

/// `(exists, modifiedAt)` d'un récent : `fs.statSync(path).mtime.toISOString()`, ou
/// `(false, null)` si le fichier est introuvable.
fn etat_du_fichier(fichier: &Path) -> (bool, Option<String>) {
    match std::fs::metadata(fichier) {
        Ok(metadonnees) => (true, metadonnees.modified().ok().and_then(date_de_node)),
        Err(_) => (false, None),
    }
}

/// Date d'un fichier comme Node la donne : `new Date(Math.round(sec * 1000 + nsec / 1e6))`.
/// Le calcul est refait en double, comme lui : à 100 ns de précision l'arrondi à la
/// milliseconde n'est pas toujours celui du calcul exact.
fn date_de_node(instant: std::time::SystemTime) -> Option<String> {
    let (secondes, nanosecondes) = match instant.duration_since(UNIX_EPOCH) {
        Ok(depuis) => (depuis.as_secs() as f64, f64::from(depuis.subsec_nanos())),
        // avant 1970 : secondes négatives, nanosecondes toujours positives
        Err(avant) => {
            let avant = avant.duration();
            match avant.subsec_nanos() {
                0 => (-(avant.as_secs() as f64), 0.0),
                nanos => (-(avant.as_secs() as f64) - 1.0, f64::from(1_000_000_000 - nanos)),
            }
        }
    };
    let millisecondes = (secondes * 1000.0 + nanosecondes / 1e6 + 0.5).floor();
    chrono::DateTime::from_timestamp_millis(millisecondes as i64).map(fichiers::iso)
}
