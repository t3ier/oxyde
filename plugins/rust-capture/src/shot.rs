//! L'image : copie de l'écran, découpe, presse-papiers, fichier PNG (GDI+), dossier des captures.
use crate::w;
use std::{path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::*, Gdi::*, GdiPlus::*},
    System::{DataExchange::*, SystemInformation::GetLocalTime},
    UI::{Shell::*, WindowsAndMessaging::*},
};

/// Une copie de tout le bureau (tous les écrans) : `(bitmap, x, y, largeur, hauteur)`, x et y étant ceux du bureau virtuel.
pub struct Screen {
    pub dc: HDC,
    pub bmp: HBITMAP,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Drop for Screen {
    fn drop(&mut self) {
        unsafe {
            DeleteDC(self.dc);
            DeleteObject(self.bmp);
        }
    }
}

pub unsafe fn grab() -> Screen {
    let (x, y, w, h) = (GetSystemMetrics(SM_XVIRTUALSCREEN), GetSystemMetrics(SM_YVIRTUALSCREEN), GetSystemMetrics(SM_CXVIRTUALSCREEN), GetSystemMetrics(SM_CYVIRTUALSCREEN));
    let sdc = GetDC(null_mut());
    let dc = CreateCompatibleDC(sdc);
    let bmp = CreateCompatibleBitmap(sdc, w, h);
    SelectObject(dc, bmp);
    BitBlt(dc, 0, 0, w, h, sdc, x, y, SRCCOPY | CAPTUREBLT);
    ReleaseDC(null_mut(), sdc);
    Screen { dc, bmp, x, y, w, h }
}

/// L'aperçu (OXYDE_PREVIEW) : jamais l'écran réel, un faux bureau aux couleurs de la charte.
pub unsafe fn grab_demo() -> Screen {
    use oxyde_common::design as dz;
    let (x, y, w, h) = (80, 80, 1000, 640);
    let sdc = GetDC(null_mut());
    let dc = CreateCompatibleDC(sdc);
    let bmp = CreateCompatibleBitmap(sdc, w, h);
    SelectObject(dc, bmp);
    ReleaseDC(null_mut(), sdc);
    let fill = |r: RECT, c: u32| {
        let b = CreateSolidBrush(c);
        FillRect(dc, &r, b);
        DeleteObject(b);
    };
    fill(RECT { left: 0, top: 0, right: w, bottom: h }, dz::fond_2());
    fill(RECT { left: 60, top: 70, right: 520, bottom: 420 }, dz::fond());
    fill(RECT { left: 560, top: 70, right: 940, bottom: 250 }, dz::info_doux());
    fill(RECT { left: 560, top: 280, right: 940, bottom: 420 }, dz::succes_doux());
    fill(RECT { left: 60, top: 450, right: 940, bottom: 580 }, dz::fond_3());
    Screen { dc, bmp, x, y, w, h }
}

/// Le rectangle `r` (coordonnées de la copie) dans un bitmap à lui.
pub unsafe fn crop(s: &Screen, r: RECT) -> HBITMAP {
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let dc = CreateCompatibleDC(s.dc);
    let bmp = CreateCompatibleBitmap(s.dc, w, h);
    let old = SelectObject(dc, bmp);
    BitBlt(dc, 0, 0, w, h, s.dc, r.left, r.top, SRCCOPY);
    SelectObject(dc, old);
    DeleteDC(dc);
    bmp
}

/// Dans le presse-papiers (le système prend le bitmap : on ne le libère pas).
pub unsafe fn to_clipboard(owner: HWND, bmp: HBITMAP) -> bool {
    // le presse-papiers est souvent tenu un instant par un autre programme : quelques essais avant d'abandonner
    let opened = (0..20).any(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(25));
        }
        OpenClipboard(owner) != 0
    });
    if !opened {
        DeleteObject(bmp);
        return false;
    }
    EmptyClipboard();
    let ok = !SetClipboardData(2 /* CF_BITMAP */, bmp as _).is_null();
    CloseClipboard();
    if !ok {
        DeleteObject(bmp);
    }
    ok
}

/// Le dossier choisi dans les réglages d'Oxyde (`%APPDATA%\rust-capture\folder.txt`), s'il existe ou peut être créé.
fn chosen_folder() -> Option<PathBuf> {
    let f = oxyde_common::paths::appdata(r"rust-capture\folder.txt")?;
    let d = PathBuf::from(std::fs::read_to_string(f).ok()?.trim().trim_matches('"'));
    (d.is_absolute() && (d.is_dir() || std::fs::create_dir_all(&d).is_ok())).then_some(d)
}

pub fn folder() -> PathBuf {
    if let Some(d) = chosen_folder() {
        return d;
    }
    let mut b = [0u16; 260];
    unsafe { SHGetFolderPathW(null_mut(), 0x27 /* CSIDL_MYPICTURES */, null_mut(), 0, b.as_mut_ptr()) };
    let n = b.iter().position(|&c| c == 0).unwrap_or(0);
    let pics = if n > 0 { PathBuf::from(String::from_utf16_lossy(&b[..n])) } else { PathBuf::from(std::env::var_os("USERPROFILE").unwrap_or_default()).join("Pictures") };
    pics.join("Captures d'écran")
}

pub fn open_folder() {
    let d = folder();
    let _ = std::fs::create_dir_all(&d);
    unsafe { ShellExecuteW(null_mut(), w("open").as_ptr(), w(&d.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// GDI+ démarre une fois pour tout le programme.
pub unsafe fn gdip() {
    static GDIP: std::sync::Once = std::sync::Once::new();
    GDIP.call_once(|| {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
    });
}

/// Enregistre en PNG sous « Capture AAAA-MM-JJ HH-MM-SS.png » (un numéro s'ajoute si le nom existe).
pub unsafe fn save_png(bmp: HBITMAP) -> Option<PathBuf> {
    gdip();
    let dir = folder();
    std::fs::create_dir_all(&dir).ok()?;
    let mut t: windows_sys::Win32::Foundation::SYSTEMTIME = std::mem::zeroed();
    GetLocalTime(&mut t);
    let base = format!("Capture {:04}-{:02}-{:02} {:02}-{:02}-{:02}", t.wYear, t.wMonth, t.wDay, t.wHour, t.wMinute, t.wSecond);
    let mut path = dir.join(format!("{base}.png"));
    let mut n = 1;
    while path.exists() {
        n += 1;
        path = dir.join(format!("{base} ({n}).png"));
    }
    let mut g: *mut GpBitmap = null_mut();
    if GdipCreateBitmapFromHBITMAP(bmp, null_mut(), &mut g) != 0 {
        return None;
    }
    // l'encodeur PNG : {557CF406-1A04-11D3-9A73-0000F81EF32E}
    let png = windows_sys::core::GUID { data1: 0x557C_F406, data2: 0x1A04, data3: 0x11D3, data4: [0x9A, 0x73, 0x00, 0x00, 0xF8, 0x1E, 0xF3, 0x2E] };
    let ok = GdipSaveImageToFile(g as *mut GpImage, w(&path.to_string_lossy()).as_ptr(), &png, null()) == 0;
    GdipDisposeImage(g as *mut GpImage);
    ok.then_some(path)
}

pub enum Target {
    Screen,
    Window(HWND),
}

/// Une fenêtre à capturer : celle-ci, ou la première fenêtre ordinaire visible si c'est le bureau, la barre ou nous-mêmes.
unsafe fn usable(mut h: HWND) -> Option<HWND> {
    let plain = |h: HWND| {
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, c.as_mut_ptr(), 64) as usize;
        let c = String::from_utf16_lossy(&c[..n]);
        !matches!(c.as_str(), "Shell_TrayWnd" | "Progman" | "WorkerW" | crate::HOST_CLASS | "Shell_SecondaryTrayWnd")
    };
    if !h.is_null() && IsWindowVisible(h) != 0 && IsIconic(h) == 0 && plain(h) {
        return Some(h);
    }
    // les applications du Store gardent des fenêtres « visibles » mais masquées par le bureau, souvent au-dessus de toutes les autres
    let cloaked = |h: HWND| {
        let mut c = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut c as *mut _ as *mut _, size_of::<u32>() as u32) == 0 && c != 0
    };
    h = GetTopWindow(null_mut());
    while !h.is_null() {
        if IsWindowVisible(h) != 0 && IsIconic(h) == 0 && plain(h) && !cloaked(h) && GetWindowTextLengthW(h) > 0 && GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW == 0 {
            return Some(h);
        }
        h = GetWindow(h, GW_HWNDNEXT);
    }
    None
}

/// Le rectangle à capturer d'emblée (coordonnées de la copie) : tout l'écran, ou le cadre de la fenêtre.
pub unsafe fn target_rect(s: &Screen, t: &Target) -> Option<RECT> {
    let r = match t {
        Target::Screen => RECT { left: 0, top: 0, right: s.w, bottom: s.h },
        Target::Window(h) => {
            let h = usable(*h)?;
            let mut r: RECT = std::mem::zeroed();
            // le cadre visible (sans l'ombre invisible que Windows 11 ajoute autour)
            if DwmGetWindowAttribute(h, DWMWA_EXTENDED_FRAME_BOUNDS as u32, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) != 0 {
                GetWindowRect(h, &mut r);
            }
            RECT { left: (r.left - s.x).max(0), top: (r.top - s.y).max(0), right: (r.right - s.x).min(s.w), bottom: (r.bottom - s.y).min(s.h) }
        }
    };
    (r.right - r.left >= 2 && r.bottom - r.top >= 2).then_some(r)
}
