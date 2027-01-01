//! Fichiers : `projets.json`, pièces jointes (`pieces\<projet>\`), réglages et sauvegardes quotidiennes. Tout reste dans le
//! profil Windows de l'utilisateur (`%LOCALAPPDATA%\rust-projets`, ou `OXYDE_PROJETS_DIR` pour les essais).
use crate::model::{self, Data};
use oxyde_common::{atomic, design::gab::*, paths};
use std::{fs, io, path::{Path, PathBuf}};

pub const MAX_PIECE: u64 = 50 * 1024 * 1024;
const BACKUPS: usize = 7;

pub fn dir() -> Option<PathBuf> {
    std::env::var_os("OXYDE_PROJETS_DIR").map(PathBuf::from).filter(|p| p.is_absolute()).or_else(|| paths::local_appdata("rust-projets"))
}

pub fn backups_dir(dir: &Path) -> PathBuf {
    let mut s = dir.as_os_str().to_owned();
    s.push("-sauvegardes");
    s.into()
}

fn data_file(dir: &Path) -> PathBuf {
    dir.join("projets.json")
}

/// Un fichier illisible est mis de côté, jamais écrasé par une liste vide ; `Err` dit où le retrouver.
pub fn load(dir: &Path) -> Result<Data, String> {
    let f = data_file(dir);
    let bytes = match fs::read(&f) {
        Ok(b) => b,
        Err(e) if e.kind() == io::ErrorKind::NotFound => return Ok(Data::default()),
        Err(e) => return Err(format!("{} : {e}", f.display())),
    };
    serde_json::from_slice(&bytes).map(|mut d: Data| {
        d.split_clients();
        d
    }).map_err(|e| {
        // un fichier déjà mis de côté n'est pas remplacé : il peut contenir les seuls projets récupérables
        let aside = dir.join(free_name(dir, "projets-illisible.json"));
        match fs::rename(&f, &aside) {
            Ok(()) => format!("Le fichier des projets est illisible ({e}). Il a été mis de côté : {}\nSauvegardes quotidiennes : {}", aside.display(), backups_dir(dir).display()),
            Err(r) => format!("Le fichier des projets est illisible ({e}) et n'a pas pu être mis de côté : {r}"),
        }
    })
}

pub fn save(dir: &Path, data: &Data) -> io::Result<()> {
    let bytes = serde_json::to_vec(data)?;
    // un antivirus ou la sauvegarde du jour peut tenir le fichier un instant
    for _ in 0..4 {
        match atomic::save(&data_file(dir), &bytes) {
            Err(e) if is_held(&e) => std::thread::sleep(std::time::Duration::from_millis(50)),
            r => return r,
        }
    }
    atomic::save(&data_file(dir), &bytes)
}

/// Le fichier est tenu par un autre programme, ou refusé (accès refusé, partage, verrou).
fn is_held(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

pub fn pieces_dir(dir: &Path, project: u64) -> PathBuf {
    dir.join("pieces").join(project.to_string())
}

/// Le dossier d'une pièce jointe qu'une version précédente a mise à la corbeille.
pub fn binned_dir(dir: &Path, entry: u64) -> PathBuf {
    dir.join("pieces").join("corbeille").join(entry.to_string())
}

/// Les noms des pièces jointes, triés.
pub fn pieces(dir: &Path, project: u64) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(pieces_dir(dir, project))
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.metadata().is_ok_and(|m| m.is_file()))
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .collect();
    v.sort_by_key(|x| model::fold(x));
    v
}

/// « nom (2).ext » si le nom est pris.
pub fn free_name(folder: &Path, name: &str) -> String {
    let p = Path::new(name);
    let stem = p.file_stem().map_or_else(|| "fichier".into(), |s| s.to_string_lossy().into_owned());
    let ext = p.extension().map(|e| format!(".{}", e.to_string_lossy())).unwrap_or_default();
    let mut out = format!("{stem}{ext}");
    let mut n = 2;
    while folder.join(&out).exists() {
        out = format!("{stem} ({n}){ext}");
        n += 1;
    }
    out
}

/// Copie un fichier dans le projet ; renvoie le nom retenu.
pub fn add_piece(dir: &Path, project: u64, source: &Path) -> Result<String, String> {
    let shown = source.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    let meta = fs::metadata(source).map_err(|e| format!("{shown} : {e}"))?;
    if !meta.is_file() {
        return Err(format!("{shown} : seuls les fichiers peuvent être joints"));
    }
    if meta.len() > MAX_PIECE {
        return Err(format!("{shown} dépasse 50 Mo"));
    }
    let folder = pieces_dir(dir, project);
    fs::create_dir_all(&folder).map_err(|e| e.to_string())?;
    let name = free_name(&folder, &shown);
    let target = folder.join(&name);
    if let Err(e) = fs::copy(source, &target) {
        let _ = fs::remove_file(&target); // une copie coupée (disque plein) passerait pour la pièce entière
        return Err(format!("{shown} : {e}"));
    }
    Ok(name)
}

/// Un fichier tenu par un autre programme est passé : il ne doit pas empêcher la sauvegarde de tout le reste.
fn copy_tree(from: &Path, to: &Path) -> io::Result<()> {
    fs::create_dir_all(to)?;
    for e in fs::read_dir(from)? {
        let e = e?;
        let target = to.join(e.file_name());
        if e.file_type()?.is_dir() {
            copy_tree(&e.path(), &target)?;
        } else if let Err(err) = fs::copy(e.path(), target) {
            if !is_held(&err) {
                return Err(err);
            }
            oxyde_common::guard::crash_log("projets", &format!("sauvegarde sans {} : {err}", e.path().display()));
        }
    }
    Ok(())
}

fn backup_names(root: &Path) -> Vec<String> {
    let mut v: Vec<String> = fs::read_dir(root)
        .into_iter()
        .flatten()
        .flatten()
        .filter(|e| e.path().is_dir())
        .map(|e| e.file_name().to_string_lossy().into_owned())
        .filter(|n| n.len() == 10 && model::Day::parse_iso(n).is_some())
        .collect();
    v.sort();
    v
}

/// La sauvegarde du jour (données et pièces jointes), une seule par jour ; les plus anciennes au-delà de 7 sont supprimées, et
/// seulement après une copie réussie. `false` : déjà faite, ou rien à sauvegarder.
pub fn backup(dir: &Path, today: &str) -> io::Result<bool> {
    let root = backups_dir(dir);
    let target = root.join(today);
    if target.exists() || !data_file(dir).is_file() {
        return Ok(false);
    }
    // les copies interrompues, de ce jour ou d'un autre
    for e in fs::read_dir(&root).into_iter().flatten().flatten().filter(|e| e.file_name().to_string_lossy().ends_with(".partiel")) {
        let _ = fs::remove_dir_all(e.path());
    }
    let tmp = root.join(format!("{today}.partiel"));
    let copy = || {
        fs::create_dir_all(&tmp)?;
        fs::copy(data_file(dir), data_file(&tmp))?;
        if dir.join("pieces").is_dir() {
            copy_tree(&dir.join("pieces"), &tmp.join("pieces"))?;
        }
        fs::rename(&tmp, &target)
    };
    if let Err(e) = copy() {
        let _ = fs::remove_dir_all(&tmp);
        return Err(e);
    }
    let names = backup_names(&root);
    for old in names.iter().take(names.len().saturating_sub(BACKUPS)) {
        let _ = fs::remove_dir_all(root.join(old));
    }
    Ok(true)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Settings {
    pub pinned: bool,
    /// Taille de la fenêtre en pixels logiques.
    pub w: i32,
    pub h: i32,
}

impl Default for Settings {
    fn default() -> Self {
        Settings { pinned: false, w: 420, h: 720 }
    }
}

pub fn settings(dir: &Path) -> Settings {
    let mut s = Settings::default();
    for l in fs::read_to_string(dir.join("fenetre.ini")).unwrap_or_default().lines() {
        match l.split_once('=') {
            Some(("epingle", v)) => s.pinned = v.trim() == "1",
            Some(("largeur", v)) => s.w = v.trim().parse().unwrap_or(s.w).clamp(G400, G460),
            Some(("hauteur", v)) => s.h = v.trim().parse().unwrap_or(s.h).clamp(G660, G780),
            _ => {}
        }
    }
    s
}

pub fn set_settings(dir: &Path, s: Settings) -> io::Result<()> {
    atomic::save(&dir.join("fenetre.ini"), format!("epingle={}\nlargeur={}\nhauteur={}\n", s.pinned as u8, s.w, s.h))
}

#[cfg(test)]
mod tests;
