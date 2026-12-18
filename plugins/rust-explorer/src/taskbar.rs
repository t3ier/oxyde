//! L'identité de l'application dans la barre des tâches. Avec l'identité de l'Explorateur de Windows (`Microsoft.Windows.Explorer`),
//! la fenêtre ne se regroupait pas avec le raccourci épinglé de rust-explorer.exe : un second bouton, à l'icône de l'Explorateur
//! de Windows, s'ouvrait à côté. Une identité à nous, portée par le processus, la fenêtre et le raccourci épinglé, les réunit.
use std::path::{Path, PathBuf};
use windows::{
    Win32::{
        Foundation::PROPERTYKEY,
        System::{
            Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, CoInitializeEx, CoTaskMemAlloc, COINIT_APARTMENTTHREADED, IPersistFile, STGM_READ, STGM_READWRITE, StructuredStorage::{PROPVARIANT, PROPVARIANT_0, PROPVARIANT_0_0, PROPVARIANT_0_0_0, PropVariantClear}},
            Variant::VARENUM,
        },
        UI::Shell::{IShellLinkW, PropertiesSystem::{IPropertyStore, SHGetPropertyStoreForWindow}, ShellLink},
    },
    core::{GUID, Interface, PCWSTR, PWSTR},
};

/// Écrit une chaîne dans la propriété `k` (VT_LPWSTR).
fn set_text(store: &IPropertyStore, k: &PROPERTYKEY, text: &str) -> windows::core::Result<()> {
    // SAFETY: appels COM sur des objets et des tampons valides pendant tout l'appel
    unsafe {
        let w: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let mem = CoTaskMemAlloc(w.len() * 2) as *mut u16;
        if mem.is_null() {
            return Err(windows::core::Error::from_hresult(windows::core::HRESULT(0x8007000Eu32 as i32))); // E_OUTOFMEMORY
        }
        std::ptr::copy_nonoverlapping(w.as_ptr(), mem, w.len());
        let v = PROPVARIANT { Anonymous: PROPVARIANT_0 { Anonymous: std::mem::ManuallyDrop::new(PROPVARIANT_0_0 { vt: VARENUM(31), wReserved1: 0, wReserved2: 0, wReserved3: 0, Anonymous: PROPVARIANT_0_0_0 { pwszVal: PWSTR(mem) } }) } };
        let r = store.SetValue(k, &v);
        // la chaîne n'est volontairement pas libérée : la libérer ici faisait planter le démarrage (corruption du tas, 0xC0000374) ;
        // quelques dizaines d'octets, une fois par processus
        r
    }
}

fn get_text(store: &IPropertyStore, k: &PROPERTYKEY) -> String {
    // SAFETY: appels COM sur des objets et des tampons valides pendant tout l'appel
    unsafe {
        let Ok(mut v) = store.GetValue(k) else { return String::new() };
        let a = &v.Anonymous.Anonymous;
        let text = if a.vt.0 == 31 && !a.Anonymous.pwszVal.is_null() { a.Anonymous.pwszVal.to_string().unwrap_or_default() } else { String::new() };
        let _ = PropVariantClear(&mut v);
        text
    }
}

pub const AUMID: &str = "Oxyde.Explorer";
const NAME: &str = "Oxyde Explorateur";

const fn key(pid: u32) -> PROPERTYKEY {
    PROPERTYKEY { fmtid: GUID::from_u128(0x9F4C2855_9F79_4B39_A8D0_E1D42DE1D5F3), pid }
}
const KEY_ID: PROPERTYKEY = key(5);
const KEY_RELAUNCH_COMMAND: PROPERTYKEY = key(2);
const KEY_RELAUNCH_ICON: PROPERTYKEY = key(3);
const KEY_RELAUNCH_NAME: PROPERTYKEY = key(4);

/// Le processus entier porte l'identité (avant toute fenêtre).
pub fn set_process_id() {
    let id: Vec<u16> = AUMID.encode_utf16().chain([0]).collect();
    unsafe { windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr()) };
}

/// La fenêtre porte l'identité et sa commande de relance : un épinglage fait depuis elle ouvre rust-explorer.exe, avec son nom et son
/// icône (les trois relance doivent aller ensemble, sinon Windows les ignore).
pub fn set_window_props(hwnd: isize) {
    // SAFETY: appels COM sur des objets et des tampons valides pendant tout l'appel
    unsafe {
        let Ok(exe) = std::env::current_exe() else { return };
        let Ok(store) = SHGetPropertyStoreForWindow::<IPropertyStore>(windows::Win32::Foundation::HWND(hwnd as *mut _)) else { return };
        let exe = exe.to_string_lossy().into_owned();
        for (k, v) in [(KEY_ID, AUMID.to_string()), (KEY_RELAUNCH_COMMAND, format!("\"{exe}\"")), (KEY_RELAUNCH_ICON, format!("{exe},0")), (KEY_RELAUNCH_NAME, NAME.to_string())] {
            let _ = set_text(&store, &k, &v);
        }
        let _ = store.Commit();
    }
}

fn pinned_dir() -> Option<PathBuf> {
    oxyde_common::paths::appdata(r"Microsoft\Internet Explorer\Quick Launch\User Pinned\TaskBar")
}

/// Le raccourci épinglé qui ouvre déjà rust-explorer.exe reçoit la même identité : sans elle l'épinglage fait avant ce correctif garderait
/// l'ancienne et resterait à côté de la fenêtre. Au mieux : un raccourci illisible est laissé tel quel.
pub fn migrate_pins() {
    let Ok(exe) = std::env::current_exe() else { return };
    let Some(dir) = pinned_dir() else { return };
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    unsafe { let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED); }
    for e in rd.flatten().filter(|e| e.path().extension().is_some_and(|x| x.eq_ignore_ascii_case("lnk"))) {
        let _ = retag(&e.path(), &exe);
    }
}

fn retag(lnk: &Path, exe: &Path) -> Option<()> {
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        let file: IPersistFile = link.cast().ok()?;
        let wide: Vec<u16> = lnk.to_string_lossy().encode_utf16().chain([0]).collect();
        file.Load(PCWSTR(wide.as_ptr()), STGM_READ).ok()?;
        let mut buf = [0u16; 1024];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0)?;
        if !PathBuf::from(String::from_utf16_lossy(&buf[..n])).as_os_str().eq_ignore_ascii_case(exe.as_os_str()) {
            return None; // pas le nôtre
        }
        let store: IPropertyStore = link.cast().ok()?;
        if get_text(&store, &KEY_ID) == AUMID {
            return Some(());
        }
        // rechargé en écriture : le même fichier, rien d'autre ne change
        file.Load(PCWSTR(wide.as_ptr()), STGM_READWRITE).ok()?;
        set_text(&store, &KEY_ID, AUMID).ok()?;
        store.Commit().ok()?;
        file.Save(PCWSTR(wide.as_ptr()), true).ok()?;
        Some(())
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn the_variant_has_the_size_windows_expects() {
        assert_eq!(size_of::<windows::Win32::System::Com::StructuredStorage::PROPVARIANT>(), 24);
    }
}
