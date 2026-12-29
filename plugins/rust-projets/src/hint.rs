//! L'indication d'un champ vide, dessinée aux couleurs de la charte : celle de Windows est illisible en thème sombre.
use crate::canvas;
use oxyde_common::design;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    Graphics::Gdi::*,
    UI::{Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}, WindowsAndMessaging::*},
};

/// Affiche `hint` dans le champ tant qu'il est vide.
pub fn set(field: HWND, hint: &'static str) {
    // SAFETY: fenêtre du fil ; le texte est statique, son adresse et sa longueur restent valables.
    unsafe { SetWindowSubclass(field, Some(proc), hint.len(), hint.as_ptr() as usize) };
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, len: usize, at: usize) -> LRESULT {
    // SAFETY: `at` et `len` viennent d'un `&'static str` (voir `set`) ; le contexte de dessin est rendu aussitôt.
    unsafe {
        if m == WM_NCDESTROY {
            RemoveWindowSubclass(h, Some(proc), len);
        }
        let r = DefSubclassProc(h, m, wp, lp);
        if m == WM_PAINT && GetWindowTextLengthW(h) == 0 {
            let hint = std::str::from_utf8_unchecked(std::slice::from_raw_parts(at as *const u8, len));
            let w: Vec<u16> = hint.encode_utf16().collect();
            let font = SendMessageW(h, WM_GETFONT, 0, 0) as HFONT;
            let mut area = std::mem::zeroed();
            GetClientRect(h, &mut area);
            area.left += 2;
            let dc = GetDC(h);
            let old = SelectObject(dc, font as _);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, design::atone());
            DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut area, canvas::LEFT);
            SelectObject(dc, old);
            ReleaseDC(h, dc);
        }
        r
    }
}
