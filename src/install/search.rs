//! rust-search : l'index NTFS que l'explorateur interroge. La recherche de Windows reste en place.
use crate::*;

pub(crate) fn prog_dir() -> PathBuf {
    program_files().join("rs-search")
}

/// Posé par les modules Explorateur et Fichiers : c'est leur recherche. Un index déjà là est mis à jour.
pub(crate) fn install() -> Result<(), String> {
    progress::plan(&["Installation de l'index de recherche"]);
    progress::step("Installation de l'index de recherche");
    with_payload(&["rs.exe"], |src| run(&src.join("rs.exe").to_string_lossy(), &["--install"])) // copies itself to Program Files, registers boot tasks
}

pub(crate) fn installed() -> bool {
    prog_dir().join("rs.exe").is_file()
}

/// L'index ne sert qu'à l'explorateur : il part avec le dernier des deux modules qui le portent (`keep` : l'autre reste).
pub(crate) fn uninstall_unless(keep: bool) -> Result<(), String> {
    if keep || !installed() {
        return Ok(());
    }
    progress::plan(&["Suppression de l'index de recherche"]);
    // run the unpacked copy: an exe cannot delete itself, so the installed one would leave its folder behind
    progress::step("Suppression de l'index de recherche");
    let files = with_payload(&["rs.exe"], |src| run(&src.join("rs.exe").to_string_lossy(), &["--uninstall"]));
    let _ = fs::remove_dir_all(prog_dir());
    files
}

/// À la mise à jour : l'index d'un ancien module « Recherche » activé sans explorateur ne sert plus à rien.
pub(crate) fn drop_orphan() -> Result<(), String> {
    uninstall_unless(rx_dir().join(oxyde_common::contract::EXPLORER_EXE).is_file() || files_dir().join(FILES_EXE).is_file())
}
