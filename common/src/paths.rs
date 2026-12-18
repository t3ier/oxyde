//! Dossiers de données par utilisateur. `None` si la variable manque ou n'est pas absolue : un chemin relatif
//! (ce que donnait `unwrap_or_default()`) écrirait les réglages dans le dossier courant du processus.
use std::path::{Path, PathBuf};

fn abs_var(name: &str) -> Option<PathBuf> {
    std::env::var_os(name).map(PathBuf::from).filter(|p| p.is_absolute())
}

/// `%APPDATA%\<rel>`.
pub fn appdata(rel: impl AsRef<Path>) -> Option<PathBuf> {
    abs_var("APPDATA").map(|p| p.join(rel))
}

/// `%LOCALAPPDATA%\<rel>`.
pub fn local_appdata(rel: impl AsRef<Path>) -> Option<PathBuf> {
    abs_var("LOCALAPPDATA").map(|p| p.join(rel))
}

/// `%ProgramData%\<rel>`.
pub fn program_data(rel: impl AsRef<Path>) -> Option<PathBuf> {
    abs_var("ProgramData").map(|p| p.join(rel))
}

#[cfg(test)]
mod tests {
    #[test]
    fn a_relative_or_missing_variable_gives_none() {
        // SAFETY: variable propre à ce test, aucun autre test ne la lit.
        unsafe { std::env::set_var("OXYDE_TEST_UNUSED", "x") };
        assert!(super::abs_var("OXYDE_TEST_UNUSED").is_none());
        assert!(super::abs_var("OXYDE_TEST_ABSENT_VAR").is_none());
    }

    #[test]
    fn an_absolute_variable_is_joined() {
        // SAFETY: idem.
        unsafe { std::env::set_var("OXYDE_TEST_ABS", r"C:\Users\x") };
        assert_eq!(super::abs_var("OXYDE_TEST_ABS").unwrap().join("a.txt"), std::path::PathBuf::from(r"C:\Users\x\a.txt"));
    }
}
