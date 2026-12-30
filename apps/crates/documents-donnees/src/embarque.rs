//! Le modèle : gabarit, charte graphique, constats et bibliothèque d'un dossier importable.
//! Rien d'un modèle n'est compilé dans le programme : il est lu au démarrage, une seule fois.
//!
//! ```text
//! <modèle>\modele.json                        coordonnées du groupe et des sociétés
//! <modèle>\Modeles\rapport.typ, constats.json, fonctionnement.json
//! <modèle>\Bibliotheque\preconisations.json
//! <modèle>\Charte\…                           images, et polices\*.ttf
//! ```

use std::io;
use std::path::Path;
use std::sync::OnceLock;

/// Contenu d'un modèle. Gardé en mémoire jusqu'à la fin du programme : le moteur de rendu
/// emprunte ces octets sans les copier.
#[derive(Default)]
pub struct Modele {
    /// Gabarit Typst du document, vu par le compilateur sous le nom `main.typ`.
    pub gabarit: &'static [u8],
    pub constats: &'static [u8],
    pub fonctionnement: &'static [u8],
    pub bibliotheque: &'static [u8],
    /// `modele.json` : `{ "group": …, "companies": [...] }`.
    pub reglages: &'static [u8],
    /// Chemin relatif au dossier `Charte` (séparateur `/`) et contenu.
    pub charte: &'static [(&'static str, &'static [u8])],
    pub polices: &'static [&'static [u8]],
}

static MODELE: OnceLock<Modele> = OnceLock::new();

/// Lit le modèle du dossier. Sans effet si un modèle est déjà chargé.
pub fn charger(dossier: &Path) -> io::Result<()> {
    let lire = |chemin: &str| std::fs::read(dossier.join(chemin)).map(|o| &*o.leak());
    let mut charte = Vec::new();
    // un modèle sans charte graphique reste utilisable
    if dossier.join("Charte").is_dir() {
        ajouter(&dossier.join("Charte"), "", &mut charte)?;
    }
    charte.sort_by_key(|(nom, _)| *nom);
    let polices: Vec<&'static [u8]> = charte.iter().filter(|(nom, _)| nom.starts_with("polices/")).map(|(_, o)| *o).collect();
    let modele = Modele {
        gabarit: lire("Modeles/rapport.typ")?,
        constats: lire("Modeles/constats.json")?,
        fonctionnement: lire("Modeles/fonctionnement.json")?,
        bibliotheque: lire("Bibliotheque/preconisations.json")?,
        reglages: lire("modele.json").unwrap_or(b"{}"),
        charte: charte.leak(),
        polices: polices.leak(),
    };
    let _ = MODELE.set(modele);
    Ok(())
}

fn ajouter(dossier: &Path, prefixe: &str, charte: &mut Vec<(&'static str, &'static [u8])>) -> io::Result<()> {
    for entree in std::fs::read_dir(dossier)? {
        let entree = entree?;
        let nom = format!("{prefixe}{}", entree.file_name().to_string_lossy());
        if entree.file_type()?.is_dir() {
            ajouter(&entree.path(), &format!("{nom}/"), charte)?;
        } else {
            charte.push((nom.leak(), std::fs::read(entree.path())?.leak()));
        }
    }
    Ok(())
}

/// Le modèle chargé ; vide tant que [`charger`] n'a pas réussi.
pub fn modele() -> &'static Modele {
    MODELE.get_or_init(Modele::default)
}

/// Fichier de la charte par son chemin relatif (`logo.png`, `apercu/fond-interieur.jpg`).
pub fn charte(chemin: &str) -> Option<&'static [u8]> {
    modele().charte.iter().find(|(nom, _)| *nom == chemin).map(|(_, octets)| *octets)
}
