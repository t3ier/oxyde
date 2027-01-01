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

/// Défauts des anciens modèles neutres, corrigés sur place dans un gabarit déjà installé.
const CORRECTIONS: [(&str, &str); 2] = [
    // logo du client préfixé deux fois
    (r#"image("images/" + d.client.logo"#, "image(d.client.logo"),
    // image plus haute que la page : coupée en bas
    (r##"#align(center, image(i.file, width: b.at("width", default: 100) * 1%))"##, r##"#align(center, layout(t => { let l = if b.columns == 1 { b.at("width", default: 100) * 1% } else { 100% }; let p = image(i.file, width: t.width * l); if measure(p).height > 20cm { image(i.file, height: 20cm) } else { p } }))"##),
];

/// Écrit le modèle neutre s'il n'y a pas encore de modèle ; rend le dossier du modèle actif.
pub fn installer(donnees: &Path) -> io::Result<PathBuf> {
    let dossier = donnees.join("Modele");
    let ancien = donnees.join("Modele.ancien");
    if !dossier.exists() && ancien.join(REQUIS[0]).is_file() {
        // import interrompu entre les deux renommages
        std::fs::rename(&ancien, &dossier)?;
    }
    if REQUIS.iter().any(|r| !dossier.join(r).is_file()) {
        let fichiers = neutre!("modele.json", "Modeles/rapport.typ", "Modeles/constats.json", "Modeles/fonctionnement.json", "Bibliotheque/preconisations.json", "Charte/logo-groupe.png");
        for (chemin, octets) in fichiers {
            let cible = dossier.join(chemin);
            // un modèle incomplet est complété : ce qui reste du modèle importé n'est pas remplacé
            if cible.exists() {
                continue;
            }
            std::fs::create_dir_all(cible.parent().unwrap_or(&dossier))?;
            std::fs::write(cible, octets)?;
        }
    }
    let gabarit = dossier.join(REQUIS[0]);
    let texte = std::fs::read_to_string(&gabarit)?;
    let corrige = CORRECTIONS.iter().fold(texte.clone(), |t, (avant, apres)| t.replace(avant, apres));
    if corrige != texte {
        std::fs::write(&gabarit, corrige)?;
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
    if let Err(e) = std::fs::rename(&copie, &actif) {
        let _ = std::fs::rename(&ancien, &actif);
        return Err(echec(e));
    }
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

    #[test]
    fn un_modele_incomplet_est_complete_sans_etre_remplace() {
        let base = std::env::temp_dir().join(format!("oxyde-modele-incomplet-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let dossier = installer(&base).expect("modèle neutre");
        std::fs::write(dossier.join("Modeles/constats.json"), "importé").expect("constats");
        for disparu in ["Modeles/rapport.typ", "Bibliotheque/preconisations.json"] {
            std::fs::remove_file(dossier.join(disparu)).expect("suppression");
            installer(&base).expect("complété");
            assert!(dossier.join(disparu).is_file(), "{disparu}");
        }
        assert_eq!(std::fs::read(dossier.join("Modeles/constats.json")).expect("lu"), "importé".as_bytes());
        // import interrompu après la mise de côté de l'ancien modèle
        std::fs::rename(&dossier, base.join("Modele.ancien")).expect("mise de côté");
        installer(&base).expect("repris");
        assert_eq!(std::fs::read(dossier.join("Modeles/constats.json")).expect("lu"), "importé".as_bytes());
        let _ = std::fs::remove_dir_all(&base);
    }

    #[test]
    fn les_defauts_d_un_ancien_modele_neutre_sont_corriges_sur_place() {
        let base = std::env::temp_dir().join(format!("oxyde-modele-ancien-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&base);
        let gabarit = installer(&base).expect("modèle neutre").join("Modeles/rapport.typ");
        let livre = std::fs::read_to_string(&gabarit).expect("lu");
        let [_, (avant, apres)] = CORRECTIONS;
        assert!(livre.contains(apres) && !livre.contains(avant), "le modèle livré porte déjà la correction");
        std::fs::write(&gabarit, livre.replace(apres, avant)).expect("ancien");
        installer(&base).expect("corrigé");
        assert_eq!(std::fs::read_to_string(&gabarit).expect("lu"), livre);
        let _ = std::fs::remove_dir_all(&base);
    }
}
