//! Inscription des classes de fenêtre : le même `WNDCLASSW` n'est plus recopié dans chaque programme.
use crate::wstr::wide;
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HINSTANCE, HWND},
    Graphics::Gdi::HBRUSH,
    System::LibraryLoader::GetModuleHandleW,
    UI::HiDpi::{GetDpiForSystem, GetDpiForWindow, GetSystemMetricsForDpi},
    UI::WindowsAndMessaging::{HICON, ICON_BIG, ICON_SMALL, IDC_ARROW, IMAGE_ICON, LR_DEFAULTCOLOR, LR_SHARED, LoadCursorW, LoadImageW, RegisterClassW, SM_CXICON, SM_CXSMICON, SendMessageW, WM_SETICON, WNDCLASSW, WNDPROC},
};

/// L'icône de l'exécutable (ressource 1 de `app.rc`) à `size` pixels ; nulle si l'exe n'en a pas. Partagée : rien à libérer.
pub fn app_icon(size: i32) -> HICON {
    // SAFETY: l'identifiant de ressource 1 se passe comme pointeur (MAKEINTRESOURCE) ; le module est celui de l'exe.
    unsafe { LoadImageW(GetModuleHandleW(null()), 1 as *const u16, IMAGE_ICON, size, size, LR_DEFAULTCOLOR | LR_SHARED) as HICON }
}

/// Le côté de l'icône de la zone de notification (16 à 100 %, 20 à 125 %, 24 à 150 %…) : le shell la dessine à cette taille, une
/// image de 16 px agrandie par Windows est floue.
pub fn tray_icon_size() -> i32 {
    // SAFETY: simples lectures des métriques du système.
    unsafe { GetSystemMetricsForDpi(SM_CXSMICON, GetDpiForSystem()) }
}

/// L'icône de l'exe à la taille de la zone de notification.
pub fn tray_icon() -> HICON {
    app_icon(tray_icon_size())
}

/// Pose les deux icônes de l'exe sur la fenêtre, aux tailles de son écran : la grande (barre des tâches, Alt+Tab) et la petite
/// (aperçu de la barre des tâches, coin de la fenêtre). Sans la petite, l'aperçu n'a pas d'icône.
pub fn set_window_icons(hwnd: HWND) {
    // SAFETY: fenêtre du thread appelant ; les icônes sont partagées et vivent autant que le processus.
    unsafe {
        let dpi = match GetDpiForWindow(hwnd) { 0 => 96, d => d };
        for (kind, metric) in [(ICON_BIG, SM_CXICON), (ICON_SMALL, SM_CXSMICON)] {
            let ic = app_icon(GetSystemMetricsForDpi(metric, dpi));
            if !ic.is_null() { SendMessageW(hwnd, WM_SETICON, kind as usize, ic as isize); }
        }
    }
}

/// Une classe de fenêtre : curseur flèche, ni icône ni fond tant qu'on n'en donne pas.
pub struct Class<'a> {
    name: &'a str,
    proc: WNDPROC,
    style: u32,
    icon: HICON,
    cursor: *const u16,
    background: HBRUSH,
}

impl<'a> Class<'a> {
    pub fn new(name: &'a str, proc: WNDPROC) -> Self {
        Class { name, proc, style: 0, icon: null_mut(), cursor: IDC_ARROW, background: null_mut() }
    }
    /// Styles de classe (`CS_DBLCLKS`, `CS_DROPSHADOW`…).
    pub fn style(mut self, style: u32) -> Self {
        self.style = style;
        self
    }
    pub fn icon(mut self, icon: HICON) -> Self {
        self.icon = icon;
        self
    }
    /// Un curseur système (`IDC_CROSS`…) à la place de la flèche.
    pub fn cursor(mut self, cursor: *const u16) -> Self {
        self.cursor = cursor;
        self
    }
    pub fn background(mut self, brush: HBRUSH) -> Self {
        self.background = brush;
        self
    }

    /// Inscrit la classe et renvoie l'instance du module, à passer à `CreateWindowExW`. Une classe déjà inscrite
    /// (deuxième ouverture d'une fenêtre) fait échouer l'appel sans conséquence : la première inscription reste valable.
    pub fn register(self) -> HINSTANCE {
        let name = wide(self.name);
        // SAFETY: `name` vit pendant l'appel et Windows copie le nom de classe ; les autres champs sont des handles ou nuls.
        unsafe {
            let hi = GetModuleHandleW(null());
            let wc = WNDCLASSW {
                style: self.style,
                lpfnWndProc: self.proc,
                hInstance: hi,
                hIcon: self.icon,
                hCursor: LoadCursorW(null_mut(), self.cursor),
                hbrBackground: self.background,
                lpszClassName: name.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
            hi
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::{Foundation::{HWND, LPARAM, LRESULT, WPARAM}, UI::WindowsAndMessaging::{DefWindowProcW, GetClassInfoW}};

    unsafe extern "system" fn proc(h: HWND, m: u32, w: WPARAM, l: LPARAM) -> LRESULT {
        // SAFETY: simple renvoi au traitement par défaut.
        unsafe { DefWindowProcW(h, m, w, l) }
    }

    #[test]
    fn a_registered_class_is_found_and_registering_twice_is_harmless() {
        let hi = Class::new("OxydeTestClasse", Some(proc)).register();
        Class::new("OxydeTestClasse", Some(proc)).register();
        let mut wc: WNDCLASSW = unsafe { std::mem::zeroed() };
        assert_ne!(unsafe { GetClassInfoW(hi, wide("OxydeTestClasse").as_ptr(), &mut wc) }, 0);
    }
}
