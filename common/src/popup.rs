//! Menus modernes pour les programmes Oxyde : coins arrondis, bordure `bord()`, ombre du système (Windows 11), sombre ou
//! clair selon la charte. Les menus Win32 (`TrackPopupMenu`, classe `#32768`) ont des angles droits et un cadre blanc tant
//! qu'ils ne sont pas « themés » : on les habille à leur création par DWM, sans rien redessiner.
//!
//! Usage : `popup::install()` une fois par fil qui ouvre des menus (le fil d'interface), après `style` initialisé.
use crate::design;
use std::cell::Cell;
use windows_sys::Win32::Graphics::Gdi::{BITMAPINFO, BITMAPINFOHEADER, CreateCompatibleDC, CreateDIBSection, CreateFontW, DIB_RGB_COLORS, DeleteDC, DeleteObject, DrawTextW, GetDC, HBITMAP, ReleaseDC, SelectObject, SetBkMode, SetTextColor, DT_CENTER, DT_NOPREFIX, DT_SINGLELINE, DT_VCENTER, TRANSPARENT};
use windows_sys::Win32::Foundation::RECT;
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
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
    set(34, design::bord() as i32); // DWMWA_BORDER_COLOR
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

/// Une icône de la charte (`design::icon::*`) en bitmap 32 bits à alpha prémultiplié, de `px` pixels, de la couleur `color`
/// (COLORREF) : l'image d'un élément de menu natif (`MIIM_BITMAP`). À libérer avec `DeleteObject` après le menu.
pub fn glyph_bitmap(glyph: &str, px: i32, color: u32) -> HBITMAP {
    unsafe {
        let screen = GetDC(std::ptr::null_mut());
        let dc = CreateCompatibleDC(screen);
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px, biHeight: -px, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = std::ptr::null_mut();
        let bmp = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &mut bits, std::ptr::null_mut(), 0);
        ReleaseDC(std::ptr::null_mut(), screen);
        if bmp.is_null() || bits.is_null() {
            DeleteDC(dc);
            return std::ptr::null_mut();
        }
        let old = SelectObject(dc, bmp as _);
        let face: Vec<u16> = crate::style::icon_face().encode_utf16().chain([0]).collect();
        // la police est un peu plus petite que la case : le glyphe Segoe Fluent occupe toute sa boîte
        let font = CreateFontW(-(px * 15 / 16), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 3 /* ANTIALIASED_QUALITY : pas de ClearType sur de l'alpha */, 0, face.as_ptr());
        let of = SelectObject(dc, font as _);
        SetBkMode(dc, TRANSPARENT as i32);
        SetTextColor(dc, 0x00FF_FFFF); // blanc sur fond noir : la couverture du glyphe
        let g: Vec<u16> = glyph.encode_utf16().collect();
        let mut r = RECT { left: 0, top: 0, right: px, bottom: px };
        DrawTextW(dc, g.as_ptr(), g.len() as i32, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        SelectObject(dc, of);
        DeleteObject(font as _);
        SelectObject(dc, old);
        DeleteDC(dc);
        let (cr, cg, cb) = (color & 255, color >> 8 & 255, color >> 16 & 255);
        for p in std::slice::from_raw_parts_mut(bits as *mut u32, (px * px) as usize) {
            let a = (*p & 255).max(*p >> 8 & 255).max(*p >> 16 & 255); // couverture
            *p = a << 24 | (cr * a / 255) << 16 | (cg * a / 255) << 8 | (cb * a / 255);
        }
        bmp
    }
}
