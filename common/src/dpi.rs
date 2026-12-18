//! Échelle d'affichage : pixels par px logique (1,0 à 96 DPI). Les programmes Oxyde déclarent leur sensibilité au DPI
//! (manifeste ou `SetProcessDPIAware`) : l'échelle système est celle de l'écran principal, celle d'une fenêtre suit son écran.
use windows_sys::Win32::{Foundation::HWND, UI::HiDpi::{GetDpiForSystem, GetDpiForWindow}};

/// L'échelle du système.
pub fn system_scale() -> f32 {
    // SAFETY: appel sans pointeur.
    (unsafe { GetDpiForSystem() }.max(96)) as f32 / 96.0
}

/// L'échelle de l'écran où se trouve la fenêtre (celle du système si le handle est invalide).
pub fn window_scale(hwnd: HWND) -> f32 {
    // SAFETY: Windows valide le handle lui-même ; 0 est traité plus bas.
    let dpi = unsafe { GetDpiForWindow(hwnd) };
    if dpi == 0 { system_scale() } else { dpi as f32 / 96.0 }
}

#[cfg(test)]
mod tests {
    #[test]
    fn scales_are_never_below_one() {
        assert!(super::system_scale() >= 1.0);
        assert!(super::window_scale(std::ptr::null_mut()) >= 1.0);
    }
}
