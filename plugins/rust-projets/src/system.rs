//! Ce qui touche à Windows : icône et notifications à côté de l'horloge, raccourci clavier, presse-papiers, fichiers déposés.
use oxyde_common::{design::icon as ic, wstr::wide};
use std::{path::PathBuf, ptr::{null, null_mut}};
use windows_sys::Win32::Graphics::Gdi::{DeleteObject, HBITMAP};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, SYSTEMTIME},
    Graphics::GdiPlus::*,
    System::{DataExchange::*, Memory::*, SystemInformation::GetLocalTime},
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};

pub const WM_TRAY: u32 = WM_APP + 1;
pub const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
const HOTKEY_ID: i32 = 1;
const CF_DIB: u32 = 8;
const CF_UNICODETEXT: u32 = 13;
const CF_HDROP: u32 = 15;

/// L'instant présent en millisecondes depuis 1970, pour ordonner deux tâches cochées dans la même minute.
pub fn now_ms() -> u64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis() as u64)
}

/// (jour, « HH:MM »), heure du poste.
pub fn now() -> (crate::model::Day, String) {
    // SAFETY: `t` est rempli par l'appel.
    let t: SYSTEMTIME = unsafe {
        let mut t = std::mem::zeroed();
        GetLocalTime(&mut t);
        t
    };
    (crate::model::Day { y: t.wYear as u32, m: t.wMonth as u32, d: t.wDay as u32 }, format!("{:02}:{:02}", t.wHour, t.wMinute))
}

fn tray_data(h: HWND) -> NOTIFYICONDATAW {
    // SAFETY: structure C de champs simples.
    let mut d: NOTIFYICONDATAW = unsafe { std::mem::zeroed() };
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = h;
    d.uID = 1;
    d
}

fn copy_into(dst: &mut [u16], s: &str) {
    let w: Vec<u16> = s.encode_utf16().take(dst.len() - 1).collect();
    dst[..w.len()].copy_from_slice(&w);
    dst[w.len()] = 0;
}

pub fn tray_add(h: HWND) {
    // l'icône posée est nue : la pastille est à remettre
    SHOWN.set(0);
    let mut d = tray_data(h);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = oxyde_common::win::tray_icon();
    copy_into(&mut d.szTip, "Oxyde Pilot");
    // SAFETY: `d` vit pendant les appels. L'ajout échoue aussi quand l'icône est déjà là (« TaskbarCreated » suit également un
    // changement d'échelle).
    ADDED.set(unsafe { Shell_NotifyIconW(NIM_ADD, &d) != 0 || Shell_NotifyIconW(NIM_MODIFY, &d) != 0 });
}

thread_local! {
    static SHOWN: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
    static ADDED: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

/// L'icône avec une pastille quand quelque chose attend aujourd'hui.
pub fn tray_badge(h: HWND, count: usize) {
    // à l'ouverture de session, l'Explorateur est parfois trop occupé pour prendre l'icône : on réessaie à chaque passage
    if !ADDED.get() {
        tray_add(h);
    }
    if SHOWN.replace(count) == count {
        return;
    }
    let mut d = tray_data(h);
    d.uFlags = NIF_ICON | NIF_TIP;
    d.hIcon = oxyde_common::win::tray_icon();
    let made = (count > 0).then(|| crate::badge::icon(d.hIcon, oxyde_common::win::tray_icon_size())).flatten();
    d.hIcon = made.unwrap_or(d.hIcon);
    let tip = if count > 0 { format!("Oxyde Pilot · {count} pour aujourd'hui") } else { "Oxyde Pilot".into() };
    copy_into(&mut d.szTip, &tip);
    // SAFETY: `d` vit pendant l'appel ; l'icône fabriquée a été copiée par le shell.
    unsafe {
        Shell_NotifyIconW(NIM_MODIFY, &d);
        if let Some(icon) = made {
            DestroyIcon(icon);
        }
    }
}

/// Le sélecteur de fichiers de Windows (plusieurs à la fois) ; vide s'il est annulé.
pub fn pick_files(h: HWND) -> Vec<PathBuf> {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let filter: Vec<u16> = "Tous les fichiers\0*.*\0\0".encode_utf16().collect();
    let mut buf = vec![0u16; 32_768];
    // SAFETY: structure C ; le filtre et le tampon vivent pendant l'appel.
    let chosen = unsafe {
        let mut o: OPENFILENAMEW = std::mem::zeroed();
        o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
        (o.hwndOwner, o.lpstrFilter, o.lpstrFile, o.nMaxFile) = (h, filter.as_ptr(), buf.as_mut_ptr(), buf.len() as u32);
        o.Flags = OFN_ALLOWMULTISELECT | OFN_EXPLORER | OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_NOCHANGEDIR;
        GetOpenFileNameW(&mut o) != 0
    };
    if !chosen {
        return vec![];
    }
    // un fichier : son chemin ; plusieurs : le dossier puis les noms
    let parts: Vec<String> = buf.split(|&c| c == 0).take_while(|s| !s.is_empty()).map(String::from_utf16_lossy).collect();
    match parts.split_first() {
        Some((first, [])) => vec![PathBuf::from(first)],
        Some((folder, names)) => names.iter().map(|n| PathBuf::from(folder).join(n)).collect(),
        None => vec![],
    }
}

pub fn tray_remove(h: HWND) {
    // SAFETY: idem.
    unsafe { Shell_NotifyIconW(NIM_DELETE, &tray_data(h)) };
}

/// Une notification Windows ; `false` si elle n'a pas pu partir.
pub fn notify(h: HWND, title: &str, text: &str) -> bool {
    let mut d = tray_data(h);
    d.uFlags = NIF_INFO;
    copy_into(&mut d.szInfoTitle, title);
    copy_into(&mut d.szInfo, text);
    // SAFETY: idem.
    unsafe { Shell_NotifyIconW(NIM_MODIFY, &d) != 0 }
}

/// Le menu du clic droit sur l'icône : 1 ouvrir, 2 quitter.
pub fn tray_menu(h: HWND) -> i32 {
    menu(h, &[(1, "Ouvrir", ic::NEW_WINDOW), (2, "Quitter", ic::CLOSE)])
}

/// Menu contextuel à la position de la souris ; 0 si rien n'est choisi.
pub fn menu(h: HWND, items: &[(u32, &str, &'static str)]) -> i32 {
    let mut pt = POINT { x: 0, y: 0 };
    // SAFETY: `pt` est rempli par l'appel.
    unsafe { GetCursorPos(&mut pt) };
    menu_at(h, items, pt, &[], 0)
}

/// Le même menu à un point donné de l'écran ; `images` remplace des icônes (détruites ici), `current` met un choix en gras.
pub fn menu_at(h: HWND, items: &[(u32, &str, &'static str)], pt: POINT, images: &[(u32, HBITMAP)], current: u32) -> i32 {
    // SAFETY: le menu est créé, suivi et détruit ici ; `pt` est rempli par l'appel.
    unsafe {
        let m = CreatePopupMenu();
        for (id, label, _) in items {
            AppendMenuW(m, MF_STRING, *id as usize, wide(label).as_ptr());
        }
        oxyde_common::cmenu::glyphs(&items.iter().map(|(id, _, g)| (*id, *g)).collect::<Vec<_>>());
        for (id, image) in images {
            let mut info: MENUITEMINFOW = std::mem::zeroed();
            info.cbSize = size_of::<MENUITEMINFOW>() as u32;
            info.fMask = MIIM_BITMAP;
            info.hbmpItem = *image;
            SetMenuItemInfoW(m, *id, 0, &info);
        }
        if current != 0 {
            SetMenuDefaultItem(m, current, 0);
        }
        SetForegroundWindow(h);
        let id = oxyde_common::cmenu::track(h, m, pt, &|_, _, _| {});
        DestroyMenu(m);
        for (_, image) in images {
            DeleteObject(*image as _);
        }
        id
    }
}

/// Ctrl+H ouvre la fenêtre sur la recherche, depuis n'importe quel programme. `false` si un autre programme l'a déjà pris.
pub fn set_hotkey(h: HWND, on: bool) -> bool {
    // SAFETY: fenêtre du fil appelant.
    unsafe {
        UnregisterHotKey(h, HOTKEY_ID);
        !on || RegisterHotKey(h, HOTKEY_ID, MOD_CONTROL | MOD_NOREPEAT, b'H' as u32) != 0
    }
}

pub fn shell_open(target: &str) -> bool {
    // SAFETY: les chaînes vivent pendant l'appel.
    let r = unsafe { ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(target).as_ptr(), null(), null(), SW_SHOWNORMAL) };
    r as usize > 32
}

/// Les fichiers d'un `HDROP` (dépôt à la souris ou copie dans l'Explorateur).
///
/// # Safety
/// `drop` doit être un `HDROP` vivant.
pub unsafe fn dropped(drop: HDROP) -> Vec<PathBuf> {
    // SAFETY: garanti par l'appelant ; chaque tampon a la taille demandée par le système.
    unsafe {
        let n = DragQueryFileW(drop, u32::MAX, null_mut(), 0);
        (0..n)
            .map(|i| {
                let len = DragQueryFileW(drop, i, null_mut(), 0) as usize;
                let mut b = vec![0u16; len + 1];
                DragQueryFileW(drop, i, b.as_mut_ptr(), b.len() as u32);
                PathBuf::from(String::from_utf16_lossy(&b[..len]))
            })
            .collect()
    }
}

pub enum Pasted {
    Files(Vec<PathBuf>),
    /// Une image du presse-papiers, enregistrée dans ce fichier temporaire.
    Image(PathBuf),
    /// Du texte, ou rien : le collage ordinaire s'applique.
    Other,
}

pub fn pasted(h: HWND, stamp: &str) -> Pasted {
    // SAFETY: le presse-papiers est ouvert puis fermé ici ; les données ne sont lues que pendant ce temps.
    unsafe {
        if OpenClipboard(h) == 0 {
            return Pasted::Other;
        }
        let out = if IsClipboardFormatAvailable(CF_HDROP) != 0 {
            Pasted::Files(dropped(GetClipboardData(CF_HDROP) as HDROP))
        } else if IsClipboardFormatAvailable(CF_UNICODETEXT) == 0 && IsClipboardFormatAvailable(CF_DIB) != 0 {
            let path = std::env::temp_dir().join(format!("Capture {stamp}.png"));
            if save_dib(GetClipboardData(CF_DIB), &path) { Pasted::Image(path) } else { Pasted::Other }
        } else {
            Pasted::Other
        };
        CloseClipboard();
        out
    }
}

/// # Safety
/// `handle` est un bloc `CF_DIB` du presse-papiers ouvert.
unsafe fn save_dib(handle: *mut core::ffi::c_void, path: &std::path::Path) -> bool {
    const PNG: windows_sys::core::GUID = windows_sys::core::GUID::from_u128(0x557cf406_1a04_11d3_9a73_0000f81ef32e);
    // SAFETY: l'en-tête est au début du bloc ; les pixels le suivent, après les masques ou la palette.
    unsafe {
        let p = GlobalLock(handle) as *const u8;
        if p.is_null() {
            return false;
        }
        let header = &*(p as *const windows_sys::Win32::Graphics::Gdi::BITMAPINFOHEADER);
        let palette = if header.biBitCount <= 8 { if header.biClrUsed == 0 { 1u32 << header.biBitCount } else { header.biClrUsed } } else { header.biClrUsed };
        let masks = if header.biSize == 40 && header.biCompression == 3 { 12 } else { 0 };
        let bits = p.add((header.biSize + masks + palette * 4) as usize);
        let mut bmp: *mut GpBitmap = null_mut();
        let made = GdipCreateBitmapFromGdiDib(p as *const _, bits as *mut _, &mut bmp) == Ok;
        let saved = made && GdipSaveImageToFile(bmp as *mut GpImage, wide(&path.to_string_lossy()).as_ptr(), &PNG, null()) == Ok;
        if !bmp.is_null() {
            GdipDisposeImage(bmp as *mut GpImage);
        }
        GlobalUnlock(handle);
        saved
    }
}

pub fn gdiplus_start() {
    let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
    let mut token = 0usize;
    // SAFETY: structures vivantes pendant l'appel ; GDI+ reste démarré jusqu'à la fin du programme.
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}
