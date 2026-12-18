//! Files that live in a cloud-synced folder (OneDrive, SharePoint libraries, Nextcloud, Dropbox...): reading their content
//! (icon, version info, shortcut target, thumbnail) makes the sync client download them. Nothing of Oxyde does that: callers
//! ask `is_cloud` first and fall back on what the name alone tells (a type icon, the file name).
use crate::reg;
use std::sync::OnceLock;

const SYNC_ROOTS: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";

/// The synced folders of this user, lower case, `\` separators, no trailing separator.
fn roots() -> &'static [String] {
    static R: OnceLock<Vec<String>> = OnceLock::new();
    R.get_or_init(|| {
        let mut v: Vec<String> = vec![];
        for k in reg::subkeys(SYNC_ROOTS) {
            for (_, ty, data) in reg::values(&format!(r"{SYNC_ROOTS}\{k}\UserSyncRoots")) {
                if let Some(p) = reg::text(ty, &data) {
                    v.push(p);
                }
            }
        }
        for e in ["OneDrive", "OneDriveCommercial", "OneDriveConsumer"] {
            if let Some(p) = std::env::var_os(e) {
                v.push(p.to_string_lossy().into_owned());
            }
        }
        let mut v: Vec<String> = v.into_iter().map(|p| p.replace('/', "\\").trim_end_matches('\\').to_lowercase()).filter(|p| p.len() > 3).collect();
        v.sort();
        v.dedup();
        v
    })
}

/// FILE_ATTRIBUTE_OFFLINE, _RECALL_ON_OPEN, _RECALL_ON_DATA_ACCESS, _PINNED, _UNPINNED: a Cloud Files placeholder.
const PLACEHOLDER: u32 = 0x1000 | 0x40000 | 0x400000 | 0x80000 | 0x100000;

/// True when `path` is inside a synced folder or is a Cloud Files placeholder itself. Only metadata is read, never the content.
pub fn is_cloud(path: &str) -> bool {
    let l = path.replace('/', "\\").to_lowercase();
    if roots().iter().any(|r| l == *r || l.strip_prefix(r.as_str()).is_some_and(|rest| rest.starts_with('\\'))) {
        return true;
    }
    // a OneDrive folder the registry does not list (signed out): the name says it
    if l.split('\\').any(|c| c.starts_with("onedrive")) {
        return true;
    }
    use windows_sys::Win32::Storage::FileSystem::GetFileAttributesW;
    let w: Vec<u16> = path.encode_utf16().chain([0]).collect();
    let a = unsafe { GetFileAttributesW(w.as_ptr()) };
    a != u32::MAX && a & PLACEHOLDER != 0
}
