//! Menus modernes pour les programmes Oxyde : coins arrondis, bordure `bord()`, ombre du système (Windows 11), sombre ou
//! clair selon la charte. Les menus Win32 (`TrackPopupMenu`, classe `#32768`) ont des angles droits et un cadre blanc tant
//! qu'ils ne sont pas « themés » : on les habille à leur création par DWM, sans rien redessiner.
//!
//! Usage : `popup::install()` une fois par fil qui ouvre des menus (le fil d'interface), après `style` initialisé.
use crate::design;
use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Dwm::DwmSetWindowAttribute,
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
    System::Threading::GetCurrentThreadId,
    UI::WindowsAndMessaging::{CWPRETSTRUCT, CallNextHookEx, GetClassNameW, SetWindowsHookExW, UnhookWindowsHookEx, WH_CALLWNDPROCRET, WM_SHOWWINDOW},
};

thread_local! {
    static HOOK: Cell<isize> = const { Cell::new(0) };
}

/// Mode sombre des menus du processus (uxtheme 135 `SetPreferredAppMode`, 136 `FlushMenuThemes`) : à rappeler quand le thème change.
pub fn menu_theme() {
    unsafe {
        let name: Vec<u16> = "uxtheme.dll\0".encode_utf16().collect();
        let m = LoadLibraryW(name.as_ptr());
        if m.is_null() {
            return;
        }
        if let Some(f) = GetProcAddress(m, 135usize as *const u8) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn(i32) -> i32>(f)(if crate::style::style().light() { 3 } else { 2 }); // ForceLight / ForceDark
        }
        if let Some(f) = GetProcAddress(m, 136usize as *const u8) {
            std::mem::transmute::<unsafe extern "system" fn() -> isize, extern "system" fn()>(f)();
        }
    }
}

/// Habille une fenêtre de menu : coins ronds, bordure `bord()`, sombre selon le thème.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide du processus.
pub unsafe fn round(hwnd: HWND) {
    let set = |attr: u32, v: i32| unsafe { DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const _, 4) };
    set(20, (!crate::style::style().light()) as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND : avec l'arrondi, le système pose son ombre
    set(34, design::discret() as i32); // DWMWA_BORDER_COLOR : un contour net détache la fenêtre
}

unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 {
        let m = unsafe { &*(lp as *const CWPRETSTRUCT) };
        if m.message == WM_SHOWWINDOW && m.wParam != 0 {
            let mut cls = [0u16; 8];
            let n = unsafe { GetClassNameW(m.hwnd, cls.as_mut_ptr(), 8) };
            if n == 6 && String::from_utf16_lossy(&cls[..6]) == "#32768" {
                unsafe { round(m.hwnd) };
            }
        }
    }
    unsafe { CallNextHookEx(std::ptr::null_mut(), code, wp, lp) }
}

/// Pose le crochet des menus (`#32768`) sur le fil courant et le mode sombre du processus ; sans effet avant Windows 11.
pub fn install() {
    menu_theme();
    HOOK.with(|h| {
        if h.get() == 0 {
            let id = unsafe { SetWindowsHookExW(WH_CALLWNDPROCRET, Some(hook), std::ptr::null_mut(), GetCurrentThreadId()) };
            h.set(id as isize);
        }
    });
}

/// Retire le crochet (fin du programme, ou changement de fil).
pub fn uninstall() {
    HOOK.with(|h| {
        if h.get() != 0 {
            unsafe { UnhookWindowsHookEx(h.get() as _) };
            h.set(0);
        }
    });
}

