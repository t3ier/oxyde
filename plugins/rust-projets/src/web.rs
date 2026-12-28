//! Ouverture des liens (Edge) et icônes des sites, gardées dans `icones\` et revérifiées une fois par jour. L'icône est demandée
//! au site lui-même, jamais à un service tiers qui recevrait des adresses privées.
use crate::model;
use oxyde_common::exec;
use std::{fs, path::{Path, PathBuf}, time::Duration};

pub fn icon_path(dir: &Path, url: &str) -> PathBuf {
    // FNV-1a : un nom de fichier stable d'une version à l'autre
    let h = model::origin_of(url).to_lowercase().bytes().fold(0xcbf2_9ce4_8422_2325_u64, |h, b| (h ^ b as u64).wrapping_mul(0x100_0000_01b3));
    dir.join("icones").join(format!("{h:016x}"))
}

pub fn is_stale(file: &Path) -> bool {
    fs::metadata(file).and_then(|m| m.modified()).map_or(true, |t| t.elapsed().is_ok_and(|e| e > Duration::from_secs(24 * 3600)))
}

/// PNG, ICO, GIF, JPEG ou BMP : ce que GDI+ sait dessiner.
pub fn is_image(b: &[u8]) -> bool {
    [&b"\x89PNG"[..], b"\0\0\x01\0", b"GIF8", b"\xff\xd8\xff", b"BM"].iter().any(|m| b.starts_with(m))
}

/// Les adresses d'icône annoncées par la page, résolues, puis `/favicon.ico`.
pub fn candidates(page_url: &str, html: &str) -> Vec<String> {
    let origin = model::origin_of(page_url);
    let base = {
        let path = page_url.split(['?', '#']).next().unwrap_or(page_url);
        match path.rfind('/') {
            Some(i) if i > origin.len() => path[..=i].to_string(),
            _ => format!("{origin}/"),
        }
    };
    let low = html.to_ascii_lowercase();
    let mut out = vec![];
    for (start, _) in low.match_indices("<link") {
        let end = low[start..].find('>').map_or(low.len(), |e| start + e);
        let (tag, tag_low) = (&html[start..end], &low[start..end]);
        let attr = |name: &str| -> Option<&str> {
            let at = tag_low.find(&format!(" {name}="))? + name.len() + 2;
            let rest = &tag[at..];
            match rest.chars().next()? {
                q @ ('"' | '\'') => rest[1..].split(q).next(),
                _ => rest.split_whitespace().next(),
            }
        };
        if !attr("rel").is_some_and(|r| r.to_ascii_lowercase().contains("icon")) {
            continue;
        }
        let Some(href) = attr("href").map(|h| h.replace("&amp;", "&")) else { continue };
        let full = if href.starts_with("http://") || href.starts_with("https://") {
            href
        } else if let Some(rest) = href.strip_prefix("//") {
            format!("https://{rest}")
        } else if href.starts_with('/') {
            format!("{origin}{href}")
        } else if href.contains(':') {
            continue;
        } else {
            format!("{base}{href}")
        };
        if !full.split('?').next().unwrap_or("").ends_with(".svg") {
            out.push(full);
        }
    }
    out.push(format!("{origin}/favicon.ico"));
    out
}

fn get(url: &str, out: &Path) -> bool {
    let out = out.to_string_lossy().into_owned();
    let args = ["-sfL", "--proto", "=http,https", "--max-time", "10", "--max-filesize", "2000000", "-o", out.as_str(), url];
    exec::run_hidden_timeout("curl", &args, Duration::from_secs(15)).is_ok_and(|o| o.status.success())
}

/// Sur un fil : l'icône du site de `url`, téléchargée à côté du cache ; `None` si le site n'en donne pas.
pub fn fetch(dir: &Path, url: &str) -> Option<PathBuf> {
    let target = icon_path(dir, url);
    fs::create_dir_all(target.parent()?).ok()?;
    let tmp = target.with_extension("tmp");
    let html = if get(url, &tmp) { fs::read(&tmp).map(|b| String::from_utf8_lossy(&b).into_owned()).unwrap_or_default() } else { String::new() };
    let found = candidates(url, &html).iter().take(4).any(|c| get(c, &tmp) && fs::read(&tmp).is_ok_and(|b| is_image(&b)));
    if !found {
        let _ = fs::remove_file(&tmp);
    }
    found.then_some(tmp)
}

/// Sur le fil d'interface (l'image en cache doit être libérée avant) : remplace l'icône si elle a changé ; sinon note la vérification.
pub fn install_icon(tmp: &Path) {
    let target = tmp.with_extension("");
    let new = fs::read(tmp).unwrap_or_default();
    // GDI+ garde le fichier ouvert tant que l'image est en cache
    crate::canvas::forget_image(&target);
    if fs::read(&target).is_ok_and(|old| old == new) {
        let _ = fs::File::options().write(true).open(&target).and_then(|f| f.set_modified(std::time::SystemTime::now()));
        let _ = fs::remove_file(tmp);
    } else {
        let _ = fs::rename(tmp, &target);
    }
}

fn edge() -> Option<PathBuf> {
    ["ProgramFiles(x86)", "ProgramFiles"]
        .iter()
        .filter_map(std::env::var_os)
        .map(|d| PathBuf::from(d).join(r"Microsoft\Edge\Application\msedge.exe"))
        .find(|p| p.is_file())
}

/// Ouvre les adresses en onglets dans la fenêtre Edge ouverte (ou démarre Edge) ; sans Edge, navigateur par défaut.
pub fn open_all(urls: &[String]) {
    let urls: Vec<String> = urls.iter().filter_map(|u| model::clean_url(u)).collect();
    if urls.is_empty() {
        return;
    }
    let started = edge().is_some_and(|e| exec::gui_command(e).args(&urls).spawn().is_ok());
    if !started {
        for u in &urls {
            crate::system::shell_open(u);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn declared_icons_are_resolved_and_favicon_ico_is_the_last_resort() {
        let html = r#"<LINK REL="shortcut icon" HREF="/a.ico?v=1&amp;t=2"><link rel=icon href=img/b.png><link rel="stylesheet" href="c.css">
            <link rel='apple-touch-icon' href='//cdn.example.org/d.png'><link rel="icon" href="e.svg"><link rel="icon" href="data:image/png;base64,AA">"#;
        assert_eq!(candidates("https://h.example/app/page?x=/y", html), [
            "https://h.example/a.ico?v=1&t=2",
            "https://h.example/app/img/b.png",
            "https://cdn.example.org/d.png",
            "https://h.example/favicon.ico",
        ]);
        assert_eq!(candidates("https://h.example", ""), ["https://h.example/favicon.ico"]);
    }

    #[test]
    fn one_cache_file_per_site_and_only_images_are_kept() {
        let d = Path::new("d");
        assert_eq!(icon_path(d, "https://H.example/a"), icon_path(d, "https://h.example/b?c"));
        assert_ne!(icon_path(d, "https://h.example"), icon_path(d, "http://h.example"));
        assert!(is_image(b"\x89PNG..") && !is_image(b"<html>"));
    }
}
