//! Cadre commun des fenêtres Oxyde (Oxyde, installeur, gestionnaire des tâches, Photos) : la zone cliente remonte jusqu'en haut de
//! la fenêtre, comme dans Fichiers ; il n'y a plus de barre de titre Windows (ni icône ni titre) : les infos de l'application
//! (nom, titre de page, recherche) sont dans la rangée du haut, à gauche des trois boutons que Windows continue de dessiner et
//! de gérer (survol, agrandir, fermer, dispositions d'écran). Charte : « Barre de titre ».
//!
//! Les trois boutons sont dessinés ici (comme dans Fichiers : 46 × 40, Fermer devient rouge) et répondent à `WM_NCHITTEST` par
//! `HTMINBUTTON` / `HTMAXBUTTON` / `HTCLOSE`, donc Windows fait le reste (action, dispositions d'écran).
//!
//! Dans la procédure de fenêtre : `WM_NCCALCSIZE` → [`nc_calc`], `WM_NCHITTEST` → [`nc_hit`] ; souris → [`on_mouse`] ; à la fin du dessin → [`paint_buttons`] ; après `theme_window` : [`extend`].
#![allow(unsafe_op_in_unsafe_fn)]
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Dwm::DwmExtendFrameIntoClientArea,
    UI::{
        Controls::MARGINS,
        HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi},
        WindowsAndMessaging::*,
    },
};

/// Hauteur de la rangée du haut en pixels logiques : celle des boutons de fenêtre de Windows 11 (32) et un peu d'air.
pub const H_CAPTION: i32 = 40;

fn dpi(hwnd: HWND) -> i32 {
    let d = unsafe { GetDpiForWindow(hwnd) } as i32;
    if d > 0 { d } else { 96 }
}

/// Épaisseur du cadre de redimensionnement, en pixels.
unsafe fn border(hwnd: HWND) -> i32 {
    let d = dpi(hwnd);
    GetSystemMetricsForDpi(SM_CYFRAME, d as u32) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, d as u32)
}

/// À appeler une fois la fenêtre créée (après `theme_window`) : la zone cliente couvre la barre de titre.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn extend(hwnd: HWND) {
    let m = MARGINS { cxLeftWidth: 0, cxRightWidth: 0, cyTopHeight: 1 /* 1 px de verre : le reste est peint par l'application (le texte GDI y serait transparent) */, cyBottomHeight: 0 };
    DwmExtendFrameIntoClientArea(hwnd, &m);
    SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
}

/// Ramène la zone cliente à `w` × `h` pixels.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn fit_client(hwnd: HWND, w: i32, h: i32) {
    let (mut c, mut r): (RECT, RECT) = std::mem::zeroed();
    GetClientRect(hwnd, &mut c);
    GetWindowRect(hwnd, &mut r);
    let (dw, dh) = (w - (c.right - c.left), h - (c.bottom - c.top));
    if dw != 0 || dh != 0 {
        SetWindowPos(hwnd, std::ptr::null_mut(), 0, 0, r.right - r.left + dw, r.bottom - r.top + dh, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// `WM_NCCALCSIZE` : la zone cliente commence tout en haut (agrandie, au bord de l'écran moins le cadre).
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn nc_calc(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if wp == 0 { return None; }
    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
    let top = p.rgrc[0].top;
    let r = DefWindowProcW(hwnd, WM_NCCALCSIZE, wp, lp);
    p.rgrc[0].top = top + if IsZoomed(hwnd) != 0 { border(hwnd) } else { 0 };
    Some(r)
}

/// Largeur d'un bouton de fenêtre, en pixels logiques.
pub const BUTTON_W: i32 = 46;
const BTN_W: i32 = BUTTON_W;

thread_local! { static HOT: std::cell::Cell<i32> = const { std::cell::Cell::new(-1) }; }

/// Les boutons présents (selon le style de la fenêtre) : 0 réduire, 1 agrandir, 2 fermer.
unsafe fn present(hwnd: HWND) -> [bool; 3] {
    let st = GetWindowLongW(hwnd, GWL_STYLE) as u32;
    [st & WS_MINIMIZEBOX != 0, st & WS_MAXIMIZEBOX != 0, true]
}

/// Rectangles des boutons (coordonnées client), `None` pour ceux qui n'existent pas.
unsafe fn rects(hwnd: HWND) -> [Option<RECT>; 3] {
    let mut c: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut c);
    let (w, h) = (BTN_W * dpi(hwnd) / 96, H_CAPTION * dpi(hwnd) / 96);
    let have = present(hwnd);
    let n = have.iter().filter(|b| **b).count() as i32;
    let mut x = c.right - n * w;
    let mut out = [None; 3];
    for i in 0..3 {
        if have[i] { out[i] = Some(RECT { left: x, top: 0, right: x + w, bottom: h }); x += w; }
    }
    out
}

/// Largeur, en pixels, que les boutons prennent à droite de la rangée du haut (+ une marge) : rien d'interactif ne doit y être.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn buttons_w(hwnd: HWND) -> i32 {
    let n = present(hwnd).iter().filter(|b| **b).count() as i32;
    (n * BTN_W + 8) * dpi(hwnd) / 96
}

unsafe fn button_at(hwnd: HWND, x: i32, y: i32) -> Option<usize> {
    rects(hwnd).iter().position(|r| r.is_some_and(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom))
}

/// Dessine les boutons dans `dc` (le tampon du dessin de la fenêtre), sur le fond déjà peint de la rangée du haut.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn paint_buttons(hwnd: HWND, dc: windows_sys::Win32::Graphics::Gdi::HDC) {
    use crate::{design, style};
    use windows_sys::Win32::Graphics::Gdi::*;
    SelectClipRgn(dc, std::ptr::null_mut()); // le dessin de la page peut avoir laissé un rognage : les boutons sont hors de la page
    let d = dpi(hwnd);
    let face: Vec<u16> = style::icon_face().encode_utf16().chain([0]).collect();
    let font = CreateFontW(-(10 * d / 96), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
    let old = SelectObject(dc, font as _);
    SetBkMode(dc, TRANSPARENT as i32);
    let zoomed = IsZoomed(hwnd) != 0;
    let glyphs = [design::icon::MINIMIZE, if zoomed { design::icon::RESTORE } else { design::icon::MAXIMIZE }, design::icon::CLOSE];
    for (i, r) in rects(hwnd).into_iter().enumerate() {
        let Some(mut r) = r else { continue };
        let on = HOT.get() == i as i32;
        if on {
            let b = CreateSolidBrush(if i == 2 { design::erreur() } else { design::row_hover() });
            FillRect(dc, &r, b);
            DeleteObject(b as _);
        }
        SetTextColor(dc, if on && i == 2 { 0x00FF_FFFF } else { design::texte() });
        let g: Vec<u16> = glyphs[i].encode_utf16().collect();
        DrawTextW(dc, g.as_ptr(), g.len() as i32, &mut r, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
    }
    SelectObject(dc, old);
    DeleteObject(font as _);
}

/// Survol des boutons : à appeler pour `WM_NCMOUSEMOVE`, `WM_NCMOUSELEAVE` et `WM_MOUSEMOVE`.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn on_mouse(hwnd: HWND, msg: u32, lp: LPARAM) {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TME_NONCLIENT, TRACKMOUSEEVENT, TrackMouseEvent};
    let hot = match msg {
        WM_NCMOUSEMOVE => {
            let mut org = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
            windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut org);
            let t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE | TME_NONCLIENT, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&t as *const _ as *mut _);
            button_at(hwnd, lp as i16 as i32 - org.x, (lp >> 16) as i16 as i32 - org.y).map_or(-1, |i| i as i32)
        }
        _ => -1, // WM_NCMOUSELEAVE, WM_MOUSEMOVE dans la zone cliente
    };
    if HOT.replace(hot) != hot {
        let mut c: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut c);
        let r = RECT { left: c.right - 3 * BTN_W * dpi(hwnd) / 96, top: 0, right: c.right, bottom: H_CAPTION * dpi(hwnd) / 96 };
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, &r, 0);
    }
}

/// `WM_NCHITTEST` : les boutons (réduire, agrandir, fermer : Windows exécute l'action), le bord haut pour redimensionner, le reste de
/// la rangée du haut pour déplacer la fenêtre, sauf là où `interactive(x, y)` (pixels client) dit qu'il y a un contrôle.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn nc_hit(hwnd: HWND, wp: WPARAM, lp: LPARAM, resizable: bool, interactive: &dyn Fn(i32, i32) -> bool) -> Option<LRESULT> {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let mut org = windows_sys::Win32::Foundation::POINT { x: 0, y: 0 };
    windows_sys::Win32::Graphics::Gdi::ClientToScreen(hwnd, &mut org);
    let (sx, sy) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    // Dans la zone cliente c'est nous qui répondons : sans barre de titre, `DefWindowProc` y répond « nulle part » (HTNOWHERE) dès
    // que la fenêtre n'a pas de cadre épais (Oxyde), et plus aucun clic n'arrivait.
    let inside = sx >= org.x && sy >= org.y && sx < org.x + cr.right && sy < org.y + cr.bottom;
    if !inside {
        let r0 = DefWindowProcW(hwnd, WM_NCHITTEST, wp, lp);
        if r0 != HTCLIENT as LRESULT { return Some(r0); } // côtés, bas, coins : Windows
    }
    let (x, y) = (sx - org.x, sy - org.y);
    if let Some(i) = button_at(hwnd, x, y) {
        return Some([HTMINBUTTON, HTMAXBUTTON, HTCLOSE][i] as LRESULT);
    }
    let zoomed = IsZoomed(hwnd) != 0;
    if resizable && !zoomed && y < border(hwnd) / 2 + 2 {
        let b = border(hwnd);
        return Some(if x < b { HTTOPLEFT } else if x > cr.right - b { HTTOPRIGHT } else { HTTOP } as LRESULT);
    }
    if y < H_CAPTION * dpi(hwnd) / 96 && !interactive(x, y) { return Some(HTCAPTION as LRESULT); }
    None
}

/// `WM_NCLBUTTONDOWN` / `WM_NCLBUTTONUP` sur un des trois boutons : sans barre de titre le système ne sait pas les suivre. Le clic
/// est avalé et l'action part au relâchement (`WM_SYSCOMMAND` réduire / agrandir ou restaurer / fermer). `None` : pas un de ces boutons.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide, appelée depuis le thread qui la possède.
pub unsafe fn nc_click(hwnd: HWND, msg: u32, wp: WPARAM) -> Option<LRESULT> {
    let which = wp as u32;
    if !matches!(which, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) { return None; }
    match msg {
        WM_NCLBUTTONDOWN => Some(0),
        WM_NCLBUTTONUP => {
            let cmd = match which { HTMINBUTTON => SC_MINIMIZE, HTMAXBUTTON => if IsZoomed(hwnd) != 0 { SC_RESTORE } else { SC_MAXIMIZE }, _ => SC_CLOSE };
            PostMessageW(hwnd, WM_SYSCOMMAND, cmd as usize, 0);
            Some(0)
        }
        _ => None,
    }
}
