//! Un partage réseau éteint : Windows met une vingtaine de secondes à renoncer à l'ouvrir. On demande d'abord à son serveur
//! s'il écoute (SMB, port 445, à défaut 139) : quelques secondes au plus, et le dossier est dit injoignable sans attendre.
use std::{net::{TcpStream, ToSocketAddrs}, path::Path, time::Duration};

const CONNECT: Duration = Duration::from_secs(2);
/// Résolution du nom comprise : elle peut attendre elle aussi.
const PROBE_MAX: Duration = Duration::from_secs(3);

/// Le serveur d'un chemin `\\serveur\partage\…` ; None pour un chemin local ou un fournisseur qui n'est pas SMB (WebDAV
/// `serveur@SSL`, WSL, bureau à distance) : ceux-là n'écoutent pas sur le port 445.
pub(crate) fn host_of(path: &str) -> Option<String> {
    let rest = path.strip_prefix(r"\\?\UNC\").or_else(|| path.strip_prefix(r"\\").filter(|r| !r.starts_with(['?', '.'])))?;
    let host = rest.split('\\').next().filter(|h| !h.is_empty())?;
    let low = host.to_lowercase();
    (!low.contains('@') && !low.starts_with("wsl") && low != "tsclient").then(|| host.to_string())
}

/// Le serveur derrière `dir` : chemin UNC, ou lecteur réseau (sa lettre mène à un `\\serveur\partage`).
fn server(dir: &Path) -> Option<String> {
    let s = dir.to_string_lossy();
    if s.starts_with(r"\\") { return host_of(&s); }
    if !crate::is_remote(dir) { return None; }
    let (letter, mut remote, mut n) = (crate::w(&s[..2]), [0u16; 520], 520u32);
    // SAFETY: tampon et longueur cohérents, chaîne terminée par zéro.
    if unsafe { windows_sys::Win32::NetworkManagement::WNet::WNetGetConnectionW(letter.as_ptr(), remote.as_mut_ptr(), &mut n) } != 0 { return None; }
    let end = remote.iter().position(|&c| c == 0).unwrap_or(0);
    host_of(&String::from_utf16_lossy(&remote[..end]))
}

/// Vrai si `dir` est sur un serveur de fichiers qui ne répond pas. Appeler hors du thread d'interface.
pub(crate) fn unreachable(dir: &Path) -> bool {
    let Some(host) = server(dir) else { return false };
    let answers = move || [445u16, 139].iter().any(|&port| (host.as_str(), port).to_socket_addrs().ok().into_iter().flatten().any(|a| TcpStream::connect_timeout(&a, CONNECT).is_ok()));
    !crate::pending::run(answers, |_| {}, PROBE_MAX).unwrap_or(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_smb_servers_are_probed() {
        assert_eq!(host_of(r"\\nas\photos\2024").as_deref(), Some("nas"));
        assert_eq!(host_of(r"\\?\UNC\nas\photos").as_deref(), Some("nas"));
        assert_eq!(host_of(r"\\192.168.1.10\c$").as_deref(), Some("192.168.1.10"));
        for local in [r"C:\Users", r"\\?\C:\Users", r"\\.\pipe\x", r"\\cloud.example.org@SSL\DavWWWRoot\x", r"\\wsl$\Ubuntu", r"\\wsl.localhost\Ubuntu", r"\\tsclient\C", r"\\"] {
            assert_eq!(host_of(local), None, "{local}");
        }
    }

    #[test]
    fn a_local_folder_is_never_unreachable_and_a_dead_server_is_told_quickly() {
        assert!(!unreachable(&std::env::temp_dir()));
        let t = std::time::Instant::now();
        assert!(unreachable(Path::new(r"\\oxyde-no-such-host.invalid\share")));
        assert!(t.elapsed() < Duration::from_secs(6), "{:?}", t.elapsed());
    }
}
