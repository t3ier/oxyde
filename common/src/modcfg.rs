//! Réglages des modules, lus et écrits dans les MÊMES fichiers que ceux que lisent les programmes. L'application Oxyde les présente dans la page de chaque module (docs/CHARTE.md, NAV-2) ; un
//! programme qui tourne relit ses fichiers (au plus une fois par seconde) ou à son prochain lancement : chaque programme relit
//! le sien.
use std::{
    io,
    path::{Path, PathBuf},
};

// ---- Lecture clé=valeur, sans rien perdre du reste du fichier -----------------------------------------------------------

/// La valeur de `key` dans un texte `clé=valeur` (une paire par ligne ; la première occurrence gagne).
pub fn kv_get<'a>(text: &'a str, key: &str) -> Option<&'a str> {
    text.lines().filter_map(|l| l.split_once('=')).find(|(k, _)| *k == key).map(|(_, v)| v.trim_end_matches('\r'))
}

/// Le texte avec `key=val` : la ligne existante est remplacée, sinon la paire est ajoutée en fin ; toutes les autres lignes
/// (clés inconnues, règles, position de fenêtre) sont gardées telles quelles. Les doublons de `key` sont supprimés.
pub fn kv_set(text: &str, key: &str, val: &str) -> String {
    let mut out = String::with_capacity(text.len() + key.len() + val.len() + 2);
    let mut done = false;
    for l in text.lines() {
        if l.split_once('=').is_some_and(|(k, _)| k == key) {
            if !done {
                out += &format!("{key}={val}\n");
                done = true;
            }
        } else {
            out += l;
            out.push('\n');
        }
    }
    if !done {
        out += &format!("{key}={val}\n");
    }
    out
}

// ---- Où sont les fichiers -----------------------------------------------------------------------------------------------

/// Les dossiers de réglages : injectés, pour que les tests (et l'aperçu hors écran) n'atteignent jamais ceux de l'utilisateur.
#[derive(Clone, Debug)]
pub struct Paths {
    /// `%ProgramData%\Oxyde` : thème (voir `style.rs`).
    pub data: PathBuf,
    /// `%APPDATA%` : réglages par utilisateur des programmes.
    pub appdata: PathBuf,
}

impl Paths {
    /// Les vrais dossiers du système (les variables d'environnement, relues à chaque appel).
    pub fn system() -> Paths {
        let var = |k: &str, d: &str| PathBuf::from(std::env::var_os(k).unwrap_or_else(|| d.into()));
        Paths { data: var("ProgramData", r"C:\ProgramData").join("Oxyde"), appdata: var("APPDATA", "") }
    }
    /// Tout sous `root` (tests, aperçu).
    pub fn under(root: &Path) -> Paths {
        Paths { data: root.join("pd").join("Oxyde"), appdata: root.join("appdata") }
    }
}

/// Efface les données d'usage et de réglage des programmes Oxyde (`%APPDATA%\Oxyde`, `rtaskmgr`, `rust-explorer`, et les
/// fichiers de style et de thème de `%ProgramData%\Oxyde`). Modules activés, journaux (`install.log`) et programmes restent.
/// Rend le nombre d'éléments effacés.
pub fn erase_user_data(p: &Paths) -> io::Result<usize> {
    let mut n = 0;
    let mut rm = |path: &Path| -> io::Result<()> {
        let r = if path.is_dir() { std::fs::remove_dir_all(path) } else { std::fs::remove_file(path) };
        match r {
            Ok(()) => { n += 1; Ok(()) }
            Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(()),
            Err(e) => Err(e),
        }
    };
    for d in ["Oxyde", "rtaskmgr", "rust-explorer"] {
        rm(&p.appdata.join(d))?;
    }
    for f in ["style.txt", "colors.txt", "themes.txt", "theme.txt"] {
        rm(&p.data.join(f))?;
    }
    Ok(n)
}

// ---- Prévenir les programmes --------------------------------------------------------------------------------------------

/// Le message que l'application diffuse après un changement de réglage d'un module : les programmes relisent
/// leurs fichiers et se redessinent sans attendre.
pub fn changed_msg() -> u32 {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let n: Vec<u16> = "OxydeModuleSettingsChanged\0".encode_utf16().collect();
            let m = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::RegisterWindowMessageW(n.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

pub fn notify() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW};
    unsafe { PostMessageW(HWND_BROADCAST, changed_msg(), 0, 0) };
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;

    /// Un dossier temporaire neuf par test (jamais les fichiers de l'utilisateur).
    fn temp(name: &str) -> Paths {
        let root = std::env::temp_dir().join(format!("oxyde-modcfg-{}-{name}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        Paths::under(&root)
    }

    #[test]
    fn erasing_user_data_keeps_logs_and_other_apps_files() {
        let t = temp("erase");
        for f in [t.appdata.join("Oxyde").join("a.txt"), t.appdata.join("rtaskmgr").join("settings.ini"), t.appdata.join("other-app.txt"), t.data.join("style.txt"), t.data.join("install.log")] {
            fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&f, "x")).unwrap();
        }
        assert_eq!(erase_user_data(&t).unwrap(), 3);
        assert!(!t.appdata.join("Oxyde").exists() && !t.appdata.join("rtaskmgr").exists() && !t.data.join("style.txt").exists());
        assert!(t.appdata.join("other-app.txt").exists() && t.data.join("install.log").exists());
        assert_eq!(erase_user_data(&t).unwrap(), 0); // nothing left: not an error
    }

    #[test]
    fn kv_set_replaces_one_line_and_keeps_the_rest() {
        let t = "view=3\nquit_on_close=0\nrule=chrome.exe|50|60|lower|2\nx=10\n";
        let u = kv_set(t, "quit_on_close", "1");
        assert_eq!(u, "view=3\nquit_on_close=1\nrule=chrome.exe|50|60|lower|2\nx=10\n");
        assert_eq!(kv_get(&u, "rule"), Some("chrome.exe|50|60|lower|2"));
        assert_eq!(kv_set("", "a", "1"), "a=1\n");
        assert_eq!(kv_set("a=1\na=2\n", "a", "3"), "a=3\n", "les doublons disparaissent");
        assert_eq!(kv_get("k=v\r\n", "k"), Some("v"));
    }
}
