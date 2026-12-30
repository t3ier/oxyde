//! `config.json`.
//!
//! La configuration reste un objet JSON ouvert : les champs inconnus sont conservés, rien n'est
//! validé.

use std::sync::{Mutex, MutexGuard};

use serde_json::{json, Map};

use crate::{embarque, fichiers, Chemins, Json, Resultat};

/// Version du gabarit embarqué (verrouillée avec son empreinte par un test) ; une nouvelle version
/// ne change que ce que les nouveaux champs de données demandent (champ absent = rendu d'avant).
pub const VERSION_GABARIT: u32 = 23;
/// Version de la charte et des modèles embarqués.
pub const VERSION_CHARTE: u32 = 9;
/// Version de la bibliothèque de préconisations livrée (`resources/seed/Bibliotheque/preconisations.json`).
/// Au premier lancement d'un exe dont la version dépasse celle notée dans `config.json`
/// (`preconisationsVersion`), la bibliothèque du poste est sauvegardée puis remplacée par celle
/// de l'exe ([`crate::demarrage::preparer`]). **À augmenter à chaque modification du fichier
/// livré** : l'essai `empreinte_de_la_bibliotheque_livree` le rappelle.
pub const VERSION_PRECONISATIONS: u32 = 1;
/// Clé de `config.json` où est notée la version de la bibliothèque installée sur le poste.
pub const CLE_VERSION_PRECONISATIONS: &str = "preconisationsVersion";

/// Champs que l'interface ne peut pas modifier par `config_save`.
const PROTEGES: [&str; 4] = ["recents", "templateVersion", "charteVersion", CLE_VERSION_PRECONISATIONS];

/// Version de bibliothèque notée dans la configuration ; 0 si absente ou qui n'est pas un nombre
/// (installation d'avant la livraison de la bibliothèque avec chaque exe).
pub(crate) fn version_preconisations(config: &Json) -> f64 {
    config.get(CLE_VERSION_PRECONISATIONS).and_then(Json::as_f64).unwrap_or(0.0)
}

/// `DEFAULT_CONFIG`, avec les logos de filiales en `.png`.
pub fn config_par_defaut() -> Json {
    let modele: Json = serde_json::from_slice(embarque::modele().reglages).unwrap_or_default();
    json!({
        "templateVersion": VERSION_GABARIT,
        "autosaveSeconds": 60,
        "group": modele.get("group").cloned().unwrap_or_else(|| json!({ "name": "", "address": "" })),
        "companies": modele.get("companies").cloned().unwrap_or_else(|| json!([])),
        "recents": []
    })
}

/// `loadConfig`, relu du disque à chaque appel : fusion superficielle des valeurs par
/// défaut et du fichier, `companies` par défaut si absent ou vide, `recents` = `[]` s'il n'est
/// pas un tableau, `group` fusionné, logos `.jpg`/`.jpeg` → `.png`. Ne lève jamais :
/// un fichier absent ou corrompu donne les valeurs par défaut.
pub fn charger(chemins: &Chemins) -> Json {
    let defaut = objet(config_par_defaut());
    let mut config = defaut.clone();
    // `{ ...DEFAULT_CONFIG, ...lu }` : une racine en tableau ou en texte apporte ses indices
    // (« "0": … »), comme l'existant les écrivait ; un nombre ou `null` n'apporte rien
    if let Some(lu) = fichiers::lire_json(&chemins.config) {
        etaler(&mut config, crate::js::proprietes_etalees(&lu));
    }
    if !matches!(config.get("companies"), Some(Json::Array(filiales)) if !filiales.is_empty()) {
        config.insert("companies".to_string(), defaut["companies"].clone());
    }
    if !matches!(config.get("recents"), Some(Json::Array(_))) {
        config.insert("recents".to_string(), json!([]));
    }
    let mut groupe = objet(defaut["group"].clone());
    // `{ ...DEFAULT_CONFIG.group, ...(cfg.group || {}) }`, même étalement
    if let Some(lu) = config.get("group") {
        etaler(&mut groupe, crate::js::proprietes_etalees(lu));
    }
    config.insert("group".to_string(), Json::Object(groupe));
    logos_en_png(&mut config);
    Json::Object(config)
}

/// `saveConfig` : écriture atomique, JSON indenté de 2 espaces, UTF-8 sans BOM. Un
/// `config.json` illisible en JSON est d'abord copié à côté ([`fichiers::copie_si_illisible`]).
pub fn enregistrer(chemins: &Chemins, config: &Json) -> Resultat<()> {
    if let Some(dossier) = chemins.config.parent() {
        fichiers::copie_si_illisible(&chemins.config, dossier);
    }
    fichiers::ecrire_atomique(&chemins.config, &fichiers::json_indente(config)?)
}

/// Commande `config_save` : `{ ...actuelle, ...reglages }` en protégeant `recents`,
/// `templateVersion` et `charteVersion`, que l'interface ne peut pas modifier ; renvoie la
/// configuration relue après écriture.
pub fn enregistrer_reglages(chemins: &Chemins, reglages: Json) -> Resultat<Json> {
    let _lecture_puis_ecriture = verrou();
    let actuelle = objet(charger(chemins));
    let mut nouvelle = actuelle.clone();
    etaler(&mut nouvelle, crate::js::proprietes_etalees(&reglages));
    for cle in PROTEGES {
        match actuelle.get(cle) {
            Some(valeur) => nouvelle.insert(cle.to_string(), valeur.clone()),
            // absent de la configuration actuelle : il ne peut pas être créé par l'interface
            None => nouvelle.shift_remove(cle),
        };
    }
    enregistrer(chemins, &Json::Object(nouvelle))?;
    Ok(charger(chemins))
}

/// Au lancement, comme `ensureDataDir` : `templateVersion` et `charteVersion`
/// montent aux versions embarquées. Plus aucun fichier n'est remplacé dans le dossier de
/// données ; seuls les deux nombres sont tenus à jour, pour que `config.json` reste le même,
/// octet pour octet.
pub(crate) fn marquer_versions(config: &mut Json) {
    let Json::Object(config) = config else { return };
    for (cle, version) in [("templateVersion", VERSION_GABARIT), ("charteVersion", VERSION_CHARTE)] {
        if version_notee(config.get(cle)) < f64::from(version) {
            config.insert(cle.to_string(), json!(version));
        }
    }
}

/// Verrou à tenir entre la lecture de `config.json` et sa réécriture : un enregistrement d'audit (récents) et les Réglages peuvent se
/// croiser et l'un effacerait le travail de l'autre.
pub(crate) fn verrou() -> MutexGuard<'static, ()> {
    static LECTURE_PUIS_ECRITURE: Mutex<()> = Mutex::new(());
    fichiers::verrou(&LECTURE_PUIS_ECRITURE)
}

/// `{ ...cible, ...source }` : une clé déjà présente garde sa place et prend la nouvelle valeur.
fn etaler(cible: &mut Map<String, Json>, source: Map<String, Json>) {
    for (cle, valeur) in source {
        cible.insert(cle, valeur);
    }
}

fn objet(valeur: Json) -> Map<String, Json> {
    match valeur {
        Json::Object(objet) => objet,
        _ => Map::new(),
    }
}

/// `(cfg.version || 0)` comparé à un nombre : conversion `ToNumber` de JavaScript (`NaN` ne
/// déclenche rien). Un tableau passe par son texte (`[]` → `""` → 0, `[7]` → 7).
fn version_notee(valeur: Option<&Json>) -> f64 {
    match valeur {
        None | Some(Json::Null) | Some(Json::Bool(false)) => 0.0,
        Some(Json::Bool(true)) => 1.0,
        Some(Json::Number(nombre)) => nombre.as_f64().unwrap_or(f64::NAN),
        Some(Json::String(texte)) => crate::js::texte_en_nombre(texte),
        Some(tableau @ Json::Array(_)) => crate::js::texte_en_nombre(&crate::js::texte(Some(tableau))),
        Some(Json::Object(_)) => f64::NAN,
    }
}

/// Logos de filiales `.jpg` / `.jpeg` → `.png` quand le PNG est dans la charte embarquée.
fn logos_en_png(config: &mut Map<String, Json>) {
    let Some(Json::Array(filiales)) = config.get_mut("companies") else { return };
    for filiale in filiales {
        let Json::Object(filiale) = filiale else { continue };
        // `String(c.logo || '').replace(/\.jpe?g$/i, '.png')`, retenu s'il diffère du logo
        // (en valeur ou en type) et que la charte le contient
        let logo = filiale.get("logo");
        let texte = if crate::js::vrai(logo) { crate::js::texte(logo) } else { String::new() };
        let png = nom_en_png(&texte).unwrap_or(texte);
        if logo.and_then(Json::as_str) != Some(png.as_str()) && dans_la_charte(&png) {
            filiale.insert("logo".to_string(), Json::String(png));
        }
    }
}

/// `fs.existsSync(<données>\Charte\<nom>)` sur la charte embarquée : le nom vide désigne le
/// dossier lui-même (d'où le `"logo": ""` qu'écrivait l'existant pour une filiale sans logo),
/// puis ses deux sous-dossiers et ses fichiers, sans tenir compte de la casse comme Windows.
fn dans_la_charte(nom: &str) -> bool {
    let nom = nom.replace('\\', "/");
    nom.is_empty() || ["apercu", "polices"].iter().chain(embarque::modele().charte.iter().map(|(fichier, _)| fichier)).any(|present| present.eq_ignore_ascii_case(&nom))
}

/// `logo.replace(/\.jpe?g$/i, '.png')`, ou `None` si le nom ne finit pas ainsi.
fn nom_en_png(logo: &str) -> Option<String> {
    let minuscules = logo.to_ascii_lowercase();
    let extension = [".jpeg", ".jpg"].into_iter().find(|extension| minuscules.ends_with(extension))?;
    Some(format!("{}.png", &logo[..logo.len() - extension.len()]))
}
