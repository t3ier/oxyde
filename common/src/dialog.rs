//! Boîte de message commune (charte : plus de `MessageBoxW`, qui ignore le thème, la police et les coins arrondis).
//! `message(parent, titre, texte, boutons, défaut)` → l'index du bouton choisi ; Échap = le dernier bouton ; Entrée = le défaut.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::design::gab::*;
use crate::design::{self, BODY, BODY_STRONG, H_BUTTON, R_CONTROL, R_WINDOW};
use crate::style;
use std::cell::{Cell, RefCell};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

struct State { title: String, text: String, buttons: Vec<String>, default: usize, hot: Option<usize>, result: Option<usize>, s: f32 }
thread_local! { static ST: RefCell<Option<State>> = const { RefCell::new(None) }; static DONE: Cell<bool> = const { Cell::new(false) }; }

use crate::wstr::wide as w;
fn sc(s: f32, v: i32) -> i32 { (v as f32 * s).round() as i32 }

unsafe fn font(t: design::Type, s: f32) -> HFONT {
    let face = w(t.face());
    CreateFontW(-sc(s, t.px), 0, 0, 0, t.weight, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr())
}

/// Largeur de la boîte et hauteur du texte (pixels).
unsafe fn measure(hdc: HDC, text: &str, width: i32) -> i32 {
    let t = w(text);
    let mut r = RECT { left: 0, top: 0, right: width, bottom: 0 };
    DrawTextW(hdc, t.as_ptr(), -1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    r.bottom
}

fn button_rects(s: f32, cw: i32, ch: i32, n: usize, widths: &[i32]) -> Vec<RECT> {
    let (h, g, m) = (sc(s, H_BUTTON), sc(s, G8), sc(s, G20));
    let mut x = cw - m;
    let mut out = vec![];
    for i in (0..n).rev() { let bw = widths[i]; out.push(RECT { left: x - bw, top: ch - m - h, right: x, bottom: ch - m }); x -= bw + g; }
    out.reverse();
    out
}

unsafe fn paint(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let hdc = BeginPaint(h, &mut ps);
    let mut c: RECT = std::mem::zeroed();
    GetClientRect(h, &mut c);
    ST.with(|st| {
        let st = st.borrow();
        let Some(st) = st.as_ref() else { return };
        let s = st.s;
        let (strong, body) = (font(BODY_STRONG, s), font(BODY, s));
        let bg = CreateSolidBrush(style::card());
        FillRect(hdc, &c, bg);
        DeleteObject(bg as _);
        SetBkMode(hdc, TRANSPARENT as i32);
        let m = sc(s, G20);
        let old = SelectObject(hdc, strong as _);
        SetTextColor(hdc, design::texte());
        let mut tr = RECT { left: m, top: m, right: c.right - m, bottom: m + sc(s, G22) };
        let t = w(&st.title);
        DrawTextW(hdc, t.as_ptr(), -1, &mut tr, DT_LEFT | DT_SINGLELINE | DT_END_ELLIPSIS | DT_NOPREFIX);
        SelectObject(hdc, body as _);
        SetTextColor(hdc, design::atone());
        let mut xr = RECT { left: m, top: m + sc(s, G30), right: c.right - m, bottom: c.bottom - m - sc(s, H_BUTTON) };
        let t = w(&st.text);
        DrawTextW(hdc, t.as_ptr(), -1, &mut xr, DT_LEFT | DT_WORDBREAK | DT_NOPREFIX);
        SelectObject(hdc, strong as _); // libellés de boutons en semi-gras
        let widths: Vec<i32> = st.buttons.iter().map(|b| measure_w(hdc, b) + sc(s, G32)).map(|v| v.max(sc(s, G80))).collect();
        for (i, r) in button_rects(s, c.right, c.bottom, st.buttons.len(), &widths).iter().enumerate() {
            let primary = i == st.default;
            let (fill, edge, fg) = if primary { (design::principal(), design::principal(), design::sur_principal()) }
                else if st.hot == Some(i) { (design::fond_3(), design::bord(), design::texte()) } else { (style::card(), design::bord(), design::texte()) };
            let (b, p) = (CreateSolidBrush(fill), CreatePen(PS_SOLID, 1, edge));
            let (ob, op) = (SelectObject(hdc, b as _), SelectObject(hdc, p as _));
            let rad = sc(s, R_CONTROL) * 2;
            RoundRect(hdc, r.left, r.top, r.right, r.bottom, rad, rad);
            SelectObject(hdc, ob); SelectObject(hdc, op);
            DeleteObject(b as _); DeleteObject(p as _);
            SetTextColor(hdc, fg);
            let mut rr = *r;
            let t = w(&st.buttons[i]);
            DrawTextW(hdc, t.as_ptr(), -1, &mut rr, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_NOPREFIX);
        }
        SelectObject(hdc, old);
        DeleteObject(strong as _); DeleteObject(body as _);
    });
    EndPaint(h, &ps);
}

unsafe fn measure_w(hdc: HDC, t: &str) -> i32 {
    let v = w(t);
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    DrawTextW(hdc, v.as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.right
}

unsafe fn hit(h: HWND, x: i32, y: i32) -> Option<usize> {
    let mut c: RECT = std::mem::zeroed();
    GetClientRect(h, &mut c);
    let hdc = GetDC(h);
    let r = ST.with(|st| {
        let st = st.borrow();
        let st = st.as_ref()?;
        let f = font(BODY, st.s);
        let o = SelectObject(hdc, f as _);
        let widths: Vec<i32> = st.buttons.iter().map(|b| (measure_w(hdc, b) + sc(st.s, G32)).max(sc(st.s, G80))).collect();
        SelectObject(hdc, o); DeleteObject(f as _);
        button_rects(st.s, c.right, c.bottom, st.buttons.len(), &widths).iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom)
    });
    ReleaseDC(h, hdc);
    r
}

fn finish(i: usize) { ST.with(|st| if let Some(s) = st.borrow_mut().as_mut() { s.result = Some(i) }); DONE.set(true); }

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => { paint(h); 0 }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let n = hit(h, lp as i16 as i32, (lp >> 16) as i16 as i32);
            let ch = ST.with(|st| st.borrow_mut().as_mut().is_some_and(|s| { let c = s.hot != n; s.hot = n; c }));
            if ch { InvalidateRect(h, std::ptr::null(), 0); }
            0
        }
        WM_LBUTTONUP => { if let Some(i) = hit(h, lp as i16 as i32, (lp >> 16) as i16 as i32) { finish(i); } 0 }
        WM_KEYDOWN => {
            let (def, n) = ST.with(|st| st.borrow().as_ref().map_or((0, 1), |s| (s.default, s.buttons.len())));
            match wp as u16 { VK_RETURN => finish(def), VK_ESCAPE => finish(n - 1), _ => {} }
            0
        }
        WM_CLOSE => { let n = ST.with(|st| st.borrow().as_ref().map_or(1, |s| s.buttons.len())); finish(n - 1); 0 }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Affiche la boîte (modale pour `parent`, au premier plan) et renvoie l'index du bouton choisi.
pub fn message(parent: HWND, title: &str, text: &str, buttons: &[&str], default: usize) -> usize {
    unsafe {
        let hi = crate::win::Class::new("OxydeDialog", Some(proc)).register();
        let cls = w("OxydeDialog");
        let s = crate::dpi::system_scale();
        let buttons: Vec<String> = if buttons.is_empty() { vec!["OK".into()] } else { buttons.iter().map(|b| b.to_string()).collect() };
        let default = default.min(buttons.len() - 1);
        let sdc = GetDC(std::ptr::null_mut());
        let f = font(BODY, s);
        let o = SelectObject(sdc, f as _);
        let cw = sc(s, G420);
        let th = measure(sdc, text, cw - 2 * sc(s, G20));
        SelectObject(sdc, o); DeleteObject(f as _);
        ReleaseDC(std::ptr::null_mut(), sdc);
        let ch = sc(s, G20) + sc(s, G30) + th + sc(s, G20) + sc(s, H_BUTTON) + sc(s, G20);
        ST.with(|st| *st.borrow_mut() = Some(State { title: title.into(), text: text.into(), buttons, default, hot: None, result: None, s }));
        DONE.set(false);
        let mut pr: RECT = std::mem::zeroed();
        if parent.is_null() || GetWindowRect(parent, &mut pr) == 0 {
            pr = RECT { left: 0, top: 0, right: GetSystemMetrics(SM_CXSCREEN), bottom: GetSystemMetrics(SM_CYSCREEN) };
        }
        let (x, y) = ((pr.left + pr.right - cw) / 2, (pr.top + pr.bottom - ch) / 2);
        let t = w(title);
        let hwnd = CreateWindowExW(WS_EX_TOPMOST | WS_EX_TOOLWINDOW, cls.as_ptr(), t.as_ptr(), WS_POPUP | WS_VISIBLE, x, y, cw, ch, parent, std::ptr::null_mut(), hi, std::ptr::null());
        if hwnd.is_null() { return buttons_len_last(); }
        let rgn = CreateRoundRectRgn(0, 0, cw + 1, ch + 1, sc(s, R_WINDOW) * 2, sc(s, R_WINDOW) * 2);
        SetWindowRgn(hwnd, rgn, 1);
        if !parent.is_null() { EnableWindow(parent, 0); }
        SetForegroundWindow(hwnd);
        SetFocus(hwnd);
        let mut msg: MSG = std::mem::zeroed();
        while !DONE.get() && GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if !parent.is_null() { EnableWindow(parent, 1); }
        DestroyWindow(hwnd);
        if !parent.is_null() { SetForegroundWindow(parent); }
        ST.with(|st| st.borrow_mut().take().and_then(|s| s.result).unwrap_or(0))
    }
}

fn buttons_len_last() -> usize { 0 }

/// Message simple avec un seul bouton « OK ».
pub fn alert(parent: HWND, title: &str, text: &str) { message(parent, title, text, &["OK"], 0); }

/// Oui / Non (Non par défaut quand `default_no`) : vrai si « Oui ».
pub fn confirm(parent: HWND, title: &str, text: &str, yes: &str, no: &str, default_no: bool) -> bool {
    message(parent, title, text, &[yes, no], if default_no { 1 } else { 0 }) == 0
}
