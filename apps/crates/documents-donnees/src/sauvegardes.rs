//! Copies de sécurité `.audit.bak` faites à chaque ouverture.

use std::path::Path;

use crate::Chemins;

/// Nombre de copies gardées par nom d'audit.
pub const COPIES_GARDEES: usize = 10;

/// Fin de nom des copies.
const SUFFIXE: &str = ".oxydoc.bak";

/// `backupExisting` : si `fichier` existe, le copie dans `Audits\Sauvegardes` sous
/// `<nom sans .audit> <AAAA-MM-JJ-HH-mm>.audit.bak` (horodatage **UTC** à la minute), puis ne
/// garde que les [`COPIES_GARDEES`] dernières copies dont le nom commence par `<nom> ` et finit
/// par `.audit.bak` (tri alphabétique). **Toute erreur est avalée** : une copie impossible ne
/// bloque jamais l'ouverture.
pub fn copie_de_securite(chemins: &Chemins, fichier: &Path) {
    let _ = copier_puis_trier(chemins, fichier, chrono::Utc::now());
}

/// `None` dès qu'une étape échoue : il n'y a alors rien d'autre à faire.
fn copier_puis_trier(chemins: &Chemins, fichier: &Path, instant: chrono::DateTime<chrono::Utc>) -> Option<()> {
    if !fichier.exists() {
        return None;
    }
    let nom = fichier.file_name()?.to_string_lossy();
    // le dossier parent distingue deux documents de même nom
    let dossier = fichier.parent().and_then(Path::file_name).map(|d| d.to_string_lossy().into_owned()).unwrap_or_default();
    let base = &format!("{dossier} - {}", nom_sans_extension(&nom));
    std::fs::copy(fichier, chemins.sauvegardes.join(nom_de_copie(base, instant))).ok()?;

    // on garde les dernières copies de ce fichier
    let prefixe = format!("{base} ");
    let mut copies: Vec<String> = std::fs::read_dir(&chemins.sauvegardes)
        .ok()?
        .flatten()
        .filter_map(|entree| entree.file_name().into_string().ok())
        .filter(|copie| est_une_copie_de(&prefixe, copie))
        .collect();
    // tri de JavaScript : par unités UTF-16 ; l'horodatage met les plus anciennes en tête
    copies.sort_by(|a, b| a.encode_utf16().cmp(b.encode_utf16()));
    let en_trop = copies.len().saturating_sub(COPIES_GARDEES);
    for copie in &copies[..en_trop] {
        let _ = std::fs::remove_file(chemins.sauvegardes.join(copie));
    }
    Some(())
}

/// `copie` est exactement `<préfixe><AAAA-MM-JJ-HH-mm>.audit.bak` : les copies de « X (2).audit »
/// commencent aussi par « X » mais ne comptent pas dans le quota de « X.audit ».
fn est_une_copie_de(prefixe: &str, copie: &str) -> bool {
    copie.strip_prefix(prefixe).and_then(|reste| reste.strip_suffix(SUFFIXE)).is_some_and(|horodatage| horodatage.len() == 16 && horodatage.bytes().enumerate().all(|(i, b)| if matches!(i, 4 | 7 | 10 | 13) { b == b'-' } else { b.is_ascii_digit() }))
}

/// `path.basename(file, '.audit')` : l'extension n'est retirée que si elle est écrite ainsi,
/// en minuscules, et que le nom ne se réduit pas à elle.
fn nom_sans_extension(nom: &str) -> &str {
    match nom.strip_suffix(".oxydoc") {
        Some(base) if !base.is_empty() => base,
        _ => nom,
    }
}

/// `<base> AAAA-MM-JJ-HH-mm.audit.bak`, heure UTC.
fn nom_de_copie(base: &str, instant: chrono::DateTime<chrono::Utc>) -> String {
    format!("{base} {}{SUFFIXE}", instant.format("%Y-%m-%d-%H-%M"))
}
