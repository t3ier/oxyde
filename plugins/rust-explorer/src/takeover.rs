//! `explorer.exe <dossier>` (un programme qui « ouvre le dossier », un raccourci) crée la fenêtre de l'Explorateur de Windows
//! sans passer par aucun verbe de dossier : rien dans le registre ne le redirige (essayé : open, explore, opennewwindow).
//! Le gardien reprend donc ces fenêtres : dès qu'une fenêtre de l'Explorateur montre un vrai dossier, elle est fermée et le
//! dossier s'ouvre ici. Les lieux sans chemin (Corbeille, Panneau de configuration, résultats de recherche) restent à Windows.
use std::{cell::RefCell, path::PathBuf};
use windows::{core::*, Win32::{System::{Com::*, Variant::VARIANT}, UI::Shell::*}};
use windows_sys::Win32::UI::{Accessibility::SetWinEventHook, WindowsAndMessaging::{GetClassNameW, IsWindow, KillTimer, PostMessageW, SetTimer, WM_CLOSE}};

/// Une fenêtre vient d'apparaître : son dossier n'est connu qu'une fois la navigation faite. On le redemande à ce rythme…
const RETRY_MS: u32 = 150;
/// …et on renonce après ce nombre d'essais (3 s) : c'est un lieu sans chemin, il reste à Windows.
const MAX_TRIES: u32 = 20;

thread_local! {
    /// Fenêtres de l'Explorateur à examiner : (fenêtre, essais faits).
    static PENDING: RefCell<Vec<(isize, u32)>> = const { RefCell::new(Vec::new()) };
    static TIMER: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// Le dossier qu'une adresse de fenêtre du shell désigne ; None pour un lieu virtuel ou un fichier (archive ouverte comme un dossier).
pub(crate) fn folder_of_url(url: &str) -> Option<PathBuf> {
    if !url.to_lowercase().starts_with("file:") { return None; }
    let (wide, mut buf, mut n) = (oxyde_common::wstr::wide(url), [0u16; 2048], 2048u32);
    // SAFETY: tampon et longueur cohérents, adresse terminée par zéro.
    unsafe { PathCreateFromUrlW(PCWSTR(wide.as_ptr()), PWSTR(buf.as_mut_ptr()), &mut n, 0) }.ok()?;
    let p = PathBuf::from(String::from_utf16_lossy(&buf[..(n as usize).min(buf.len())]));
    p.is_dir().then_some(p)
}

/// L'adresse de la fenêtre `hwnd` de l'Explorateur, lue dans la liste des fenêtres du shell ; None tant qu'elle n'y est pas.
unsafe fn url_of(hwnd: isize) -> Option<String> {
    unsafe {
        let sw: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_ALL).ok()?;
        (0..sw.Count().ok()?).find_map(|i| {
            let wb: IWebBrowser2 = sw.Item(&VARIANT::from(i)).ok()?.cast().ok()?;
            (wb.HWND().ok()?.0 == hwnd).then(|| wb.LocationURL().map(|u| u.to_string()).unwrap_or_default())
        })
    }
}

unsafe extern "system" fn shown(_hook: *mut core::ffi::c_void, _event: u32, hwnd: *mut core::ffi::c_void, object: i32, child: i32, _thread: u32, _time: u32) {
    if object != 0 || child != 0 || hwnd.is_null() { return; } // OBJID_WINDOW : la fenêtre elle-même, pas un de ses éléments
    let mut class = [0u16; 32];
    let n = unsafe { GetClassNameW(hwnd, class.as_mut_ptr(), 32) }.max(0) as usize;
    if String::from_utf16_lossy(&class[..n]) != "CabinetWClass" { return; }
    PENDING.with_borrow_mut(|p| if !p.iter().any(|(h, _)| *h == hwnd as isize) { p.push((hwnd as isize, 0)); });
    if TIMER.get() == 0 { TIMER.set(unsafe { SetTimer(std::ptr::null_mut(), 0, RETRY_MS, Some(tick)) }); }
}

unsafe extern "system" fn tick(_hwnd: *mut core::ffi::c_void, _msg: u32, id: usize, _time: u32) {
    let todo = PENDING.take();
    let mut keep = Vec::new();
    for (hwnd, tries) in todo {
        if unsafe { IsWindow(hwnd as _) } == 0 { continue; }
        match unsafe { url_of(hwnd) }.as_deref().and_then(folder_of_url) {
            Some(dir) => {
                if let Ok(exe) = std::env::current_exe() {
                    // notre fenêtre d'abord : si elle ne démarre pas, celle de Windows reste
                    if oxyde_common::exec::gui_command(exe).arg(&dir).spawn().is_ok() { unsafe { PostMessageW(hwnd as _, WM_CLOSE, 0, 0) }; }
                }
            }
            None if tries + 1 < MAX_TRIES => keep.push((hwnd, tries + 1)),
            None => {}
        }
    }
    if keep.is_empty() {
        unsafe { KillTimer(std::ptr::null_mut(), id) };
        TIMER.set(0);
    }
    PENDING.with_borrow_mut(|p| p.extend(keep));
}

/// À appeler sur le thread du gardien (il a une boucle de messages) : surveille l'apparition des fenêtres de l'Explorateur.
pub(crate) unsafe fn install() {
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        // EVENT_OBJECT_SHOW, hors contexte (WINEVENT_OUTOFCONTEXT) : rien n'est injecté dans les autres programmes
        SetWinEventHook(0x8002, 0x8002, std::ptr::null_mut(), Some(shown), 0, 0, 0);
    }
}

#[cfg(test)]
mod tests {
    use super::folder_of_url;

    #[test]
    fn only_a_real_folder_is_taken_from_windows_explorer() {
        let win = std::env::var("SystemRoot").unwrap();
        let url = format!("file:///{}", win.replace('\\', "/"));
        assert_eq!(folder_of_url(&url).map(|p| p.to_string_lossy().to_lowercase()), Some(win.to_lowercase()));
        assert_eq!(folder_of_url(&format!("{url}/Dossier%20absent")), None);
        assert_eq!(folder_of_url(&format!("{url}/notepad.exe")), None, "un fichier n'est pas un dossier");
        for virtual_place in ["", "::{645FF040-5081-101B-9F08-00AA002F954E}", "search-ms:query=x"] {
            assert_eq!(folder_of_url(virtual_place), None, "{virtual_place}");
        }
    }
}
