//! Le menu de Nextcloud interroge son client à chaque clic droit (environ 60 ms), même hors de ses dossiers. Hors de ceux-ci,
//! sa création est refusée dans ce processus le temps de bâtir le menu : rien n'est changé dans Windows, et ses entrées
//! restent dans les dossiers qu'il synchronise.
use super::*;
use windows::Win32::Foundation::CLASS_E_CLASSNOTAVAILABLE;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoRegisterClassObject, CoRevokeClassObject, IClassFactory, IClassFactory_Impl, REGCLS_MULTIPLEUSE};
use windows::core::{GUID, implement};

const HANDLER: &str = r"HKCR\AllFilesystemObjects\shellex\ContextMenuHandlers\NextcloudContextMenuHandler";

#[implement(IClassFactory)]
struct Refuse;

impl IClassFactory_Impl for Refuse_Impl {
    fn CreateInstance(&self, _: windows::core::Ref<'_, windows::core::IUnknown>, _: *const GUID, out: *mut *mut c_void) -> Result<()> {
        // SAFETY: COM donne un pointeur de sortie valide ou nul.
        if !out.is_null() { unsafe { *out = std::ptr::null_mut() }; }
        Err(CLASS_E_CLASSNOTAVAILABLE.into())
    }
    fn LockServer(&self, _: windows::core::BOOL) -> Result<()> { Ok(()) }
}

/// Tant qu'il vit, le menu de Nextcloud n'est pas créé sur ce thread.
pub(super) struct Skip(u32);
impl Drop for Skip { fn drop(&mut self) { unsafe { let _ = CoRevokeClassObject(self.0); } } }

/// Les dossiers synchronisés que liste le réglage de Nextcloud (`…\localPath=C:/Users/x/Nextcloud/`), en minuscules, sans `\` final.
pub(super) fn local_paths(cfg: &str) -> Vec<String> {
    cfg.lines().filter_map(|l| l.split_once('=')).filter(|(k, _)| k.trim().ends_with("localPath"))
        .map(|(_, v)| v.trim().replace('/', "\\").trim_end_matches('\\').to_lowercase()).filter(|p| p.len() > 2).collect()
}

pub(super) fn inside(path: &str, roots: &[String]) -> bool {
    let l = path.replace('/', "\\").to_lowercase();
    roots.iter().any(|r| l == *r || l.strip_prefix(r.as_str()).is_some_and(|rest| rest.starts_with('\\')))
}

/// shortcut: lu une fois par fenêtre ; un dossier ajouté à Nextcloud ensuite n'a ses entrées que dans une nouvelle fenêtre.
fn setup() -> Option<&'static (GUID, Vec<String>)> {
    static S: std::sync::OnceLock<Option<(GUID, Vec<String>)>> = std::sync::OnceLock::new();
    S.get_or_init(|| {
        // nom vide : la valeur par défaut de la clé, qui porte l'identifiant de l'extension
        let id = GUID::try_from(oxyde_common::reg::get_text(HANDLER, "")?.trim().trim_matches(['{', '}'])).ok()?;
        // réglage illisible : dossiers inconnus, le menu de Nextcloud reste partout
        let cfg = std::fs::read_to_string(oxyde_common::paths::appdata(r"Nextcloud\nextcloud.cfg")?).ok()?;
        Some((id, local_paths(&cfg)))
    }).as_ref()
}

/// À garder pendant `QueryContextMenu` ; None si Nextcloud est absent ou si un des `paths` est dans un de ses dossiers.
pub(super) fn skip_for(paths: &[PathBuf]) -> Option<Skip> {
    let (id, roots) = setup()?;
    if paths.iter().any(|p| inside(&p.to_string_lossy(), roots)) { return None; }
    let refuse: IClassFactory = Refuse.into();
    unsafe { CoRegisterClassObject(id, &refuse, CLSCTX_INPROC_SERVER, REGCLS_MULTIPLEUSE) }.ok().map(Skip)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_synced_folders_come_from_the_nextcloud_settings() {
        let cfg = "[Accounts]\n0\\Folders\\1\\localPath=C:/Users/Moi/Nextcloud/\n0\\Folders\\1\\targetPath=/\n0\\FoldersWithPlaceholders\\2\\localPath=D:/Travail\nversion=2\n";
        let roots = local_paths(cfg);
        assert_eq!(roots, [r"c:\users\moi\nextcloud", r"d:\travail"]);
        assert!(inside(r"C:\Users\Moi\Nextcloud\Photos\a.jpg", &roots) && inside(r"D:\Travail", &roots));
        assert!(!inside(r"C:\Users\Moi\Nextcloud2\a.jpg", &roots) && !inside(r"C:\Windows\win.ini", &roots));
    }
}
