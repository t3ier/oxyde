//! Polices du rapport : Manrope embarquée, polices de Windows,
//! polices livrées avec Typst (`typst-assets`, pour le texte de code). Recensées une seule fois
//! par processus et partagées entre les sessions.
//!
//! **Mesuré** : le moteur d'origine (typst.ts) ne s'en tient pas
//! à la liste restreinte de `render.cjs` — il ajoute toutes les polices du système (Calibri,
//! Segoe UI Emoji, SimSun, Nirmala UI…, relevées dans ses PDF). Le repli d'un caractère absent de
//! Segoe UI et d'Arial (coche `✓` du texte, émoji, idéogrammes, thaï, dévanagari…) se fait donc
//! parmi elles. Pour un rendu identique, le catalogue est construit dans le même ordre que lui :
//! fichiers demandés par `render.cjs`, polices de marque, polices du système (même parcours, par
//! `fontdb`), polices de Typst. Seuls les fichiers réellement utilisés sont lus en entier, à la
//! première utilisation ; le recensement ne lit que les tables utiles (fichiers projetés en
//! mémoire par `fontdb`).

use std::path::{Path, PathBuf};
use std::sync::{Arc, OnceLock};

use typst::foundations::Bytes;
use typst::text::{Font, FontBook, FontInfo};
use typst::utils::LazyHash;

/// Fichiers de `%WINDIR%\Fonts` nommés par l'existant, dans cet ordre.
/// Segoe UI, Arial et Consolas appartiennent à Windows : ils ne sont jamais embarqués.
pub const FICHIERS_WINDOWS: [&str; 10] = [
    "segoeui.ttf", "segoeuib.ttf", "segoeuii.ttf", "segoeuiz.ttf", "seguisb.ttf",
    "arial.ttf", "arialbd.ttf", "ariali.ttf", "arialbi.ttf", "consola.ttf",
];
/// Pictogrammes des encadrés (`✓`, `→`) : ajouté s'il est présent.
pub const FICHIER_SYMBOLES: &str = "seguisym.ttf";

/// Polices livrées avec Typst que l'exe embarque (copiées de `typst-assets` 0.14.2, licences
/// dans `polices/`) : DejaVu Sans Mono (texte de code). New Computer Modern et NewCMMath
/// (formules) puis Libertinus Serif (1,9 Mo) ne sont pas reprises : le gabarit
/// n'a pas de formule et les caractères rares sont dessinés par les polices de Windows.
/// **Ordre exact de `typst_assets::fonts()`** : il départage les replis.
pub const POLICES_TYPST: [&[u8]; 4] = [
    include_bytes!("../polices/DejaVuSansMono-Bold.ttf"),
    include_bytes!("../polices/DejaVuSansMono-BoldOblique.ttf"),
    include_bytes!("../polices/DejaVuSansMono-Oblique.ttf"),
    include_bytes!("../polices/DejaVuSansMono.ttf"),
];

/// Dossier des polices de Windows : `%WINDIR%\Fonts`, `C:\Windows\Fonts` à défaut.
pub fn dossier_windows() -> PathBuf {
    PathBuf::from(std::env::var_os("WINDIR").unwrap_or_else(|| "C:\\Windows".into())).join("Fonts")
}

/// Fichiers nommés par l'existant : ceux de [`FICHIERS_WINDOWS`] qui existent ; si
/// aucun n'existe mais que le dossier existe, tous les fichiers du dossier ; puis
/// [`FICHIER_SYMBOLES`] s'il existe. Ils passent en tête du catalogue ; les autres polices du
/// système suivent (voir l'en-tête du module).
pub fn fichiers_systeme() -> Vec<PathBuf> {
    fichiers_dans(&dossier_windows())
}

/// Même règle pour un dossier donné (les essais n'ont pas à dépendre de `%WINDIR%`).
pub(crate) fn fichiers_dans(dossier: &Path) -> Vec<PathBuf> {
    let mut fichiers: Vec<PathBuf> = FICHIERS_WINDOWS.iter().map(|nom| dossier.join(nom)).filter(|f| f.is_file()).collect();
    if fichiers.is_empty() && dossier.is_dir() {
        fichiers = polices_du_dossier(dossier);
    }
    let symboles = dossier.join(FICHIER_SYMBOLES);
    if symboles.is_file() {
        fichiers.push(symboles);
    }
    fichiers
}

/// Fichiers de polices d'un dossier et de ses sous-dossiers, par ordre de nom (repli rare :
/// aucun des fichiers attendus n'existe).
fn polices_du_dossier(dossier: &Path) -> Vec<PathBuf> {
    let mut fichiers = Vec::new();
    let mut a_parcourir = vec![dossier.to_path_buf()];
    while let Some(courant) = a_parcourir.pop() {
        let Ok(entrees) = std::fs::read_dir(&courant) else { continue };
        for chemin in entrees.flatten().map(|e| e.path()) {
            if chemin.is_dir() {
                a_parcourir.push(chemin);
            } else if est_une_police(&chemin) {
                fichiers.push(chemin);
            }
        }
    }
    fichiers.sort();
    fichiers
}

/// Extensions retenues par `fontdb` (et donc par le moteur d'origine).
fn est_une_police(chemin: &Path) -> bool {
    chemin.extension().and_then(|e| e.to_str()).is_some_and(|e| ["ttf", "otf", "ttc", "otc"].iter().any(|x| e.eq_ignore_ascii_case(x)))
}

/// Police d'un fichier du poste : lue en entier à sa première utilisation seulement.
struct SurDisque {
    chemin: PathBuf,
    index: u32,
    police: OnceLock<Option<Font>>,
}

impl SurDisque {
    fn police(&self) -> Option<Font> {
        // un fichier devenu illisible depuis le recensement : la police manque, sans panique
        self.police.get_or_init(|| std::fs::read(&self.chemin).ok().and_then(|octets| Font::new(Bytes::new(octets), self.index))).clone()
    }
}

/// Une entrée du catalogue : police en mémoire (exe) ou sur le disque.
#[derive(Clone)]
enum Emplacement {
    Memoire(Font),
    Disque(Arc<SurDisque>),
}

/// Polices vues par le compilateur : catalogue et emplacements, dans le même ordre.
pub(crate) struct Polices {
    pub(crate) catalogue: LazyHash<FontBook>,
    emplacements: Vec<Emplacement>,
}

impl std::fmt::Debug for Polices {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Polices({})", self.emplacements.len())
    }
}

impl Polices {
    /// Police d'indice donné (celui du catalogue), chargée au besoin.
    pub(crate) fn police(&self, index: usize) -> Option<Font> {
        match self.emplacements.get(index)? {
            Emplacement::Memoire(police) => Some(police.clone()),
            Emplacement::Disque(fichier) => fichier.police(),
        }
    }

}

type Recensees = Vec<(FontInfo, Arc<SurDisque>)>;

/// Polices du poste, recensées une fois par processus : celles que nomme `render.cjs`, puis
/// toutes celles du système (`fontdb::Database::load_system_fonts` : `%SYSTEMROOT%\Fonts` et
/// les dossiers de polices de l'utilisateur).
struct Poste {
    demandees: Recensees,
    systeme: Recensees,
}

fn poste() -> &'static Poste {
    static POSTE: OnceLock<Poste> = OnceLock::new();
    POSTE.get_or_init(|| {
        let dossier = dossier_windows();
        let demandees = recenser(|base| {
            // `fontPaths` de `render.cjs` : les fichiers de la liste, ou le dossier entier à défaut
            let fichiers: Vec<PathBuf> = FICHIERS_WINDOWS.iter().map(|nom| dossier.join(nom)).filter(|f| f.is_file()).collect();
            if fichiers.is_empty() && dossier.is_dir() {
                base.load_fonts_dir(&dossier);
            }
            for fichier in fichiers.iter().chain(Some(&dossier.join(FICHIER_SYMBOLES)).filter(|f| f.is_file())) {
                // un fichier illisible est ignoré, comme une police absente
                let _ = base.load_font_file(fichier);
            }
        });
        let systeme = recenser(fontdb::Database::load_system_fonts);
        Poste { demandees, systeme }
    })
}

/// Recense les faces chargées par `charger` : description Typst de chacune (tables lues dans le
/// fichier projeté en mémoire), sur quelques fils — plusieurs centaines de fichiers.
fn recenser(charger: impl FnOnce(&mut fontdb::Database)) -> Recensees {
    let mut base = fontdb::Database::new();
    charger(&mut base);
    let faces: Vec<(fontdb::ID, PathBuf, u32)> = base
        .faces()
        .filter_map(|face| match &face.source {
            fontdb::Source::File(chemin) | fontdb::Source::SharedFile(chemin, _) => Some((face.id, chemin.clone(), face.index)),
            fontdb::Source::Binary(_) => None,
        })
        .collect();
    let fils = std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(1, 8);
    let part = faces.len().div_ceil(fils).max(1);
    let base = &base;
    let infos: Vec<Option<FontInfo>> = std::thread::scope(|portee| {
        let lots: Vec<_> = faces.chunks(part).map(|lot| portee.spawn(move || lot.iter().map(|(id, _, _)| base.with_face_data(*id, FontInfo::new).flatten()).collect::<Vec<_>>())).collect();
        // une panique de l'analyse d'un fichier abîmé ne coûte que son lot
        lots.into_iter().flat_map(|lot| lot.join().unwrap_or_default()).collect()
    });
    faces
        .into_iter()
        .zip(infos)
        .filter_map(|((_, chemin, index), info)| Some((info?, Arc::new(SurDisque { chemin, index, police: OnceLock::new() }))))
        .collect()
}

/// Catalogue complet, dans l'ordre du moteur d'origine : fichiers nommés par `render.cjs`,
/// polices de marque (`charte/polices`), polices du système, polices de Typst embarquées
/// ([`POLICES_TYPST`] : DejaVu Sans Mono pour le texte de code).
pub(crate) fn charger(embarquees: &[&'static [u8]]) -> Polices {
    let poste = poste();
    let mut entrees: Vec<(FontInfo, Emplacement)> = Vec::new();
    let disque = |recensees: &Recensees| recensees.iter().map(|(info, fichier)| (info.clone(), Emplacement::Disque(Arc::clone(fichier)))).collect::<Vec<_>>();
    let memoire = |octets: &'static [u8]| Font::iter(Bytes::new(octets)).map(|police| (police.info().clone(), Emplacement::Memoire(police))).collect::<Vec<_>>();
    entrees.extend(disque(&poste.demandees));
    entrees.extend(embarquees.iter().flat_map(|octets| memoire(octets)));
    entrees.extend(disque(&poste.systeme));
    entrees.extend(POLICES_TYPST.into_iter().flat_map(memoire));
    let (infos, emplacements): (Vec<FontInfo>, Vec<Emplacement>) = entrees.into_iter().unzip();
    Polices { catalogue: LazyHash::new(FontBook::from_infos(infos)), emplacements }
}
