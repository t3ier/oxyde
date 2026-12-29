//! L'infobulle : une petite fenêtre flottante. Dessinée dans la page, elle passerait sous les champs de saisie et la note.
use crate::canvas::{self, Canvas};
use oxyde_common::{design::{self, gab::*}, wstr::wide};
use std::{cell::RefCell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::WindowsAndMessaging::*,
};

thread_local! {
    /// La fenêtre, son texte et l'échelle : rien n'est lu dans l'état du programme pendant le dessin.
    static TIP: RefCell<(usize, String, i32)> = const { RefCell::new((0, String::new(), 96)) };
}

pub const CLASS: &str = "Oxyde.Projets.Bulle";

/// Montre `text` au-dessus de `anchor` (coordonnées de l'écran), ou dessous quand il touche le haut de `owner`.
pub fn show(owner: HWND, anchor: RECT, text: &str, dpi: i32) {
    let sc = |v: i32| v * dpi / 96;
    let h = window(owner);
    TIP.with_borrow_mut(|t| (t.1, t.2) = (text.to_string(), dpi));
    // SAFETY: fenêtres du fil ; le contexte de mesure est rendu aussitôt.
    unsafe {
        let dc = GetDC(h);
        let width = Canvas { dc, dpi }.text_width(text, design::CAPTION) + sc(G16);
        ReleaseDC(h, dc);
        let mut frame: RECT = std::mem::zeroed();
        GetWindowRect(owner, &mut frame);
        let height = sc(G24);
        let x = anchor.left.min(frame.right - sc(G8) - width).max(frame.left + sc(G4));
        let above = anchor.top - height - sc(G4);
        let y = if above < frame.top + sc(G4) { anchor.bottom + sc(G4) } else { above };
        SetWindowPos(h, HWND_TOPMOST, x, y, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        InvalidateRect(h, null(), 0);
    }
}

pub fn hide() {
    let h = TIP.with_borrow(|t| t.0) as HWND;
    if !h.is_null() {
        // SAFETY: fenêtre du fil.
        unsafe { ShowWindow(h, SW_HIDE) };
    }
}

fn window(owner: HWND) -> HWND {
    let h = TIP.with_borrow(|t| t.0) as HWND;
    if !h.is_null() {
        return h;
    }
    let class = wide(CLASS);
    // SAFETY: la classe n'est enregistrée qu'ici, une fois ; les chaînes vivent pendant les appels.
    let h = unsafe {
        let inst = oxyde_common::win::Class::new(CLASS, Some(proc)).register();
        CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT | WS_EX_TOPMOST, class.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, owner, null_mut(), inst, null())
    };
    TIP.with_borrow_mut(|t| t.0 = h as usize);
    h
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // SAFETY: paire BeginPaint / EndPaint sur la fenêtre du fil.
    unsafe {
        if m != WM_PAINT {
            return DefWindowProcW(h, m, wp, lp);
        }
        let mut ps: PAINTSTRUCT = std::mem::zeroed();
        let dc = BeginPaint(h, &mut ps);
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        let (text, dpi) = TIP.with_borrow(|t| (t.1.clone(), t.2));
        let g = Canvas { dc, dpi };
        g.fill(r, design::texte(), 0, None);
        g.text(&text, RECT { left: r.left + G8 * dpi / 96, ..r }, design::CAPTION, design::fond(), canvas::LEFT);
        EndPaint(h, &ps);
        0
    }
}
