//! The UI look shared by the Oxyde programs: one style, Fluent (Windows 11), following the system (or forced) light/dark mode.
//! Programs re-read the settings files at most once a second and repaint at once on the broadcast `msg()` sends.
use crate::guard::LockExt;
use std::{
    path::PathBuf,
    sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed},
};
use windows_sys::Win32::UI::WindowsAndMessaging::{HWND_BROADCAST, PostMessageW, RegisterWindowMessageW};

/// The one style. Kept as a handle so `style().light()` reads the current light/dark theme.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Style;

impl Style {
    /// Dark text on a light background.
    pub fn light(self) -> bool {
        system_theme().0
    }
}

fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// Drops the cached theme so the next read asks the registry / files again (on the "theme changed" broadcast).
pub fn reload() {
    refresh_system_theme();
}

pub fn style() -> Style {
    Style
}


/// The broadcast message a window gets when the style changed: call `reload()` and repaint.
pub fn msg() -> u32 {
    static M: AtomicU32 = AtomicU32::new(0);
    match M.load(Relaxed) {
        0 => {
            let n: Vec<u16> = "OxydeStyleChanged\0".encode_utf16().collect();
            let m = unsafe { RegisterWindowMessageW(n.as_ptr()) };
            M.store(m, Relaxed);
            m
        }
        m => m,
    }
}

/// Colours of the current theme, as COLORREF (0x00BBGGRR) like GDI wants them.
#[derive(Clone, Copy)]
pub struct Pal {
    pub bg: u32,
    pub line: u32,
    pub hover: u32,
    pub active: u32,
    pub accent: u32,
    pub text: u32,
    pub dim: u32,
}

pub const fn rgb(r: u8, g: u8, b: u8) -> u32 {
    r as u32 | (g as u32) << 8 | (b as u32) << 16
}


// ---- Fluent Design (Windows 11): colours follow the system's app theme and accent colour -------------------------------

/// The display theme of every Oxyde program: follow Windows (default), or force light or dark.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ThemeMode {
    System,
    Light,
    Dark,
}

impl ThemeMode {
    /// "system" / "light" / "dark" (or the French words), anything else = None.
    pub fn parse(s: &str) -> Option<ThemeMode> {
        match s.trim().to_lowercase().as_str() {
            "system" | "systeme" | "système" | "" => Some(ThemeMode::System),
            "light" | "clair" => Some(ThemeMode::Light),
            "dark" | "sombre" => Some(ThemeMode::Dark),
            _ => None,
        }
    }
    pub fn name(self) -> &'static str {
        match self {
            ThemeMode::System => "system",
            ThemeMode::Light => "light",
            ThemeMode::Dark => "dark",
        }
    }
}

fn theme_file() -> Option<PathBuf> {
    crate::paths::program_data(r"Oxyde\theme.txt")
}

/// The mode saved in %ProgramData%\Oxyde\theme.txt (System when the file is missing or unreadable).
pub fn theme_mode() -> ThemeMode {
    theme_file().and_then(|f| std::fs::read_to_string(f).ok()).and_then(|t| ThemeMode::parse(&t)).unwrap_or(ThemeMode::System)
}

/// Saves the mode and tells every Oxyde window to repaint (they also re-read the file at most once a second).
pub fn set_theme_mode(m: ThemeMode) {
    if let Some(f) = theme_file() {
        crate::guard::ResultExt::log_err(crate::atomic::save(&f, m.name()), "oxyde", "thème");
    }
    refresh_system_theme();
    unsafe { PostMessageW(HWND_BROADCAST, msg(), 0, 0) };
}

/// Forgets the cached system theme so the next read asks the registry again.
fn refresh_system_theme() {
    SYSTEM_AT.store(0, Relaxed);
}

static SYSTEM_AT: AtomicU64 = AtomicU64::new(0);

/// What the system says: (apps use the light theme, accent colour as COLORREF).
fn system_theme() -> (bool, u32) {
    static CACHE: std::sync::Mutex<(bool, u32)> = std::sync::Mutex::new((false, rgb(0, 120, 212)));
    let mut c = CACHE.lock_safe();
    if now_ms().saturating_sub(SYSTEM_AT.load(Relaxed)) > 1000 {
        // priority: OXYDE_THEME=light|dark (this process only, to look at both without switching anything) > %ProgramData%\Oxyde\theme.txt
        // (the choice made in the Oxyde application, followed by every Oxyde program) > Windows
        c.0 = match std::env::var("OXYDE_THEME").ok().as_deref().and_then(ThemeMode::parse).filter(|m| *m != ThemeMode::System).or_else(|| Some(theme_mode()).filter(|m| *m != ThemeMode::System)) {
            Some(ThemeMode::Light) => true,
            Some(_) => false,
            None => crate::reg::get_dword(r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize", "AppsUseLightTheme") == Some(1),
        };
        // DWM AccentColor is 0xAABBGGRR, the same channel order as a COLORREF
        c.1 = crate::reg::get_dword(r"HKCU\Software\Microsoft\Windows\DWM", "AccentColor").map_or(rgb(0, 120, 212), |v| v & 0x00FF_FFFF);
        SYSTEM_AT.store(now_ms(), Relaxed);
    }
    (c.0, c.1)
}

/// Windows switched its light/dark mode or accent colour: the system broadcasts WM_SETTINGCHANGE with "ImmersiveColorSet".
/// Returns `style::msg()` for that message (after dropping the one-second theme cache) and `m` unchanged for any other,
/// so a window procedure can write `let m = style::fold_system_change(m, lp);` and handle both the same way.
pub fn fold_system_change(m: u32, lp: isize) -> u32 {
    const WM_SETTINGCHANGE: u32 = 0x001A;
    if m != WM_SETTINGCHANGE || lp == 0 {
        return m;
    }
    let p = lp as *const u16;
    let want: Vec<u16> = "ImmersiveColorSet".encode_utf16().collect();
    // the string is NUL-terminated and sent by Windows; compare at most its expected length plus the terminator
    let same = (0..=want.len()).all(|i| unsafe { *p.add(i) } == want.get(i).copied().unwrap_or(0));
    if same {
        refresh_system_theme();
        msg()
    } else {
        m
    }
}


/// The Oxyde charter palette (docs/CHARTE.md), one per theme. The system accent colour is not used:
/// the "accent" is the anthracite, orange is for keyboard focus and progress only (`design::orange()`).
/// Window background = fond-2 in light (cards are white), fond in dark (cards are fond-2, see `card()`).
fn fluent_pal() -> &'static Pal {
    use crate::design::tok::{DARK, LIGHT};
    static LIGHT_PAL: std::sync::OnceLock<Pal> = std::sync::OnceLock::new();
    static DARK_PAL: std::sync::OnceLock<Pal> = std::sync::OnceLock::new();
    if system_theme().0 {
        LIGHT_PAL.get_or_init(|| Pal { bg: LIGHT.fond_2, line: LIGHT.bord, hover: LIGHT.fond_3, active: LIGHT.bord, accent: LIGHT.anthracite, text: LIGHT.texte, dim: LIGHT.atone })
    } else {
        DARK_PAL.get_or_init(|| Pal { bg: DARK.fond, line: DARK.bord, hover: DARK.fond_3, active: DARK.bord, accent: DARK.anthracite, text: DARK.texte, dim: DARK.atone })
    }
}
pub fn pal() -> &'static Pal {
    fluent_pal()
}

/// A raised surface (a card, a tile): the charter's white in light, fond-2 in dark.
pub fn card() -> u32 {
    if style().light() { crate::design::tok::LIGHT.fond } else { crate::design::tok::DARK.fond_2 }
}

/// Text and glyphs drawn on an accent fill (the charter's "sur anthracite").
pub fn on_accent() -> u32 {
    if style().light() { crate::design::tok::LIGHT.sur_anthracite } else { crate::design::tok::DARK.sur_anthracite }
}


/// `a` moved toward `b` by `t` (0..1), per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t.clamp(0.0, 1.0)).round() as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

fn font_file(name: &str) -> bool {
    std::env::var_os("WINDIR").is_some_and(|w| PathBuf::from(w).join("Fonts").join(name).is_file())
}

/// Manrope (SIL OFL), embedded in the executable and loaded privately into the process
/// (nothing is installed). Regular and a semibold (Manrope at wght 560, filed as the "Bold" face): GDI maps every weight >= 600 on it, so no synthetic bold ever appears.
/// Falls back on the system font when the load fails.
fn manrope() -> bool {
    static F: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *F.get_or_init(|| {
        use windows_sys::Win32::Graphics::Gdi::AddFontMemResourceEx;
        let faces: [&[u8]; 2] = [include_bytes!("../assets/fonts/Manrope-Regular.ttf"), include_bytes!("../assets/fonts/Manrope-Bold.ttf")];
        faces.iter().all(|f| {
            let mut n = 0u32; // Windows writes the number of fonts installed here
            !unsafe { AddFontMemResourceEx(f.as_ptr() as *const _, f.len() as u32, std::ptr::null(), std::ptr::addr_of_mut!(n)) }.is_null()
        })
    })
}

/// The proportional UI font (all sizes): Manrope, else Segoe UI Variable / Segoe UI.
pub fn sans_face() -> &'static str {
    static F: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    F.get_or_init(|| if manrope() { "Manrope" } else if font_file("SegUIVar.ttf") { "Segoe UI Variable Text" } else { "Segoe UI" })
}

/// Titles from 20 px up: same face as the text.
pub fn display_sans_face() -> &'static str { sans_face() }

/// Captions up to 12 px: same face as the text.
pub fn small_sans_face() -> &'static str { sans_face() }

/// The icon font: Segoe Fluent Icons (Windows 11, same code points) or Segoe MDL2 Assets.
pub fn icon_face() -> &'static str {
    static F: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    F.get_or_init(|| if font_file("SegoeIcons.ttf") { "Segoe Fluent Icons" } else { "Segoe MDL2 Assets" })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn theme_mode_words() {
        use ThemeMode::*;
        assert_eq!(ThemeMode::parse("Dark\r\n"), Some(Dark));
        assert_eq!(ThemeMode::parse("clair"), Some(Light));
        assert_eq!(ThemeMode::parse(""), Some(System));
        assert_eq!(ThemeMode::parse("sombre"), Some(Dark));
        assert_eq!(ThemeMode::parse("bleu"), None);
    }

    #[test]
    fn ui_font_is_manrope_or_its_segoe_fallback() {
        // the charter's face is the embedded Manrope; Segoe UI only if loading it failed
        for f in [sans_face(), display_sans_face(), small_sans_face()] {
            assert!(f == "Manrope" || f.starts_with("Segoe UI"), "{f}");
        }
    }

    #[test]
    fn mix_is_per_channel() {
        assert_eq!(mix(rgb(0, 0, 0), rgb(200, 100, 50), 0.5), rgb(100, 50, 25));
    }

    #[test]
    fn only_the_immersive_color_broadcast_becomes_a_theme_change() {
        let on: Vec<u16> = "ImmersiveColorSet\0".encode_utf16().collect();
        let other: Vec<u16> = "intl\0".encode_utf16().collect();
        let longer: Vec<u16> = "ImmersiveColorSetX\0".encode_utf16().collect();
        assert_eq!(fold_system_change(0x001A, on.as_ptr() as isize), msg());
        assert_eq!(fold_system_change(0x001A, other.as_ptr() as isize), 0x001A);
        assert_eq!(fold_system_change(0x001A, longer.as_ptr() as isize), 0x001A);
        assert_eq!(fold_system_change(0x001A, 0), 0x001A); // SPI_ values carry no string
        assert_eq!(fold_system_change(0x000F, on.as_ptr() as isize), 0x000F);
    }
}
