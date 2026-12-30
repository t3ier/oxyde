//! Le modèle actif vit dans `<données>\Modele`. Au premier lancement c'est le modèle neutre
//! livré avec l'application ; « Importer un modèle » le remplace.

use std::io;
use std::path::{Path, PathBuf};

macro_rules! neutre {
    ($($chemin:literal),+) => {
        [$(($chemin, include_bytes!(concat!("../../modele-neutre/", $chemin)) as &[u8])),+]
    };
}

/// Fichiers qu'un dossier doit contenir pour être un modèle.
const REQUIS: [&str; 4] = ["Modeles/rapport.typ", "Modeles/constats.json", "Modeles/fonctionnement.json", "Bibliotheque/preconisations.json"];

/// Écrit le modèle neutre s'il n'y a pas encore de modèle ; rend le dossier du modèle actif.
pub fn installer(donnees: &Path) -> io::Result<PathBuf> {
    let dossier = donnees.join("Modele");
    if !dossier.join(REQUIS[0]).is_file() {
        let fichiers = neutre!("modele.json", "Modeles/rapport.typ", "Modeles/constats.json", "Modeles/fonctionnement.json", "Bibliotheque/preconisations.json", "Charte/logo-groupe.png");
        for (chemin, octets) in fichiers {
            let cible = dossier.join(chemin);
            std::fs::create_dir_all(cible.parent().unwrap_or(&dossier))?;
            std::fs::write(cible, octets)?;
        }
    }
    // le modèle neutre d'avant préfixait deux fois le logo du client : corrigé sur place
    let gabarit = dossier.join(REQUIS[0]);
    let texte = std::fs::read_to_string(&gabarit)?;
    if texte.contains(r#"image("images/" + d.client.logo"#) {
        std::fs::write(&gabarit, texte.replace(r#"image("images/" + d.client.logo"#, "image(d.client.logo"))?;
    }
    Ok(dossier)
}

/// Remplace le modèle actif par une copie de `source`. Les réglages et la bibliothèque, qui en
/// viennent, sont mis de côté pour être relus du nouveau modèle au prochain démarrage.
pub fn importer(donnees: &Path, source: &Path) -> Result<(), String> {
    if let Some(manquant) = REQUIS.iter().find(|r| !source.join(r).is_file()) {
        return Err(format!("Ce dossier n'est pas un modèle : {manquant} manque."));
    }
    let copie = donnees.join("Modele.nouveau");
    let _ = std::fs::remove_dir_all(&copie);
    copier(source, &copie).map_err(|e| format!("Le modèle n'a pas pu être copié : {e}"))?;
    let actif = donnees.join("Modele");
    let ancien = donnees.join("Modele.ancien");
    let _ = std::fs::remove_dir_all(&ancien);
    let echec = |e: io::Error| format!("Le modèle n'a pas pu être remplacé : {e}");
    if actif.exists() {
        std::fs::rename(&actif, &ancien).map_err(echec)?;
    }
    std::fs::rename(&copie, &actif).map_err(echec)?;
    for (fichier, garde) in [("config.json", "config.avant-modele.json"), ("Bibliotheque/preconisations.json", "Bibliotheque/preconisations.avant-modele.json")] {
        if donnees.join(fichier).is_file() {
            std::fs::rename(donnees.join(fichier), libre(donnees, garde)).map_err(echec)?;
        }
    }
    Ok(())
}

/// `nom`, ou `nom-2`, `nom-3`… : une copie de côté n'en écrase jamais une autre.
fn libre(donnees: &Path, nom: &str) -> PathBuf {
    let base = nom.trim_end_matches(".json");
    let mut garde = donnees.join(nom);
    let mut n = 1;
    while garde.exists() {
        n += 1;
        garde = donnees.join(format!("{base}-{n}.json"));
    }
    garde
}

fn copier(source: &Path, cible: &Path) -> io::Result<()> {
    std::fs::create_dir_all(cible)?;
    for entree in std::fs::read_dir(source)? {
        let entree = entree?;
        let destination = cible.join(entree.file_name());
        if entree.file_type()?.is_dir() {
            copier(&entree.path(), &destination)?;
        } else {
            std::fs::copy(entree.path(), destination)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod essais {
    use super::*;

    #[test]
    fn importer_remplace_le_modele_et_met_les_reglages_de_cote() {
        let base = std::env::temp_dir().join(format!("oxyde-modele-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let (donnees, source) = (base.join("donnees"), base.join("source"));
        installer(&donnees).expect("modèle neutre");
        std::fs::write(donnees.join("config.json"), "{}").expect("réglages");
        assert!(importer(&donnees, &base.join("vide")).is_err());
        installer(&source).expect("source");
        let source = source.join("Modele");
        std::fs::write(source.join("Modeles/rapport.typ"), "autre").expect("gabarit");
        importer(&donnees, &source).expect("import");
        assert_eq!(std::fs::read(donnees.join("Modele/Modeles/rapport.typ")).expect("lu"), b"autre");
        assert!(!donnees.join("config.json").exists() && donnees.join("config.avant-modele.json").is_file());
        let _ = std::fs::remove_dir_all(&base);
    }
}
