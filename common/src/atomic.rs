//! Écriture d'un fichier de réglages sans jamais le laisser à moitié écrit : `fs::write` le tronque d'abord, une coupure ou
//! une lecture simultanée (Oxyde et le gestionnaire des tâches partagent `settings.ini`) verrait un fichier vide ou coupé.
use std::{fs, io::{self, Write}, path::Path};

/// Écrit `bytes` dans un fichier voisin puis le renomme sur `path` (`fs::rename` remplace sous Windows, d'un seul bloc).
pub fn write(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let mut tmp = path.as_os_str().to_owned();
    tmp.push(format!(".{}.tmp", std::process::id()));
    let tmp = std::path::PathBuf::from(tmp);
    // sur le disque avant le renommage : sinon une coupure de courant peut laisser un fichier vide à la place de l'ancien
    let r = fs::File::create(&tmp).and_then(|mut f| f.write_all(bytes.as_ref()).and_then(|_| f.sync_all())).and_then(|_| replace(&tmp, path));
    if r.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    r
}

/// Un antivirus ou une sauvegarde peut tenir l'un des deux fichiers un instant : nouvel essai pendant une demi-seconde.
fn replace(tmp: &Path, path: &Path) -> io::Result<()> {
    for _ in 0..10 {
        match fs::rename(tmp, path) {
            Err(e) if is_held(&e) => std::thread::sleep(std::time::Duration::from_millis(50)),
            r => return r,
        }
    }
    fs::rename(tmp, path)
}

/// Le fichier est tenu par un autre programme, ou refusé (accès refusé, partage, verrou).
pub fn is_held(e: &io::Error) -> bool {
    matches!(e.raw_os_error(), Some(5 | 32 | 33))
}

/// Comme `write`, en créant d'abord le dossier parent : l'enregistrement d'un réglage renvoie son erreur à l'appelant.
pub fn save(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    if let Some(d) = path.parent() {
        fs::create_dir_all(d)?;
    }
    write(path, bytes)
}

#[cfg(test)]
mod tests {
    #[test]
    fn save_creates_the_missing_folder() {
        let dir = std::env::temp_dir().join(format!("oxyde-atomic-save-{}", std::process::id()));
        let f = dir.join("sous").join("s.ini");
        super::save(&f, "a=1").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "a=1");
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn replaces_the_content_and_leaves_no_temporary_file() {
        let dir = std::env::temp_dir().join(format!("oxyde-atomic-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let f = dir.join("s.ini");
        super::write(&f, "a=1\n").unwrap();
        super::write(&f, "b=2\n").unwrap();
        assert_eq!(std::fs::read_to_string(&f).unwrap(), "b=2\n");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_file_held_for_an_instant_is_replaced_all_the_same() {
        use super::{is_held, write};
        use std::{fs, os::windows::fs::OpenOptionsExt};
        let f = std::env::temp_dir().join(format!("oxyde-atomic-tenu-{}.txt", std::process::id()));
        write(&f, "ancien").unwrap();
        // comme un antivirus : lecture partagée, mais ni écriture ni remplacement
        let held = fs::File::options().read(true).share_mode(1).open(&f).unwrap();
        assert!(fs::rename(&f, f.with_extension("autre")).is_err_and(|e| is_held(&e)));
        let free = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(120));
            drop(held);
        });
        write(&f, "neuf").unwrap();
        free.join().unwrap();
        assert_eq!(fs::read_to_string(&f).unwrap(), "neuf");
        fs::remove_file(&f).unwrap();
    }
}
