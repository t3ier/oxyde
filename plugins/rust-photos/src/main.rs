//! rust-photos (Pixel) : visionneuse d'images ultra légère. Une seule fenêtre, WIC pour le décodage (les codecs de Windows),
//! GDI+ pour l'affichage ; aucun service, aucune bibliothèque d'images. `rust-photos.exe <image>` ; sans image, la fenêtre propose d'en ouvrir une.
//!
//! Molette ou + / - : zoom ; glisser : déplacer ; double clic : ajuster / 100 % ; flèches : image précédente / suivante du dossier ;
//! Suppr : corbeille ; Ctrl+C : copier ; F11 ou F : plein écran ; R : tourner ; Ctrl+O : ouvrir ; Ctrl+P : imprimer ; Échap : fermer.
//!
//! Aperçu pour les captures d'écran (OXYDE_PREVIEW) : rien n'est supprimé, aucun réglage n'est écrit, la barre d'outils reste visible.
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod view;
use oxyde_common::{design, design::icon as ic, imgview, style};
use std::{cell::RefCell, mem::{size_of, zeroed}, path::PathBuf, ptr::null, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{HiDpi::GetDpiForWindow, Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

pub(crate) use oxyde_common::wstr::wide as w;

const WM_LOADED: u32 = WM_APP + 1;
/// Taille maximale gardée en mémoire à l'ouverture : 1,5 fois le grand côté de l'écran (entre 2048 et 4096), car des pixels au-delà
/// de ce que l'écran montre coûtent de la mémoire sans rien afficher de plus ; au-delà de 100 % de zoom sur une image plus
/// grande, on la redécode en entier.
pub(crate) fn first_side() -> u32 {
    static S: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *S.get_or_init(|| {
        let side = unsafe { GetSystemMetrics(SM_CXSCREEN).max(GetSystemMetrics(SM_CYSCREEN)) }.max(1) as u32;
        (side * 3 / 2).clamp(2048, 4096)
    })
}
const FULL_SIDE: u32 = 8192; // 8192 x 6144 x 4 octets = 200 Mo : le plafond de la pleine taille (et de la copie)

pub(crate) struct Fonts {
    pub body: HFONT,
    pub strong: HFONT,
    pub caption: HFONT,
    pub icon: HFONT,
    pub big: HFONT,
}

pub(crate) struct App {
    pub hwnd: HWND,
    pub path: PathBuf,
    pub list: Vec<PathBuf>,
    pub at: usize,
    pub img: Option<imgview::Image>,
    pub err: Option<String>,
    pub loading: bool,
    pub gen_: u32,
    pub full: bool, // l'image affichée est déjà la version complète
    pub full_pending: bool,
    /// Le fichier de l'image affichée, et la dernière image quittée (une seule, petite) : revenir en arrière ne redécode pas.
    pub shown: PathBuf,
    pub back: Option<(PathBuf, Option<std::time::SystemTime>, imgview::Image)>,
    pub zoom: f32,
    pub fit: bool,
    pub pan: (f32, f32),
    pub rot: i32,
    pub frame: usize,
    pub alpha: bool,
    pub info: String,
    pub scale: f32,
    pub fonts: Option<Fonts>,
    pub hover: i32,
    pub drag: Option<(i32, i32, (f32, f32))>,
    pub shown_at: u64,
    pub confirm: bool,
    pub toast: Option<(String, u64)>,
    pub fullscreen: Option<(isize, WINDOWPLACEMENT)>,
    pub preview: bool,
    pub tracking: bool,
    /// La barre d'outils se retire après 2,5 s sans mouvement ; un mouvement ou une touche la ramène.
    pub bar_shown: bool,
}

thread_local! { pub(crate) static APP: RefCell<Option<App>> = const { RefCell::new(None) }; }

pub(crate) fn with<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
    APP.with(|a| a.try_borrow_mut().ok().and_then(|mut a| a.as_mut().map(f)))
}

fn now() -> u64 {
    unsafe { windows_sys::Win32::System::SystemInformation::GetTickCount64() }
}

fn main() {
    oxyde_common::guard::install_panic_hook("photos");
    // `args_os` : un nom de fichier que l'Unicode ne sait pas dire ne doit pas arrêter le programme
    let args: Vec<PathBuf> = std::env::args_os().skip(1).map(PathBuf::from).collect();
    unsafe {
        // sa propre identité dans la barre des tâches : elle s'y épingle et s'y regroupe seule
        let id: Vec<u16> = "Oxyde.Pixel\0".encode_utf16().collect();
        windows_sys::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID(id.as_ptr());
    }
    if args.first().is_some_and(|a| a.as_os_str() == "--defaults") {
        view::open_default_apps();
        return;
    }
    let preview = std::env::var_os("OXYDE_PREVIEW").is_some();
    imgview::gdip_start();
    let path = args.into_iter().find(|a| !a.to_string_lossy().starts_with("--"));
    unsafe {
        let hi = GetModuleHandleW(null());
        let cls = w("OxydePhotos");
        oxyde_common::win::Class::new("OxydePhotos", Some(proc)).style(CS_DBLCLKS).icon(oxyde_common::win::app_icon(GetSystemMetrics(SM_CXICON))).register();
        let (sw, sh) = (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN));
        let (ww, wh) = if preview { (1100, 720) } else { ((sw * 3 / 4).clamp(640, 1500), (sh * 3 / 4).clamp(480, 1000)) };
        let hwnd = CreateWindowExW(WS_EX_ACCEPTFILES, cls.as_ptr(), w("Oxyde Pixel").as_ptr(), WS_OVERLAPPEDWINDOW | WS_CLIPCHILDREN, (sw - ww) / 2, (sh - wh) / 2, ww, wh, null_mut(), null_mut(), hi, null());
        APP.with(|a| {
            *a.borrow_mut() = Some(App {
                hwnd, path: PathBuf::new(), list: vec![], at: 0, img: None, err: None, loading: false, gen_: 0, full: false, full_pending: false, shown: PathBuf::new(), back: None, zoom: 1.0, fit: true, pan: (0.0, 0.0), rot: 0, frame: 0, alpha: false, info: String::new(),
                scale: 1.0, fonts: None, hover: -1, drag: None, shown_at: now(), confirm: false, toast: None, fullscreen: None, preview, tracking: false, bar_shown: true,
            })
        });
        oxyde_common::win::set_window_icons(hwnd);
        design::theme_window(hwnd);
        oxyde_common::frame::extend(hwnd); // pas de barre de titre Windows : les infos de l'image montent dans la rangée du haut
        view::rescale(hwnd);
        if let Some(p) = path {
            view::open(p);
        }
        ShowWindow(hwnd, SW_SHOWNORMAL);
        if preview {
            view::preview_state();
        }
        SetTimer(hwnd, 2, 400, None);
        let mut m: MSG = zeroed();
        while GetMessageW(&mut m, null_mut(), 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
}

/// Plein écran : la fenêtre n'a plus ni cadre ni titre (lu sur son style : l'état peut être emprunté).
fn bare(h: HWND) -> bool {
    // SAFETY: simple lecture ; Windows valide le handle.
    unsafe { GetWindowLongW(h, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let m = style::fold_system_change(m, lp); // le thème de Windows a changé : même message que le style d'Oxyde
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            view::paint(h, dc);
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_SIZE => {
            view::resized();
            InvalidateRect(h, null(), 0);
            0
        }
        WM_DPICHANGED => {
            let r = &*(lp as *const RECT);
            SetWindowPos(h, null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            view::rescale(h);
            0
        }
        // en plein écran, pas de rangée du haut qui déplacerait la fenêtre, ni de bord laissé par l'agrandissement
        WM_NCCALCSIZE if bare(h) => 0,
        WM_NCHITTEST if bare(h) => HTCLIENT as LRESULT,
        WM_NCCALCSIZE => { if let Some(r) = oxyde_common::frame::nc_calc(h, wp, lp) { return r; } DefWindowProcW(h, m, wp, lp) }
        WM_NCHITTEST => { if let Some(r) = oxyde_common::frame::nc_hit(h, wp, lp, true, &|_, _| false) { return r; } DefWindowProcW(h, m, wp, lp) }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => { if let Some(r) = oxyde_common::frame::nc_click(h, m, wp) { return r; } DefWindowProcW(h, m, wp, lp) }
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => { oxyde_common::frame::on_mouse(h, m, lp); DefWindowProcW(h, m, wp, lp) }
        WM_GETMINMAXINFO => {
            let mm = &mut *(lp as *mut MINMAXINFO);
            let s = GetDpiForWindow(h) as i32 * 360 / 96;
            mm.ptMinTrackSize = POINT { x: s, y: s * 3 / 4 };
            0
        }
        WM_MOUSEWHEEL => {
            let d = ((wp >> 16) as i16) as f32 / 120.0;
            let mut p = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(h, &mut p);
            view::zoom_by(1.15f32.powf(d), Some((p.x, p.y)));
            0
        }
        WM_LBUTTONDOWN => {
            SetFocus(h);
            view::press((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            0
        }
        WM_LBUTTONUP => {
            view::release((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            0
        }
        WM_LBUTTONDBLCLK => {
            view::double_click((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            0
        }
        WM_MOUSEMOVE => {
            view::moved(h, (lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            0
        }
        0x02A3 => { // WM_MOUSELEAVE
            view::left();
            0
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            SetCursor(LoadCursorW(null_mut(), if with(|a| a.drag.is_some()).unwrap_or(false) { IDC_SIZEALL } else if with(|a| a.hover >= 0).unwrap_or(false) { IDC_HAND } else { IDC_ARROW }));
            1
        }
        WM_KEYDOWN => {
            if view::key(wp as u32) {
                return 0;
            }
            DefWindowProcW(h, m, wp, lp)
        }
        WM_DROPFILES => {
            let hd = wp as HDROP;
            let mut b = vec![0u16; DragQueryFileW(hd, 0, null_mut(), 0) as usize + 1];
            let n = DragQueryFileW(hd, 0, b.as_mut_ptr(), b.len() as u32) as usize;
            if n > 0 {
                view::open(PathBuf::from(String::from_utf16_lossy(&b[..n])));
            }
            DragFinish(hd);
            0
        }
        WM_LOADED => {
            view::loaded(oxyde_common::ui_post::take::<(u32, PathBuf, Result<imgview::Image, String>)>(lp as usize));
            0
        }
        WM_TIMER => {
            view::tick(wp);
            0
        }
        x if x == style::msg() => {
            design::theme_window(h);
            InvalidateRect(h, null(), 0);
            0
        }
        WM_DESTROY => {
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 3 x 2 24-bit BMP: bottom row first, BGR, rows padded to 4 bytes. Pixels (x, y from the top): red, green, blue / white, black, grey.
    fn bmp() -> Vec<u8> {
        let rows: [[[u8; 3]; 3]; 2] = [[[0, 0, 255], [0, 255, 0], [255, 0, 0]], [[255, 255, 255], [0, 0, 0], [128, 128, 128]]];
        let mut px = vec![];
        for r in rows.iter().rev() {
            r.iter().for_each(|p| px.extend(p));
            px.extend([0, 0, 0]); // 9 bytes -> 12
        }
        let mut b = b"BM".to_vec();
        b.extend((54 + px.len() as u32).to_le_bytes());
        b.extend([0u8; 4]);
        b.extend(54u32.to_le_bytes());
        b.extend(40u32.to_le_bytes());
        b.extend(3i32.to_le_bytes());
        b.extend(2i32.to_le_bytes());
        b.extend(1u16.to_le_bytes());
        b.extend(24u16.to_le_bytes());
        b.extend([0u8; 24]);
        b.extend(px);
        b
    }

    #[test]
    fn an_opened_file_takes_its_full_path_and_its_real_name() {
        let d = std::env::temp_dir().join(format!("oxyde-photos-chemin-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("Photo d'été.BMP"), bmp()).unwrap();
        let (path, list, at) = view::locate(d.join("photo d'été.bmp"));
        // le même chemin que dans la liste : sinon l'image supprimée y resterait
        assert_eq!((&path, &path), (&d.join("Photo d'été.BMP"), &list[at]));
        // un chemin relatif serait effacé pour de bon au lieu d'aller à la corbeille
        assert!(view::locate(PathBuf::from("absente.png")).0.is_absolute());
        let _ = std::fs::remove_dir_all(&d);
    }

    #[test]
    fn a_path_longer_than_260_characters_opens() {
        let root = std::env::temp_dir().join(format!("oxyde-photos-long-{}", std::process::id()));
        let d = root.join("dossier".repeat(20)).join("dossier".repeat(20));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.bmp"), bmp()).unwrap();
        assert!(d.as_os_str().len() > 260);
        assert_eq!(view::decode(&d.join("a.bmp"), 4096, true).map(|i| (i.w, i.h)), Ok((3, 2)));
        assert_eq!(view::verbatim(std::path::Path::new(&format!(r"\\serveur\{}", "x".repeat(300)))), PathBuf::from(format!(r"\\?\UNC\serveur\{}", "x".repeat(300))));
        let _ = std::fs::remove_dir_all(&root);
    }

    #[test]
    fn wic_decodes_a_bmp_and_reports_a_broken_file_in_french() {
        let d = std::env::temp_dir().join(format!("oxyde-photos-test-{}", std::process::id()));
        std::fs::create_dir_all(&d).unwrap();
        std::fs::write(d.join("a.bmp"), bmp()).unwrap();
        std::fs::write(d.join("b.jpg"), b"\xff\xd8\xff\xe0 not a jpeg at all").unwrap();
        let img = imgview::decode(&d.join("a.bmp"), 4096, true).expect("WIC lit un BMP");
        assert_eq!((img.w, img.h, img.frames.len()), (3, 2, 1));
        let px = &img.frames[0].px;
        assert_eq!(&px[0..4], &[0, 0, 255, 255]); // red, BGRA
        assert_eq!(&px[12..16], &[255, 255, 255, 255]); // white, second row
        let small = imgview::decode(&d.join("a.bmp"), 2, false).unwrap();
        assert_eq!(small.w.max(small.h), 2); // reduced while decoding
        assert_eq!(small.src_w, 3);
        let e = imgview::decode(&d.join("b.jpg"), 4096, true).err().unwrap();
        assert!(e.contains("illisible") || e.contains("Impossible"), "{e}");
        assert!(imgview::decode(&d.join("absent.png"), 4096, true).err().unwrap().contains("introuvable"));
        let _ = std::fs::remove_dir_all(&d);
    }
}
