//! Préparation propre à l'aperçu : photos remplacées par des copies réduites.
//! L'export PDF utilise toujours les originaux.
//!
//! Cache local : chaque copie réduite est aussi déposée dans un dossier du poste
//! (`<dossier de données>\Cache\vignettes`, remis par l'application), sous l'empreinte du
//! **contenu** de l'original. Rouvrir un audit (nouveau dossier de session, `previews/` vide)
//! reprend alors les copies au lieu de redécoder les photos. Toute erreur du cache retombe sur
//! le calcul ; rien n'est écrit à côté de l'exe ni dans le `.audit`.

use std::io::Cursor;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, AtomicUsize, Ordering};
use std::time::{Duration, SystemTime};

use image::codecs::jpeg::JpegEncoder;
use image::metadata::Orientation;
use image::{DynamicImage, ImageDecoder, ImageFormat, ImageReader};
use typst::utils::hash128;

use crate::monde::nom_de_base;
use crate::{Charge, Json};

/// Largeur des copies réduites, en pixels.
pub const LARGEUR_MAXIMALE: u32 = 900;
/// En dessous de cette taille (octets), une image de largeur ≤ 900 px sert telle quelle.
pub const TAILLE_SANS_REDUCTION: u64 = 150_000;
/// Qualité JPEG des copies réduites.
pub const QUALITE_JPEG: u8 = 72;
/// Préfixe des entrées du cache : à changer si la façon de réduire change (largeur, qualité,
/// filtre), pour que les anciennes copies ne soient plus reprises (la purge les retire ensuite).
const VERSION_CACHE: &str = "v1";
/// Une entrée du cache qui n'a pas servi depuis ce temps est supprimée par la purge.
pub const CACHE_DUREE: Duration = Duration::from_secs(60 * 24 * 3600);
/// Au-delà de ce total, la purge supprime les entrées les moins récemment utilisées.
pub const CACHE_PLAFOND: u64 = 200 * 1024 * 1024;

/// `previewPayload` : copie de la charge avec `data.preview = true` (le gabarit
/// prend alors le fond intérieur allégé) et, pour chaque bloc `type == "images"` de chaque
/// chapitre, `items[*].file` remplacé par [`vignette`]. Les graphiques sont transmis tels
/// quels ; le logo du client et la charte ne sont pas réduits. L'objet reçu n'est pas modifié.
pub fn charge_apercu(dossier: &Path, charge: &Charge) -> Charge {
    charge_apercu_avec_cache(dossier, charge, None)
}

/// [`charge_apercu`] avec le cache local des copies réduites (`cache` : dossier du cache, créé
/// au besoin ; `None` : pas de cache). Le premier usage dans le processus lance la purge du
/// cache en arrière-plan ([`purger_cache`]).
pub fn charge_apercu_avec_cache(dossier: &Path, charge: &Charge, cache: Option<&Path>) -> Charge {
    let mut apercu = charge.clone();
    let Some(donnees) = apercu.data.as_object_mut() else { return apercu };
    donnees.insert("preview".to_string(), Json::Bool(true));
    let mut distincts: Vec<String> = fichiers_des_photos(donnees).map(|f| f.clone()).collect();
    distincts.sort();
    distincts.dedup();
    if let Some(cache) = cache.filter(|_| !distincts.is_empty()) {
        purger_une_fois(cache);
    }
    let reduits = en_parallele(&distincts, |fichier| vignette_avec_cache(dossier, fichier, cache));
    for fichier in fichiers_des_photos(donnees) {
        if let Ok(i) = distincts.binary_search(fichier) {
            fichier.clone_from(&reduits[i]);
        }
    }
    apercu
}

/// `items[*].file` des blocs `images` de chaque chapitre (`main.cjs:349-351`).
fn fichiers_des_photos(donnees: &mut serde_json::Map<String, Json>) -> impl Iterator<Item = &mut String> {
    donnees
        .get_mut("chapters")
        .and_then(Json::as_array_mut)
        .into_iter()
        .flatten()
        .filter_map(|chapitre| chapitre.get_mut("blocks").and_then(Json::as_array_mut))
        .flatten()
        .filter(|bloc| bloc.get("type").and_then(Json::as_str) == Some("images"))
        .filter_map(|bloc| bloc.get_mut("items").and_then(Json::as_array_mut))
        .flatten()
        .filter_map(|image| match image.get_mut("file") {
            Some(Json::String(fichier)) => Some(fichier),
            _ => None,
        })
}

/// Nombre de fils de réduction pour `processeurs` processeurs logiques : tous jusqu'à 4 (un portable à 2 cœurs garde ses 4 fils), puis
/// la moitié des processeurs au-delà, jusqu'à 8 (mémoire : une photo décodée pèse plusieurs
/// dizaines de mégaoctets ; l'autre moitié reste à l'interface).
fn nombre_de_fils(processeurs: usize) -> usize {
    processeurs.clamp(1, 4).max(processeurs / 2).min(8)
}

/// `reduire` (ici [`vignette`]) de chaque fichier, sur quelques fils : réduire une douzaine de
/// photos de 12 Mpx une à une retarderait d'autant le premier aperçu. Nombre de fils : [`nombre_de_fils`].
/// Une panique du décodeur laisse l'original,
/// comme toute erreur de réduction (`try … catch` de `previewImage`), qu'il y ait une photo ou
/// plusieurs.
fn en_parallele(fichiers: &[String], reduire: impl Fn(&str) -> String + Sync) -> Vec<String> {
    let protege = |fichier: &String| std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| reduire(fichier))).unwrap_or_else(|_| fichier.clone());
    let fils = nombre_de_fils(std::thread::available_parallelism().map_or(2, |n| n.get())).min(fichiers.len());
    if fils <= 1 {
        return fichiers.iter().map(protege).collect();
    }
    let suivant = AtomicUsize::new(0);
    let resultats: Vec<std::sync::Mutex<Option<String>>> = fichiers.iter().map(|_| std::sync::Mutex::new(None)).collect();
    std::thread::scope(|portee| {
        for _ in 0..fils {
            portee.spawn(|| loop {
                let i = suivant.fetch_add(1, Ordering::Relaxed);
                let Some(fichier) = fichiers.get(i) else { break };
                let reduit = protege(fichier);
                *resultats[i].lock().unwrap_or_else(|e| e.into_inner()) = Some(reduit);
            });
        }
    });
    resultats.into_iter().zip(fichiers).map(|(r, f)| r.into_inner().unwrap_or_else(|e| e.into_inner()).unwrap_or_else(|| f.clone())).collect()
}

/// `previewImage` : `relatif` = `images/<nom>` ; renvoie le chemin à écrire dans
/// `file`. `.svg` et `.gif` : inchangé. Sortie `previews/<nom complet>.png` (original PNG) ou
/// `.jpg` (sinon), réutilisée si elle existe ; image illisible, ou largeur ≤ 900 px et taille
/// < 150 000 octets : original ; sinon réduction à 900 px de large (proportions gardées,
/// orientation EXIF respectée), PNG ou JPEG qualité 72. **Toute erreur renvoie `relatif`.**
pub fn vignette(dossier: &Path, relatif: &str) -> String {
    vignette_avec_cache(dossier, relatif, None)
}

/// [`vignette`] avec le cache local : une copie absente de `previews/` est d'abord cherchée dans
/// `cache` (empreinte du contenu de l'original et extension de sortie), sinon calculée puis
/// déposée dans `cache`. Une entrée du cache n'est reprise que si elle se décode et a les
/// dimensions attendues ; sinon (comme pour toute erreur du cache) la copie est recalculée.
pub fn vignette_avec_cache(dossier: &Path, relatif: &str, cache: Option<&Path>) -> String {
    let nom = nom_de_base(relatif);
    // `C:x.jpg`, `x.jpg:flux` : flux secondaire NTFS chez node, jamais une photo de l'audit (les
    // noms sont des empreintes hexadécimales) ; `Path::join` sortirait en plus du dossier
    if nom.contains(':') {
        return relatif.to_string();
    }
    // `path.extname` : du dernier point à la fin, rien pour un nom qui commence par son seul point
    let extension = match nom.rfind('.') {
        Some(point) if point > 0 => nom[point..].to_lowercase(),
        _ => String::new(),
    };
    if extension == ".svg" || extension == ".gif" {
        return relatif.to_string();
    }
    let en_png = extension == ".png";
    let sortie = format!("{nom}{}", if en_png { ".png" } else { ".jpg" });
    let destination = dossier.join("previews").join(&sortie);
    // jamais refaite : les noms d'image sont aléatoires et leur contenu ne change pas
    if destination.exists() {
        return format!("previews/{sortie}");
    }
    match reduire(&dossier.join("images").join(nom), &destination, en_png, cache) {
        Some(()) => format!("previews/{sortie}"),
        None => relatif.to_string(),
    }
}

/// Écrit la copie réduite ; `None` si l'original convient tel quel ou n'a pas pu être traité.
fn reduire(source: &Path, destination: &Path, en_png: bool, cache: Option<&Path>) -> Option<()> {
    // lu une fois : en-tête, empreinte pour le cache et décodage viennent des mêmes octets
    let original = std::fs::read(source).ok()?;
    let taille = original.len() as u64;
    let mut decodeur = ImageReader::new(Cursor::new(&original)).with_guessed_format().ok()?.into_decoder().ok()?;
    // sans orientation lisible, l'image est prise comme elle est enregistrée
    let orientation = decodeur.orientation().unwrap_or(Orientation::NoTransforms);
    let (largeur_enregistree, hauteur_enregistree) = decodeur.dimensions();
    // largeur telle que la page la montre : Typst applique l'orientation EXIF à l'original, la
    // copie doit donc la porter dans ses pixels pour que l'aperçu et le PDF se ressemblent
    let (largeur, hauteur) = match orientation {
        Orientation::Rotate90 | Orientation::Rotate270 | Orientation::Rotate90FlipH | Orientation::Rotate270FlipH => (hauteur_enregistree, largeur_enregistree),
        _ => (largeur_enregistree, hauteur_enregistree),
    };
    if largeur == 0 || hauteur == 0 {
        return None;
    }
    if largeur <= LARGEUR_MAXIMALE && taille < TAILLE_SANS_REDUCTION {
        return None;
    }
    // hauteur proportionnelle, arrondie au plus proche comme le fait `nativeImage.resize`
    // (1800 × 1201 → 900 × 601, 1801 × 1200 → 900 × 600)
    let attendues = if largeur > LARGEUR_MAXIMALE {
        let hauteur_reduite = ((2 * u64::from(hauteur) * u64::from(LARGEUR_MAXIMALE) + u64::from(largeur)) / (2 * u64::from(largeur))).max(1);
        (LARGEUR_MAXIMALE, u32::try_from(hauteur_reduite).ok()?)
    } else {
        (largeur, hauteur)
    };
    let entree = cache.map(|cache| cache.join(format!("{VERSION_CACHE}-{:032x}.{}", hash128(&original), if en_png { "png" } else { "jpg" })));
    if let Some(octets) = entree.as_deref().and_then(|entree| lire_du_cache(entree, attendues)) {
        return deposer(destination, &octets);
    }
    let mut image = DynamicImage::from_decoder(decodeur).ok()?;
    drop(original);
    image.apply_orientation(orientation);
    if largeur > LARGEUR_MAXIMALE {
        // moyenne des pixels couverts (`thumbnail`) : plus rapide que le filtre triangle pour une
        // forte réduction, et sans crénelage ; RGB 8 bits gardé tel quel, le reste en RGBA 8 bits
        let (l, h) = attendues;
        image = match image {
            DynamicImage::ImageRgb8(rgb) => DynamicImage::ImageRgb8(image::imageops::thumbnail(&rgb, l, h)),
            DynamicImage::ImageRgba8(rgba) => DynamicImage::ImageRgba8(image::imageops::thumbnail(&rgba, l, h)),
            autre => DynamicImage::ImageRgba8(image::imageops::thumbnail(&autre.to_rgba8(), l, h)),
        };
    }
    let mut octets = Vec::new();
    if en_png {
        image.write_to(&mut Cursor::new(&mut octets), ImageFormat::Png).ok()?;
    } else {
        // le JPEG n'a ni transparence ni 16 bits par couche
        JpegEncoder::new_with_quality(&mut octets, QUALITE_JPEG).encode_image(&image.to_rgb8()).ok()?;
    }
    deposer(destination, &octets)?;
    if let Some(entree) = entree {
        // un cache plein, en lecture seule ou absent n'empêche pas l'aperçu
        let _ = deposer(&entree, &octets);
    }
    Some(())
}

/// Écrit `octets` dans `destination` (dossier créé au besoin) : écriture à côté puis renommage,
/// si bien qu'une compilation en cours ou une autre demande ne lit jamais une copie à moitié
/// écrite. `Some` si la destination existe à la fin.
fn deposer(destination: &Path, octets: &[u8]) -> Option<()> {
    std::fs::create_dir_all(destination.parent()?).ok()?;
    static NUMERO: AtomicU64 = AtomicU64::new(0);
    let provisoire = destination.with_extension(format!("tmp{}-{}", std::process::id(), NUMERO.fetch_add(1, Ordering::Relaxed)));
    std::fs::write(&provisoire, octets).ok()?;
    if std::fs::rename(&provisoire, destination).is_err() {
        let _ = std::fs::remove_file(&provisoire);
        // une autre demande l'a écrite entre-temps : elle convient
        return destination.exists().then_some(());
    }
    Some(())
}

/// Entrée du cache, si elle se décode entièrement et a les dimensions attendues (une copie
/// abîmée ferait échouer l'aperçu à chaque ouverture) ; sa date de modification est remise à
/// maintenant : c'est la « dernière utilisation » que lit la purge.
fn lire_du_cache(entree: &Path, attendues: (u32, u32)) -> Option<Vec<u8>> {
    let octets = std::fs::read(entree).ok()?;
    let image = image::load_from_memory(&octets).ok()?;
    if (image.width(), image.height()) != attendues {
        return None;
    }
    if let Ok(fichier) = std::fs::File::options().write(true).open(entree) {
        let _ = fichier.set_modified(SystemTime::now());
    }
    Some(octets)
}

/// Lance [`purger_cache`] en arrière-plan, une fois par processus.
fn purger_une_fois(cache: &Path) {
    static LANCEE: std::sync::Once = std::sync::Once::new();
    LANCEE.call_once(|| {
        let cache = cache.to_path_buf();
        let _ = std::thread::Builder::new().name("purge-vignettes".into()).spawn(move || purger_cache(&cache, SystemTime::now(), CACHE_DUREE, CACHE_PLAFOND));
    });
}

/// Purge du cache des copies réduites : fichiers non utilisés depuis `duree` (date de
/// modification), fichiers provisoires de plus d'un jour, puis les moins récemment utilisés
/// tant que le total dépasse `plafond`. Les erreurs sont ignorées (fichier ouvert ailleurs…).
/// Renvoie le nombre de fichiers supprimés.
pub fn purger_cache(cache: &Path, maintenant: SystemTime, duree: Duration, plafond: u64) -> usize {
    let Ok(entrees) = std::fs::read_dir(cache) else { return 0 };
    let age = |date: SystemTime| maintenant.duration_since(date).unwrap_or_default();
    let mut supprimes = 0;
    let mut gardes: Vec<(SystemTime, u64, PathBuf)> = Vec::new();
    for entree in entrees.flatten() {
        let Ok(meta) = entree.metadata() else { continue };
        if !meta.is_file() {
            continue;
        }
        let chemin = entree.path();
        let date = meta.modified().unwrap_or(maintenant);
        let provisoire = chemin.extension().is_some_and(|e| e.to_string_lossy().starts_with("tmp"));
        let perime = age(date) > duree || (provisoire && age(date) > Duration::from_secs(24 * 3600));
        if perime {
            supprimes += usize::from(std::fs::remove_file(&chemin).is_ok());
        } else if !provisoire {
            gardes.push((date, meta.len(), chemin));
        }
    }
    let mut total: u64 = gardes.iter().map(|(_, taille, _)| taille).sum();
    gardes.sort();
    for (_, taille, chemin) in gardes {
        if total <= plafond {
            break;
        }
        if std::fs::remove_file(&chemin).is_ok() {
            supprimes += 1;
            total = total.saturating_sub(taille);
        }
    }
    supprimes
}
