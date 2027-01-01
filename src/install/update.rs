//! Mise à jour d'Oxyde depuis la dernière version publiée sur GitHub : lecture de la release, téléchargement, contrôle SHA-256,
//! puis l'exe téléchargé fait lui-même la mise à jour (`oxyde setup`, voir home.rs). Rien n'est lancé sans l'accord de l'utilisateur.
use super::*;

const REPO: &str = "t3ier/oxyde";
const ASSET: &str = "oxyde.exe";

/// La dernière version publiée : son étiquette (`v0.9.43`), l'adresse de `oxyde.exe` et son empreinte SHA-256 (hexadécimal minuscule).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Release {
    pub(crate) tag: String,
    url: String,
    sha256: String,
}

/// La valeur texte de la première clé `key` à partir de `from`, et la position qui suit ; tolère les espaces du JSON mis en forme.
fn json_str(text: &str, key: &str, from: usize) -> Option<(String, usize)> {
    let pat = format!("\"{key}\"");
    let mut at = from;
    while let Some(i) = text.get(at..)?.find(&pat) {
        let mut rest = text[at + i + pat.len()..].trim_start();
        if let Some(r) = rest.strip_prefix(':') {
            rest = r.trim_start();
            if let Some(body) = rest.strip_prefix('"') {
                let mut out = String::new();
                let mut chars = body.char_indices();
                while let Some((j, c)) = chars.next() {
                    match c {
                        '"' => return Some((out, text.len() - body.len() + j + 1)),
                        '\\' => out.push(chars.next().map_or('\\', |(_, e)| e)),
                        c => out.push(c),
                    }
                }
                return None;
            }
        }
        at += i + pat.len();
    }
    None
}

/// Lit la réponse de `releases/latest`. `None` : pas d'`oxyde.exe` dans la release, ou pas d'empreinte (GitHub la fournit dans
/// `digest` ; sans elle le fichier ne peut pas être contrôlé, donc la mise à jour n'est pas proposée).
pub(crate) fn parse_release(json: &str) -> Option<Release> {
    let tag = json_str(json, "tag_name", 0)?.0;
    let mut at = 0;
    // dans une ressource, `name` précède `digest`, qui précède `browser_download_url` (champ le dernier de l'objet)
    let asset = loop {
        let (name, next) = json_str(json, "name", at)?;
        if name == ASSET {
            break next;
        }
        at = next;
    };
    let (url, url_end) = json_str(json, "browser_download_url", asset)?;
    let digest = json_str(&json[asset..url_end], "digest", 0)?.0;
    let sha256 = digest.strip_prefix("sha256:")?.to_ascii_lowercase();
    let valid = sha256.len() == 64 && sha256.bytes().all(|b| b.is_ascii_hexdigit());
    (valid && url.starts_with("https://")).then_some(Release { tag, url, sha256 })
}

/// L'empreinte dans la sortie de `certutil -hashfile <fichier> SHA256` : une ligne de 64 chiffres hexadécimaux (les anciens
/// Windows les séparent par des espaces).
fn parse_certutil(out: &str) -> Option<String> {
    out.lines().map(|l| l.split_whitespace().collect::<String>().to_ascii_lowercase()).find(|l| l.len() == 64 && l.bytes().all(|b| b.is_ascii_hexdigit()))
}

/// Dossier du téléchargement : sous ProgramData, où un utilisateur sans droits ne peut pas remplacer un fichier créé par un administrateur.
fn dir() -> PathBuf {
    program_data().join(r"Oxyde\update")
}

/// Une mise à jour interrompue laisse son exe : retiré au démarrage suivant (au mieux : il peut encore tourner).
pub(crate) fn sweep_download() {
    let _ = fs::remove_dir_all(dir());
}

fn settings_file() -> PathBuf {
    program_data().join(r"Oxyde\update.txt")
}

/// La recherche au démarrage est activée sauf si l'utilisateur l'a coupée.
pub(crate) fn enabled() -> bool {
    fs::read_to_string(settings_file()).ok().is_none_or(|t| oxyde_common::modcfg::kv_get(&t, "check") != Some("0"))
}

pub(crate) fn set_enabled(on: bool) -> std::io::Result<()> {
    let f = settings_file();
    if let Some(d) = f.parent() {
        fs::create_dir_all(d)?;
    }
    let old = fs::read_to_string(&f).unwrap_or_default();
    fs::write(f, oxyde_common::modcfg::kv_set(&old, "check", if on { "1" } else { "0" }))
}

/// La dernière release publiée sur GitHub.
fn latest() -> Result<Release, String> {
    let api = format!("https://api.github.com/repos/{REPO}/releases/latest");
    let json = out("curl", &["-sSfL", "--max-time", "15", "-H", "Accept: application/vnd.github+json", "-H", "User-Agent: Oxyde", &api])?;
    parse_release(&json).ok_or_else(|| "la dernière version publiée ne contient pas d'oxyde.exe contrôlable".to_string())
}

/// La dernière release, si elle est plus récente que cette version. `Ok(None)` : à jour.
pub(crate) fn latest_newer() -> Result<Option<Release>, String> {
    let rel = latest()?;
    Ok((relation(Some(env!("CARGO_PKG_VERSION")), &rel.tag) == Relation::Newer).then_some(rel))
}

/// Télécharge `url` dans `path` (environ 65 Mo) : pas de durée fixe, qu'une connexion lente dépasserait, mais l'abandon d'un transfert
/// arrêté ; une coupure reprend où elle en était.
fn fetch(url: &str, path: &str) -> Result<(), String> {
    let get = || out_within("curl", &["-sSfL", "--connect-timeout", "20", "--speed-limit", "1024", "--speed-time", "30", "-C", "-", "-o", path, url], std::time::Duration::from_secs(3600)).map(|_| ());
    let mut r = get();
    for _ in 0..4 {
        if r.is_ok() {
            break;
        }
        thread::sleep(std::time::Duration::from_secs(2));
        r = get();
    }
    r
}

/// Télécharge `oxyde.exe` et vérifie son empreinte ; le fichier est supprimé s'il ne correspond pas.
fn download_verified(rel: &Release) -> Result<PathBuf, String> {
    let d = dir();
    let _ = fs::remove_dir_all(&d);
    fs::create_dir_all(&d).map_err(|e| e.to_string())?;
    let exe = d.join(ASSET);
    let path = exe.to_string_lossy().into_owned();
    fetch(&rel.url, &path).inspect_err(|_| {
        let _ = fs::remove_file(&exe);
    })?;
    let got = out("certutil", &["-hashfile", &path, "SHA256"]).ok().and_then(|o| parse_certutil(&o));
    if got.as_deref() != Some(rel.sha256.as_str()) {
        let _ = fs::remove_file(&exe);
        return Err("le fichier téléchargé ne correspond pas à l'empreinte publiée : mise à jour annulée".into());
    }
    Ok(exe)
}

/// Télécharge et contrôle `oxyde.exe`, puis le lance en mode `setup` : il remplace la copie installée et la relance. Rend le
/// processus : s'il échoue, lui n'a pas de fenêtre pour le dire.
pub(crate) fn download_and_run(rel: &Release) -> Result<(String, std::process::Child), String> {
    let exe = download_verified(rel)?;
    log(&format!("mise à jour d'Oxyde : {} téléchargée et contrôlée", rel.tag));
    let quiet = std::process::Stdio::null;
    let setup = oxyde_common::exec::gui_command(&exe).arg("setup").stdin(quiet()).stdout(quiet()).stderr(quiet()).spawn().map_err(|e| format!("lancement impossible : {e}"))?;
    Ok((format!("Mise à jour vers {} en cours : Oxyde redémarre.", rel.tag), setup))
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHA: &str = "f418ae83e63046a94a7b5f3a44bf3a169f66e689164856ecee02547131c73931";

    fn release_json(pretty: bool) -> String {
        let sp = if pretty { " " } else { "" };
        format!(
            "{{\"tag_name\":{sp}\"v0.9.43\",\"name\":{sp}\"Oxyde 0.9.43\",\"assets\":[\
             {{\"name\":{sp}\"notes.txt\",\"uploader\":{{\"login\":{sp}\"x\"}},\"digest\":{sp}\"sha256:{}\",\"browser_download_url\":{sp}\"https://github.com/o/r/releases/download/v0.9.43/notes.txt\"}},\
             {{\"name\":{sp}\"oxyde.exe\",\"uploader\":{{\"name\":{sp}\"bot\"}},\"digest\":{sp}\"sha256:{}\",\"browser_download_url\":{sp}\"https://github.com/o/r/releases/download/v0.9.43/oxyde.exe\"}}]}}",
            "0".repeat(64),
            SHA.to_ascii_uppercase(),
        )
    }

    #[test]
    fn the_release_is_read_compact_or_pretty_printed() {
        for pretty in [false, true] {
            let r = parse_release(&release_json(pretty)).expect("release lisible");
            assert_eq!(r.tag, "v0.9.43");
            assert_eq!(r.url, "https://github.com/o/r/releases/download/v0.9.43/oxyde.exe", "l'adresse de oxyde.exe, pas celle d'une autre ressource");
            assert_eq!(r.sha256, SHA, "l'empreinte de oxyde.exe, en minuscules");
        }
    }

    #[test]
    fn a_release_without_a_checkable_exe_is_refused() {
        let no_digest = r#"{"tag_name":"v1.0.0","assets":[{"name":"oxyde.exe","browser_download_url":"https://x/oxyde.exe"},{"name":"o","digest":"sha256:aa"}]}"#;
        assert_eq!(parse_release(no_digest), None, "le digest d'une autre ressource ne compte pas");
        assert_eq!(parse_release(r#"{"tag_name":"v1.0.0","assets":[]}"#), None);
        let short = release_json(false).replace(SHA.to_ascii_uppercase().as_str(), "abcd");
        assert_eq!(parse_release(&short), None, "une empreinte tronquée est refusée");
        let http = release_json(false).replace("https://github.com/o/r/releases/download/v0.9.43/oxyde.exe", "http://x/oxyde.exe");
        assert_eq!(parse_release(&http), None, "HTTPS seulement");
    }

    #[test]
    fn a_json_string_keeps_its_escapes() {
        assert_eq!(json_str(r#"{"a": "x\"y"}"#, "a", 0).map(|v| v.0), Some("x\"y".to_string()));
        assert_eq!(json_str(r#"{"a": 3}"#, "a", 0), None);
    }

    #[test]
    fn the_hash_is_found_in_the_certutil_output() {
        let new = format!("SHA256 hash of x.exe:\r\n{SHA}\r\nCertUtil: -hashfile command completed successfully.\r\n");
        assert_eq!(parse_certutil(&new).as_deref(), Some(SHA));
        let spaced: String = SHA.as_bytes().chunks(2).map(|c| std::str::from_utf8(c).unwrap_or("")).collect::<Vec<_>>().join(" ");
        assert_eq!(parse_certutil(&format!("SHA256 hash of x.exe:\n{spaced}\nCertUtil: ok\n")).as_deref(), Some(SHA), "anciens Windows : octets séparés");
        assert_eq!(parse_certutil("CertUtil: -hashfile command FAILED"), None);
    }

    #[test]
    fn an_interrupted_download_resumes_where_it_stopped() {
        let d = env::temp_dir().join(format!("oxyde-fetch-{}", std::process::id()));
        fs::create_dir_all(&d).unwrap();
        let (src, dst) = (d.join("src.bin"), d.join("dst.bin"));
        let data: Vec<u8> = (0..200_000u32).map(|i| (i % 251) as u8).collect();
        fs::write(&src, &data).unwrap();
        fs::write(&dst, &data[..70_000]).unwrap();
        fetch(&format!("file:///{}", src.display().to_string().replace('\\', "/")), &dst.to_string_lossy()).unwrap();
        assert!(fs::read(&dst).unwrap() == data, "la suite est ajoutée à ce qui était déjà là");
        fs::remove_dir_all(&d).unwrap();
    }

    #[test]
    fn only_a_newer_tag_is_an_update() {
        let cur = env!("CARGO_PKG_VERSION");
        assert_eq!(relation(Some(cur), "v999.0.0"), Relation::Newer);
        assert_eq!(relation(Some(cur), &format!("v{cur}")), Relation::Same);
        assert_eq!(relation(Some(cur), "v0.0.1"), Relation::Older);
    }

    #[test]
    fn cleaning_the_download_never_touches_the_settings() {
        // sweep_download supprime dir() en entier : les réglages (update.txt, theme.txt) doivent rester à côté, pas dedans
        assert!(!settings_file().starts_with(dir()));
        assert_eq!(settings_file().parent(), dir().parent());
    }

    #[test]
    #[ignore = "réseau : à lancer depuis une version plus ancienne que la dernière release publiée"]
    fn a_published_newer_release_is_found_downloaded_and_verified() {
        let rel = latest_newer().expect("API GitHub").expect("une release plus récente que cette version");
        let exe = download_verified(&rel).expect("téléchargement contrôlé");
        let head = fs::read(&exe).expect("fichier téléchargé");
        assert!(head.starts_with(b"MZ"), "un exécutable Windows");
        sweep_download();
        assert!(!exe.exists());
    }
}
