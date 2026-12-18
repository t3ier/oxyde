//! Cloud and network places for the left pane: every Cloud Files sync root Windows knows (OneDrive personal and
//! business, Nextcloud's virtual-files client, Dropbox, Google Drive, iCloud...) plus the network locations from the
//! "Add a network location" wizard (Network Shortcuts: SMB shares, WebDAV such as Nextcloud's `remote.php/dav`).
//! Mapped drive letters are listed by `nav_init` itself.
use std::path::PathBuf;
use oxyde_common::reg;

const SYNC_ROOTS: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
const ONEDRIVE_ACCOUNTS: &str = r"HKCU\Software\Microsoft\OneDrive\Accounts";

/// What a synced place is: decides its icon and its title.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind { OneDrivePerso, OneDriveWork, SharePoint, Nextcloud, Other }

/// One synced place of the pane. The id of a sync root looks like `Provider!S-1-5-21-...!Account`; a SharePoint library
/// synced by OneDrive is `OneDrive!<sid>!Business1|<scope>+n`. The folder of the signed-in user sits under
/// `UserSyncRoots` as a value named by the user's SID.
pub struct Place {
    pub title: String,
    pub path: PathBuf,
    pub glyph: &'static str,
}

/// Segoe Fluent "contact group": the pane has no SharePoint brand glyph, a team site is a group of people.
const SHAREPOINT_GLYPH: &str = "\u{E716}";

fn sid_of_user() -> Option<String> {
    // the user SID of a per-user sync root: the HKU hive name
    reg::subkeys("HKU").into_iter().find(|k| k.starts_with("S-1-5-21-") && !k.ends_with("_Classes"))
}

/// Provider name from a sync-root id: `OneDrive!S-1-...!Business1` -> "OneDrive".
fn provider(id: &str) -> &str {
    id.split('!').next().unwrap_or(id)
}

pub fn glyph_for(kind: Kind) -> &'static str {
    // E753 is the cloud glyph; there is no brand glyph in the icon font
    if kind == Kind::SharePoint { SHAREPOINT_GLYPH } else { oxyde_common::design::icon::CLOUD }
}

/// Kind of a sync root from its id (`OneDrive!sid!Business1|scope+1`, `OneDrive!sid!Personal`, `Nextcloud!sid!user@host!1`).
fn kind_of(id: &str) -> Kind {
    let prov = provider(id).to_ascii_lowercase();
    match prov.as_str() {
        "onedrive" if id.split_once('|').is_some_and(|(_, scope)| scope.contains('+')) => Kind::SharePoint, // `|<scope>` alone is the OneDrive root itself
        "onedrive" if id.to_ascii_lowercase().contains("!personal") => Kind::OneDrivePerso,
        "onedrive" => Kind::OneDriveWork,
        "nextcloud" => Kind::Nextcloud,
        _ => Kind::Other,
    }
}

/// A friendly title: OneDrive keeps its own folder name ("OneDrive - Contoso"); a SharePoint library keeps "Site - Library";
/// others get "Provider (folder)".
fn title_of(prov: &str, path: &std::path::Path) -> String {
    let folder = path.file_name().map_or_else(String::new, |n| n.to_string_lossy().into_owned());
    if folder.is_empty() { return prov.to_string(); }
    if folder.to_ascii_lowercase().starts_with(&prov.to_ascii_lowercase()) { folder } else { format!("{prov} ({folder})") }
}

fn place(kind: Kind, prov: &str, p: PathBuf) -> Place {
    let title = match kind {
        Kind::SharePoint => p.file_name().map_or_else(|| "SharePoint".into(), |n| n.to_string_lossy().into_owned()),
        Kind::Nextcloud => "Nextcloud".to_string(),
        _ => title_of(prov, &p),
    };
    Place { title, glyph: glyph_for(kind), path: p }
}

/// Every synced folder of the user: Cloud Files sync roots (OneDrive, its SharePoint libraries, Nextcloud, Dropbox...) first,
/// then what OneDrive's own registry keys and the environment say (read only, nothing is written).
pub fn sync_roots() -> Vec<Place> {
    let sid = sid_of_user();
    let mut out: Vec<Place> = vec![];
    let push = |out: &mut Vec<Place>, kind: Kind, prov: &str, p: PathBuf| {
        if p.is_dir() && !out.iter().any(|o| same(&o.path, &p)) { out.push(place(kind, prov, p)); }
    };
    for id in reg::subkeys(SYNC_ROOTS) {
        // per-user roots mention the SID; roots of another user on this PC are skipped
        if let Some(s) = &sid && id.contains("S-1-5-21-") && !id.contains(s.as_str()) { continue; }
        let key = format!(r"{SYNC_ROOTS}\{id}\UserSyncRoots");
        let paths: Vec<PathBuf> = reg::values(&key).into_iter()
            .filter(|(name, _, _)| sid.as_deref().is_none_or(|s| name == s))
            .filter_map(|(_, ty, b)| reg::text(ty, &b))
            .map(|t| PathBuf::from(expand(&t)))
            .collect();
        for p in paths { push(&mut out, kind_of(&id), provider(&id), p); }
    }
    // OneDrive's accounts: the mount points of each synced library (`ScopeIdToMountPointPathCache`) and the folders the
    // tenants own (`Tenants`: the value names are the paths). Covers a library the SyncRootManager has not listed (yet).
    for acc in reg::subkeys(ONEDRIVE_ACCOUNTS) {
        let base = format!(r"{ONEDRIVE_ACCOUNTS}\{acc}");
        let root_kind = if acc.eq_ignore_ascii_case("Personal") { Kind::OneDrivePerso } else { Kind::OneDriveWork };
        for (scope, ty, b) in reg::values(&format!(r"{base}\ScopeIdToMountPointPathCache")) {
            let Some(t) = reg::text(ty, &b) else { continue };
            push(&mut out, if scope.contains('+') { Kind::SharePoint } else { root_kind }, "OneDrive", PathBuf::from(expand(&t)));
        }
        for tenant in reg::subkeys(&format!(r"{base}\Tenants")) {
            for (name, _, _) in reg::values(&format!(r"{base}\Tenants\{tenant}")) {
                let p = PathBuf::from(expand(&name));
                // a library folder is "<Site> - <Library>" below the organisation's folder; the OneDrive root is the folder itself
                let k = if p.parent().is_some_and(|d| d.file_name().is_some_and(|n| n.to_string_lossy() != "Users")) && name.contains(" - ") && !name.to_ascii_lowercase().contains("onedrive") { Kind::SharePoint } else { root_kind };
                push(&mut out, k, "OneDrive", p);
            }
        }
    }
    // the environment variables cover OneDrive when the registry could not be read
    for (var, kind) in [("OneDrive", Kind::OneDriveWork), ("OneDriveCommercial", Kind::OneDriveWork), ("OneDriveConsumer", Kind::OneDrivePerso)] {
        if let Some(p) = std::env::var_os(var).map(PathBuf::from) { push(&mut out, kind, "OneDrive", p); }
    }
    out.sort_by_key(|p| p.title.to_lowercase());
    out
}

/// True when `p` is a synced folder or inside one: the only places where sync badges make sense.
pub fn in_sync_root(p: &std::path::Path) -> bool {
    let roots = sync_root_paths();
    roots.iter().any(|r| p.starts_with(r))
}

fn sync_root_paths() -> Vec<PathBuf> {
    use std::sync::{Mutex, OnceLock};
    static C: OnceLock<Mutex<(std::time::Instant, Vec<PathBuf>)>> = OnceLock::new();
    let c = C.get_or_init(|| Mutex::new((std::time::Instant::now() - std::time::Duration::from_secs(3600), vec![])));
    let mut g = c.lock().unwrap_or_else(|e| e.into_inner());
    if g.0.elapsed().as_secs() > 60 { g.1 = sync_roots().into_iter().map(|p| p.path).collect(); g.0 = std::time::Instant::now(); }
    g.1.clone()
}

fn same(a: &std::path::Path, b: &std::path::Path) -> bool {
    a.to_string_lossy().trim_end_matches('\\').eq_ignore_ascii_case(b.to_string_lossy().trim_end_matches('\\'))
}

fn expand(s: &str) -> String {
    // REG_EXPAND_SZ values such as %USERPROFILE%\Nextcloud
    let mut out = String::new();
    let mut rest = s;
    while let Some(i) = rest.find('%') {
        out += &rest[..i];
        let after = &rest[i + 1..];
        match after.find('%') {
            Some(j) => {
                let name = &after[..j];
                match std::env::var(name) { Ok(v) => out += &v, Err(_) => { out.push('%'); out += name; out.push('%'); } }
                rest = &after[j + 1..];
            }
            None => { out.push('%'); rest = after; }
        }
    }
    out + rest
}

/// Network locations created with "Add a network location": each folder under Network Shortcuts holds a `target.lnk`
/// pointing at a UNC path or a WebDAV address.
pub fn network_places() -> Vec<Place> {
    let Some(dir) = oxyde_common::paths::appdata(r"Microsoft\Windows\Network Shortcuts") else { return vec![] };
    let Ok(rd) = std::fs::read_dir(&dir) else { return vec![] };
    let mut out = vec![];
    for e in rd.flatten() {
        let lnk = e.path().join("target.lnk");
        if !lnk.is_file() { continue; }
        let Some(target) = resolve_lnk(&lnk) else { continue };
        out.push(Place { title: e.file_name().to_string_lossy().into_owned(), path: target, glyph: oxyde_common::design::icon::NETWORK_PLACE});
    }
    out.sort_by_key(|p| p.title.to_lowercase());
    out
}

fn resolve_lnk(lnk: &std::path::Path) -> Option<PathBuf> {
    use windows::{Win32::{System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ}, UI::Shell::{IShellLinkW, ShellLink}}, core::{Interface, PCWSTR}};
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        let wide: Vec<u16> = lnk.to_string_lossy().encode_utf16().chain([0]).collect();
        file.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        (n > 0).then(|| PathBuf::from(String::from_utf16_lossy(&buf[..n])))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn provider_and_title() {
        assert_eq!(provider("OneDrive!S-1-5-21-1-2-3-1001!Business1"), "OneDrive");
        assert_eq!(provider("Nextcloud"), "Nextcloud");
        assert_eq!(title_of("OneDrive", std::path::Path::new(r"C:\Users\a\OneDrive - Contoso")), "OneDrive - Contoso");
        assert_eq!(title_of("Nextcloud", std::path::Path::new(r"C:\Users\a\Documents-cloud")), "Nextcloud (Documents-cloud)");
    }

    #[test]
    fn kinds_of_sync_roots() {
        assert_eq!(kind_of("OneDrive!S-1-5-21-1-2-3-1001!Business1|0e6d+2"), Kind::SharePoint);
        assert_eq!(kind_of("OneDrive!S-1-5-21-1-2-3-1001!Business1"), Kind::OneDriveWork);
        assert_eq!(kind_of("OneDrive!S-1-5-21-1-2-3-1001!Business1|97eb"), Kind::OneDriveWork);
        assert_eq!(kind_of("OneDrive!S-1-5-21-1-2-3-1001!Personal"), Kind::OneDrivePerso);
        assert_eq!(kind_of("Nextcloud!S-1-5-21-1-2-3-1001!a@b.c!1"), Kind::Nextcloud);
        assert_eq!(kind_of("Dropbox!x"), Kind::Other);
    }

    #[test]
    fn expands_variables() {
        unsafe { std::env::set_var("WR_TEST_DIR", r"C:\x") };
        assert_eq!(expand(r"%WR_TEST_DIR%\Nextcloud"), r"C:\x\Nextcloud");
        assert_eq!(expand("100%"), "100%");
        assert_eq!(expand("%NOPE_NOT_SET%"), "%NOPE_NOT_SET%");
    }

    #[test]
    fn reads_this_machines_sync_roots_without_panicking() {
        let n = sync_roots();
        eprintln!("places synchronisées : {}", n.len());
        let _ = network_places();
    }
}
