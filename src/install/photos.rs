//! rust-photos (Oxyde Photos): the lightweight image viewer, offered to Windows as a program that can open images. Replaces nothing:
//! Windows 11 does not let a program choose the default app, so the module only registers itself (photos_keys.rs) and the user
//! picks it in Settings, from the module's page. Everything is per user (HKCU) except the files, which live in Program Files.
use super::photos_keys::{self as keys, Op};
use crate::*;

pub(crate) fn photos_dir() -> PathBuf {
    program_files().join("oxyde-photos")
}

fn play(ops: &[Op], strict: bool) -> Result<(), String> {
    for op in ops {
        let r = match op {
            Op::Set { key, name, data } if name.is_empty() => run("reg", &["add", key, "/ve", "/t", "REG_SZ", "/d", data, "/f"]),
            Op::Set { key, name, data } => run("reg", &["add", key, "/v", name, "/t", "REG_SZ", "/d", data, "/f"]),
            Op::DelKey(key) => run("reg", &["delete", key, "/f"]),
            Op::DelValue { key, name } => run("reg", &["delete", key, "/v", name, "/f"]),
        };
        // removing what is already gone is fine: a failed install is rolled back through the same list
        if let (Err(e), true) = (r, strict) {
            return Err(e);
        }
    }
    Ok(())
}

/// Tells Explorer (and everything listening) that file associations changed, so "Open with" lists are rebuilt now.
fn assoc_changed() {
    unsafe { windows_sys::Win32::UI::Shell::SHChangeNotify(0x0800_0000, 0, null(), null()) }; // SHCNE_ASSOCCHANGED
}

pub(crate) fn photos_exe() -> PathBuf {
    photos_dir().join(keys::EXE)
}

pub(crate) fn photos_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie de Photos", "Création du raccourci du menu Démarrer", "Inscription comme programme d'ouverture des images (registre)"]);
    let first = !photos_dir().join(keys::EXE).is_file(); // une mise à jour ne rouvre pas les Réglages
    with_payload(&["rust-photos.exe"], |d| {
        progress::step("Copie de Photos");
        let _ = run("taskkill", &["/f", "/im", keys::EXE]); // an update: a running exe cannot be overwritten
        fs::create_dir_all(photos_dir()).map_err(|e| e.to_string())?;
        let dst = photos_dir().join(keys::EXE);
        put(&d.join("rust-photos.exe"), &dst)?;
        progress::step("Création du raccourci du menu Démarrer");
        soft("le raccourci « Oxyde Photos » du menu Démarrer n'a pas été créé : la recherche ne le trouvera pas", shortcut(&start_lnk("Oxyde Photos"), &dst, ""));
        progress::step("Inscription comme programme d'ouverture des images (registre)");
        play(&keys::install_ops(&dst.display().to_string()), true)?;
        assoc_changed();
        // Windows 11 protects the user's choice (UserChoice hash): the only honest way to make it the default is Settings, opened
        // straight on Oxyde Photos' own line of the Default apps page. A failure to open it is harmless: the module page says the same.
        if first {
            let _ = run("cmd", &["/c", "start", "", &format!("ms-settings:defaultapps?registeredAppUser={}", oxyde_common::imgview::REGISTERED_NAME.replace(' ', "%20"))]);
        }
        Ok(())
    })
}

pub(crate) fn photos_uninstall() -> Result<(), String> {
    progress::plan(&["Retrait de l'inscription (registre)", "Suppression du raccourci et des fichiers"]);
    progress::step("Retrait de l'inscription (registre)");
    // registry first, files after: a failure here leaves the module installed, so uninstalling again retries
    play(&keys::remove_ops(), false)?;
    assoc_changed();
    progress::step("Suppression du raccourci et des fichiers");
    tool_remove(keys::EXE, &photos_dir(), Some("Oxyde Photos"));
    Ok(())
}
