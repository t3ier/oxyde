//! The look of the file manager window, in the Oxyde palette: the top part (tabs, back / forward / up / reload,
//! address pill) and the status line are painted by hand (double buffered, eased hover, click flash); the file list is the
//! native list themed dark with taller rows. Everything is scaled by the system DPI.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::{cell::Cell, collections::HashMap, path::Path};
use windows_sys::Win32::UI::HiDpi::{GetDpiForWindow, GetSystemMetricsForDpi};
use windows_sys::Win32::{Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*}, System::SystemInformation::GetTickCount64, UI::Input::KeyboardAndMouse::{GetFocus, TRACKMOUSEEVENT, TME_LEAVE, TrackMouseEvent}};

// The colours come from the Oxyde style (theme.txt, common/src/style.rs).
pub use oxyde_common::style::{card, icon_face, pal};
use oxyde_common::design::{self as dz, Type, icon as ic};
use crate::places::{self, Cat};
mod nav; mod list; mod loading; mod drives;
pub use {nav::*, list::*, loading::*};
// the charte: the list and the address field are cards, the pane is the side surface, hairlines are divider()
pub fn listbg() -> u32 { card() }
pub fn pill() -> u32 { card() }
pub fn off() -> u32 { mix(pal().dim, pal().bg, 0.45) }
/// A corner radius as the diameter `fill` wants.
pub fn rr(r: i32) -> i32 { sc(r * G2).min(sc(G200)) }
/// Section titles and column headers: 12 / 600.
pub const CAPTION_STRONG: Type = Type { weight: 600, ..dz::CAPTION };
pub fn tfont(t: Type) -> isize { font(t.px, t.weight, t.face()) }
/// Fonts kept for the hot paths (list rows, tiles, column header): one per type-scale step, so Small, Text or Display
/// by size, whatever is painted. Never deleted by the callers; `restyle` drops them when the face or the DPI changed.
pub fn cfont(t: Type) -> HFONT {
    FONTS.with_borrow_mut(|v| {
        if let Some(&(_, f)) = v.iter().find(|(k, _)| *k == t) { return f as HFONT; }
        let f = tfont(t);
        v.push((t, f));
        f as HFONT
    })
}
pub fn gfont(px: i32) -> isize { font(px, 400, icon_face()) }
/// Rounds the corners of a child window (the list is a card): a region, so no outline.
pub unsafe fn round_region(h: HWND) {
    let mut r: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut r);
    let (wd, ht) = (r.right - r.left, r.bottom - r.top);
    if wd <= 0 || ht <= 0 { return; }
    let d = sc(dz::R_CARD * G2);
    SetWindowRgn(h, CreateRoundRectRgn(0, 0, wd + 1, ht + 1, d, d), 1);
}

/// Top of the toolbar row below the title bar row, in dp.
const TOOLBAR_Y: i32 = dz::H_APPBAR + dz::ESP_4;
/// Top part of the chrome: title bar (tabs and window buttons), the toolbar row (navigation, address, search), a margin under it.
pub const TOP_H: i32 = TOOLBAR_Y + dz::H_FIELD + dz::ESP_8;
const CMDBAR_H: i32 = 0; // plus de barre de commandes : couper, copier, coller... sont au clic droit
/// Chrome height: the top part and the command row.
pub const CHROME_H: i32 = TOP_H + CMDBAR_H;
/// Width of the side pane for a window `cw` px wide (none when narrow).
pub(crate) fn nav_w(cw: i32) -> i32 { if cw > sc(G760) { sc(nav_width()).min(cw / 2) } else { 0 } }
/// Height of the tab pills; they sit in the title bar row, level with the minimise / maximise / close buttons.
const TAB_H: i32 = dz::H_CONTROL;
/// A tab is 120 to 220 wide: the title (14 px) and the close button fit, longer titles end with an ellipsis.
const TAB_W_MIN: i32 = 120;
const TAB_W_MAX: i32 = 220;
/// Width of the pill's icon zone (8 + icon 24 + 8): where the path text starts.
pub const PILL_TEXT_X: i32 = dz::ESP_8 + dz::ICON_L + dz::ESP_8;
pub const STATUS_H: i32 = dz::H_ROW_S;
pub const WM_UI: u32 = WM_APP + 4; // chrome -> window: wp = action (see Hit), lp = tab index
const WM_MOUSELEAVE: u32 = 0x02A3; // not exported under the enabled features

// what the pointer is over / what a click does
const NONE: i32 = -1;
const BACK: i32 = 1;
const FWD: i32 = 2;
const UP: i32 = 3;
const RELOAD: i32 = 4;
const SEARCH: i32 = 5;
const VIEW: i32 = 6;
const PLUS: i32 = 7;
/// Glyph size of the minimise / maximise / close buttons (Windows draws them at 10 px, below the icon scale).
const CAPTION_GLYPH: i32 = 10;
const CMD: i32 = 10; // + 0..5: cut, copy, paste, rename, delete (Windows 11 command buttons)
const CMD_GLYPHS: [&str; 5] = [ic::CUT, ic::COPY, ic::PASTE, ic::RENAME, ic::DELETE];
const TAB: i32 = 100; // + index
const CLOSE: i32 = 200; // + index
const CRUMB: i32 = 400; // + index: a part of the path in the address pill

/// The off-screen bitmap of pane `slot` for a `w` x `h` client area: created once and reused by every paint, replaced only when the
/// window is resized.
unsafe fn backbuf(slot: usize, wdc: HDC, w: i32, h: i32) -> HBITMAP {
    unsafe {
        let mut all = BACKBUF.get();
        let (b, bw, bh) = all[slot];
        if b != 0 && (bw, bh) == (w, h) { return b as HBITMAP; }
        if b != 0 { DeleteObject(b as _); }
        let nb = CreateCompatibleBitmap(wdc, w, h);
        all[slot] = (nb as isize, w, h);
        BACKBUF.set(all);
        nb
    }
}

thread_local! {
    static CRUMBS: RefCell<Vec<(RECT, PathBuf)>> = const { RefCell::new(Vec::new()) }; // where each path part was painted
    static LOAD_ERR: Cell<u8> = const { Cell::new(0) };
    static SEARCHING: RefCell<Option<String>> = const { RefCell::new(None) }; // the list shows hits for this query
}

/// Why the list is empty when the folder could not be read: 0 nothing wrong, 1 not found, 2 access denied.
pub fn set_load_error(k: u8) { LOAD_ERR.set(k); }

/// The list shows search hits for `q` (None: a folder again); the pill says so instead of showing the path.
pub fn set_search(q: Option<String>) { SEARCHING.set(q); }
pub fn searching() -> bool { SEARCHING.with_borrow(|s| s.is_some()) }

/// Folder of the path part `i` of the address pill.
pub fn crumb_path(i: usize) -> Option<PathBuf> { CRUMBS.with_borrow(|c| c.get(i).map(|x| x.1.clone())) }

fn crumb_at(x: i32, y: i32) -> Option<usize> { CRUMBS.with_borrow(|c| c.iter().position(|(r, _)| inside(r, x, y))) }

/// Path parts with the folder each one opens: C:\Users\me -> [("C:", C:\), ("Users", C:\Users), ("me", C:\Users\me)].
/// « Disque local (C:) » pour `C:` : le nom que Windows donne au lecteur (un chemin réseau ou inconnu garde son texte).
pub(crate) fn drive_name(prefix: &str) -> String {
    use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGFI_DISPLAYNAME, SHGetFileInfoW};
    if !(prefix.len() == 2 && prefix.ends_with(':')) { return prefix.to_string(); }
    let root: Vec<u16> = format!("{prefix}\\").encode_utf16().chain([0]).collect();
    let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let ok = unsafe { SHGetFileInfoW(root.as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_DISPLAYNAME) };
    let n = fi.szDisplayName.iter().position(|&c| c == 0).unwrap_or(0);
    if ok == 0 || n == 0 { prefix.to_string() } else { String::from_utf16_lossy(&fi.szDisplayName[..n]) }
}

fn crumbs_of(dir: &Path) -> Vec<(String, PathBuf)> {
    let mut acc = PathBuf::new();
    dir.components().filter_map(|c| {
        acc.push(c.as_os_str());
        match c {
            std::path::Component::RootDir => None, // folded into the drive part
            std::path::Component::Prefix(p) => { acc.push("\\"); Some((drive_name(&p.as_os_str().to_string_lossy()), acc.clone())) }
            _ => Some((c.as_os_str().to_string_lossy().into_owned(), acc.clone())),
        }
    }).collect()
}

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static BACKBUF: Cell<[(isize, i32, i32); 2]> = const { Cell::new([(0, 0, 0); 2]) }; // the two panes' off-screen bitmaps, kept between paints: (bitmap, w, h)
    static BUSY: Cell<bool> = const { Cell::new(false) }; // something is still easing: paint another frame
    static HOT: Cell<i32> = const { Cell::new(NONE) };
    static PRESS: Cell<(i32, u64)> = const { Cell::new((i32::MIN, 0)) };
    static BRUSH: Cell<isize> = const { Cell::new(0) }; // address box background
}

pub fn init_scale() {
    SCALE.set(oxyde_common::dpi::system_scale());
}

pub fn sc(v: i32) -> i32 { (v as f32 * SCALE.get()).round() as i32 }

fn now() -> u64 { unsafe { GetTickCount64() } }

fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| {
        let (x, y) = (((a >> s) & 255) as f32, ((b >> s) & 255) as f32);
        (x + (y - x) * t) as u32
    };
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// Hover state of one element: immediate (0 or 1), the charter has no transition (ANI-1).
fn hv(_key: i32, on: bool) -> f32 { if on { 1.0 } else { 0.0 } }

fn press_t(_key: i32) -> f32 { 0.0 }

pub fn font(px: i32, weight: i32, face: &str) -> isize {
    unsafe { CreateFontW(-sc(px), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr()) as isize }
}


/// Dark context menus / scrollbars for the whole process (uxtheme's unnamed exports 135 and 136). Missing = stays light.
pub fn dark_mode() {
    oxyde_common::popup::install(); // dark + rounded menus (hook on #32768), idempotent
}

/// The Oxyde style changed (broadcast by Oxyde): the lists take the new colours and font, everything repaints.
pub unsafe fn restyle(h: HWND) {
    unsafe extern "system" fn each(c: HWND, _: LPARAM) -> i32 {
        let mut cls = [0u16; 32];
        let n = GetClassNameW(c, cls.as_mut_ptr(), 32).max(0) as usize;
        if String::from_utf16_lossy(&cls[..n]) == "SysListView32" {
            style_list(c);
        }
        1
    }
    EnumChildWindows(h, Some(each), 0);
    // the list rows' cached fonts and the title bar follow too
    for (_, f) in FONTS.take() { DeleteObject(f as HGDIOBJ); }
    dark_mode(); // menus and scrollbars follow a light/dark switch of the Fluent style
    frame_init(h);
    // the window class was registered with the old background brush (shows while a pane resizes)
    let old = SetClassLongPtrW(h, GCLP_HBRBACKGROUND, CreateSolidBrush(pal().bg) as isize);
    DeleteObject(old as HGDIOBJ);
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_INVALIDATE | RDW_ERASE | RDW_ALLCHILDREN | RDW_FRAME);
}

/// Dark list: themed scrollbars and header, own colours and font, taller rows.
pub fn style_list(list: HWND) {
    unsafe {
        let light = oxyde_common::style::style().light();
        SetWindowTheme(list, w(if light { "Explorer" } else { "DarkMode_Explorer" }).as_ptr(), ptr::null());
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        SetWindowTheme(hdr, w(if light { "ItemsView" } else { "DarkMode_ItemsView" }).as_ptr(), ptr::null());
        for (m, c) in [(LVM_SETBKCOLOR, listbg()), (LVM_SETTEXTBKCOLOR, listbg()), (LVM_SETTEXTCOLOR, pal().text)] { SendMessageW(list, m, 0, c as isize); }
        SendMessageW(list, WM_SETFONT, tfont(dz::FILE_TEXT) as usize, 1);
        row_height(list, true);
        // the header is H_HEADER tall (the list asks it for its layout: HDM_LAYOUT)
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0);
        if hdr != 0 { SetWindowSubclass(hdr as HWND, Some(hdr_sub), 2, 0); }
        SetWindowSubclass(list, Some(list_sub), 1, 0); // paints the column header (the theme alone leaves it dim)
    }
}


/// The window has no title bar of its own: the client area covers it (WM_NCCALCSIZE, no WS_CAPTION) and the tabs share the
/// row of the minimise / maximise / close buttons, painted by the chrome. The buttons answer WM_NCHITTEST with
/// HTMINBUTTON / HTMAXBUTTON / HTCLOSE, so Windows 11's snap layouts still open over the maximise button. Rounded corners
/// by DWM; `theme_window` (the always-dark bar of the other windows) stays off for this window.
pub unsafe fn frame_init(h: HWND) {
    let set = |attr: u32, v: i32| { DwmSetWindowAttribute(h, attr, &v as *const i32 as *const _, 4); };
    set(20, !oxyde_common::style::style().light() as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE: the system menu follows the theme
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE
    set(34, dz::divider() as i32); // DWMWA_BORDER_COLOR: the 1 px outline matches the chrome's hairlines
    set(38, 1); // no Mica
    SetWindowPos(h, ptr::null_mut(), 0, 0, 0, 0, SWP_FRAMECHANGED | SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
}

/// Height of the title bar row (H_WINDOW_BTN): the three buttons are this tall and the tabs are centred in it.
pub fn caption_h() -> i32 { sc(dz::H_WINDOW_BTN) }
fn cap_w() -> i32 { sc(dz::W_WINDOW_BTN) }

/// Where the minimise / maximise / close buttons are (client coordinates of the window).
fn cap_buttons(cw: i32) -> [RECT; 3] {
    let (bw, bh) = (cap_w(), caption_h());
    [0, 1, 2].map(|i| rc(cw - bw * (3 - i), 0, cw - bw * (2 - i), bh))
}

/// WM_NCCALCSIZE: the client area takes the title bar's place. Maximised, the window overhangs the screen by the frame.
pub unsafe fn nc_calc(h: HWND, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if wp == 0 { return None; }
    let p = &mut *(lp as *mut NCCALCSIZE_PARAMS);
    let top = p.rgrc[0].top;
    let r = DefWindowProcW(h, WM_NCCALCSIZE, wp, lp); // sides and bottom as usual
    if r != 0 { return Some(r); }
    p.rgrc[0].top = top;
    if IsZoomed(h) != 0 {
        let dpi = GetDpiForWindow(h);
        p.rgrc[0].top += GetSystemMetricsForDpi(SM_CYSIZEFRAME, dpi) + GetSystemMetricsForDpi(SM_CXPADDEDBORDER, dpi);
    }
    Some(0)
}

/// WM_NCHITTEST of the main window: the resize edges, the three buttons, the draggable empty part of the tab row.
pub unsafe fn nc_hit(h: HWND, lp: LPARAM) -> LRESULT {
    let d = DefWindowProcW(h, WM_NCHITTEST, 0, lp);
    if d != HTCLIENT as LRESULT { return d; }
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    let mut wr: RECT = std::mem::zeroed();
    GetWindowRect(h, &mut wr);
    let zoomed = IsZoomed(h) != 0;
    let edge = sc(G5);
    if !zoomed && y < wr.top + edge {
        return (if x < wr.left + edge * 2 { HTTOPLEFT } else if x >= wr.right - edge * 2 { HTTOPRIGHT } else { HTTOP }) as LRESULT;
    }
    let mut p = POINT { x, y };
    ScreenToClient(h, &mut p);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    for (r, code) in cap_buttons(cr.right).iter().zip([HTMINBUTTON, HTMAXBUTTON, HTCLOSE]) { if inside(r, p.x, p.y) { return code as LRESULT; } }
    if p.y < caption_h() {
        // a tab, "+" or any other control of the row stays clickable; the rest drags the window
        return if chrome_hit_at(p.x, p.y) { HTCLIENT as LRESULT } else { HTCAPTION as LRESULT };
    }
    HTCLIENT as LRESULT
}

fn chrome_hit_at(x: i32, y: i32) -> bool {
    let n = ST.with(|c| c.try_borrow().map_or(1, |s| s.tabs.len()));
    let cw = ST.with(|c| c.try_borrow().map_or(0, |s| { let mut r: RECT = unsafe { std::mem::zeroed() }; unsafe { GetClientRect(GetParent(s.tab), &mut r) }; r.right }));
    hit(&layout(cw, n), x, y) != NONE
}

/// The pointer is over (or left) one of the caption buttons: -1 none, 0 minimise, 1 maximise, 2 close.
pub unsafe fn cap_hot(chrome: HWND, i: i32) {
    let k = if i < 0 { NONE } else { CAPBTN + i };
    if HOT.replace(k) != k { InvalidateRect(chrome, ptr::null(), 0); }
}

const CAPBTN: i32 = 900; // + 0 minimise, 1 maximise / restore, 2 close

/// The column header asks for its place (HDM_LAYOUT): charter height H_HEADER, whatever the font says.
unsafe extern "system" fn hdr_sub(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    let r = DefSubclassProc(h, m, wp, lp);
    if m == 0x1205 /* HDM_LAYOUT */ && lp != 0 && r != 0 {
        let l = &*(lp as *const HDLAYOUT);
        let (rc, wpos) = (&mut *l.prc, &mut *l.pwpos);
        let cy = sc(dz::H_HEADER);
        wpos.cy = cy;
        rc.top = wpos.y + cy;
    }
    r
}



struct Layout { tabs: Vec<RECT>, close: Vec<RECT>, plus: RECT, back: RECT, fwd: RECT, up: RECT, reload: RECT, pill: RECT, search: RECT, view: RECT, cmds: Vec<RECT> }

fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT { RECT { left: l, top: t, right: r, bottom: b } }

fn layout(cw: i32, n: usize) -> Layout {
    let (ty0, ty1) = ((caption_h() - sc(TAB_H)) / 2, (caption_h() - sc(TAB_H)) / 2 + sc(TAB_H));
    let capw = cap_w() * 3;
    let tw = ((cw - sc(dz::SP_3) - capw - sc(dz::SP_3 + dz::H_BUTTON + dz::SP_2)) / n.max(1) as i32 - sc(dz::SP_1)).clamp(sc(TAB_W_MIN), sc(TAB_W_MAX));
    let tabs: Vec<RECT> = (0..n as i32).map(|i| { let l = sc(dz::SP_3) + i * (tw + sc(dz::SP_1)); rc(l, ty0, l + tw, ty1) }).collect();
    let close = tabs.iter().map(|t| rc(t.right - sc(dz::ESP_4 + dz::ESP_24), (t.top + t.bottom) / 2 - sc(dz::ESP_12), t.right - sc(dz::ESP_4), (t.top + t.bottom) / 2 + sc(dz::ESP_12))).collect();
    let px = tabs.last().map_or(sc(dz::SP_3), |t| t.right + sc(dz::SP_1));
    let plus = rc(px, ty0, px + sc(TAB_H), ty1);
    let (by0, by1, bs) = (sc(TOOLBAR_Y), sc(TOOLBAR_Y + dz::H_FIELD), sc(dz::H_BUTTON));
    let (m, g) = (sc(dz::ESP_12), sc(dz::ESP_4));
    let btn = |i: i32| rc(m + i * (bs + g), by0, m + i * (bs + g) + bs, by1);
    let view = rc(cw - m - bs, by0, cw - m, by1);
    let search = rc(view.left - g - bs, by0, view.left - g, by1);
    let reload = btn(3);
    // the command row: above the file list, right of the side pane
    let cy0 = sc(TOP_H) + sc(dz::ESP_4);
    let cx0 = nav_w(cw) + sc(dz::ESP_8);
    let _ = (cx0, cy0);
    let cmds: Vec<RECT> = vec![];
    let pill = rc(reload.right + sc(dz::ESP_8), by0, search.left - sc(dz::ESP_8), by1);
    Layout { tabs, close, plus, back: btn(0), fwd: btn(1), up: btn(2), reload, pill, search, view, cmds }
}

fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

fn hit(l: &Layout, x: i32, y: i32) -> i32 {
    for (i, c) in l.close.iter().enumerate() { if inside(c, x, y) && l.tabs.len() > 1 { return CLOSE + i as i32; } }
    for (i, t) in l.tabs.iter().enumerate() { if inside(t, x, y) { return TAB + i as i32; } }
    for (k, r) in [(BACK, &l.back), (FWD, &l.fwd), (UP, &l.up), (RELOAD, &l.reload), (SEARCH, &l.search), (VIEW, &l.view), (PLUS, &l.plus)] {
        if inside(r, x, y) { return k; }
    }
    for (i, r) in l.cmds.iter().enumerate() { if inside(r, x, y) { return CMD + i as i32; } }
    NONE
}

/// Puts the address box inside the pill.
pub fn place_edit(chrome: HWND) {
    unsafe {
        let edit = ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.edit));
        if edit.is_null() { return; }
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(chrome, &mut r);
        let p = layout(r.right, 1).pill;
        let eh = sc(dz::ESP_20); // one 14 px line: the edit draws its text at the top of its box
        MoveWindow(edit, p.left + sc(PILL_TEXT_X), (p.top + p.bottom - eh) / 2, (p.right - p.left - sc(PILL_TEXT_X) - sc(dz::ESP_16)).max(0), eh, 1);
        if GetFocus() != edit { ShowWindow(edit, SW_HIDE); } // the path parts are painted instead until the pill is clicked
    }
}


/// GDI+ for anti-aliased rounded shapes (started once in main); fill() falls back to plain GDI without it.
pub fn gdiplus_start() {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    unsafe {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, ptr::null_mut());
    }
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
pub(crate) unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if wd <= 0.0 || ht <= 0.0 { return; }
    let mut g: *mut GpGraphics = ptr::null_mut();
    if rad <= 0 || GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let b = CreateSolidBrush(c);
        if rad <= 0 {
            FillRect(dc, &r, b);
        } else {
            let (ob, op) = (SelectObject(dc, b), SelectObject(dc, GetStockObject(NULL_PEN)));
            RoundRect(dc, r.left, r.top, r.right + 1, r.bottom + 1, rad, rad);
            SelectObject(dc, ob);
            SelectObject(dc, op);
        }
        DeleteObject(b);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf); // pixel i spans [i, i+1): straight edges stay crisp
    let (x, y, d) = (r.left as f32, r.top as f32, (rad as f32).min(wd).min(ht));
    let mut path: *mut GpPath = ptr::null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = ptr::null_mut();
    GdipCreateSolidFill(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), &mut br); // COLORREF -> ARGB
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(crate) unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    SetTextColor(dc, c);
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}

/// A rounded highlight that eases in on hover and flashes in the accent colour on click; `base` is what it sits on.
unsafe fn glow(dc: HDC, key: i32, r: RECT, base: u32, to: u32, rad: i32, on: bool) {
    let (t, p) = (hv(key, on), press_t(key));
    if t > 0.01 || p > 0.0 { fill(dc, r, mix(mix(base, to, t), pal().accent, 0.45 * p), rad); }
}

unsafe fn paint_chrome(hwnd: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    // everything painting needs from the window state, copied out so nothing is borrowed while drawing
    let snap = ST.with(|c| c.try_borrow().ok().map(|s| (s.tabs.iter().map(label).collect::<Vec<_>>(), s.active, s.hist.pos > 0, s.hist.pos + 1 < s.hist.v.len(), s.thumbs, s.edit, s.dir.clone())));
    let Some((labels, active, can_back, can_fwd, thumbs, edit, dir)) = snap else { EndPaint(hwnd, &ps); return };
    BUSY.set(false);
    let (dc, bmp) = (CreateCompatibleDC(wdc), backbuf(0, wdc, cr.right, cr.bottom));
    let old = SelectObject(dc, bmp);
    let bg = CreateSolidBrush(pal().bg);
    FillRect(dc, &cr, bg);
    DeleteObject(bg);
    SetBkMode(dc, TRANSPARENT as i32);
    let l = layout(cr.right, labels.len());
    let hot = HOT.get();
    let (f_txt, f_glyph) = (tfont(dz::BODY) as HFONT, gfont(dz::ICON_S) as HFONT);
    let f_small = f_glyph;
    let of = SelectObject(dc, f_txt);

    for (i, t) in l.tabs.iter().enumerate() {
        let on = i == active;
        let (th, ta) = (hv(TAB + i as i32, hot == TAB + i as i32 || hot == CLOSE + i as i32), hv(1000 + i as i32, on));
        let p = press_t(TAB + i as i32);
        // l'onglet actif : un contour fin en plus du fond de carte, pour qu'il se détache du fond de la barre
        if ta > 0.02 { fill(dc, *t, mix(pal().bg, dz::bord(), ta), rr(dz::R_CONTROL)); }
        let inner = if ta > 0.02 { rc(t.left + 1, t.top + 1, t.right - 1, t.bottom - 1) } else { *t };
        fill(dc, inner, mix(mix(mix(pal().bg, pal().hover, th), card(), ta), pal().accent, 0.35 * p), rr(dz::R_CONTROL));
        SelectObject(dc, f_txt);
        let close_room = if labels.len() > 1 { dz::ESP_4 + dz::ESP_24 + dz::ESP_4 } else { dz::SP_3 };
        text(dc, &labels[i], rc(t.left + sc(dz::SP_3), t.top, t.right - sc(close_room), t.bottom), mix(pal().dim, pal().text, ta.max(th)), DT_LEFT);
        if labels.len() > 1 && (on || th > 0.05) {
            let c = l.close[i];
            glow(dc, CLOSE + i as i32, c, mix(pal().bg, card(), ta), pal().hover, rr(dz::R_CONTROL), hot == CLOSE + i as i32);
            SelectObject(dc, f_small);
            text(dc, ic::CLOSE, c, mix(pal().dim, pal().text, if hot == CLOSE + i as i32 { 1.0 } else { 0.4 }), DT_CENTER);
        }
    }
    glow(dc, PLUS, l.plus, pal().bg, pal().hover, rr(dz::R_CONTROL), hot == PLUS);
    SelectObject(dc, f_small);
    text(dc, ic::ADD, l.plus, pal().dim, DT_CENTER);

    // minimise / maximise / close (Windows 11 sizes: 46 x caption height; the close button turns red)
    {
        let zoomed = IsZoomed(GetParent(hwnd)) != 0;
        let f_cap = gfont(CAPTION_GLYPH) as HFONT;
        SelectObject(dc, f_cap);
        for (i, r) in cap_buttons(cr.right).iter().enumerate() {
            let on = hot == CAPBTN + i as i32;
            let (bgc, fg) = if on && i == 2 { (dz::erreur(), 0x00FF_FFFF) } else if on { (pal().hover, pal().text) } else { (pal().bg, pal().text) };
            if on { fill(dc, *r, bgc, 0); }
            text(dc, [ic::MINIMIZE, if zoomed { ic::RESTORE } else { ic::MAXIMIZE }, ic::CLOSE][i], *r, fg, DT_CENTER);
        }
        SelectObject(dc, f_txt);
        DeleteObject(f_cap);
    }

    SelectObject(dc, f_glyph);
    for (k, r, g, enabled) in [(BACK, l.back, ic::BACK, can_back), (FWD, l.fwd, ic::FORWARD, can_fwd), (UP, l.up, ic::UP, true), (RELOAD, l.reload, ic::REFRESH, true), (SEARCH, l.search, ic::SEARCH, true), (VIEW, l.view, if thumbs { ic::LIST } else { ic::GRID }, true)] {
        if enabled { glow(dc, k, r, pal().bg, pal().hover, rr(dz::R_CONTROL), hot == k); }
        text(dc, g, r, if enabled { pal().text } else { off() }, DT_CENTER);
    }

    for (i, r) in l.cmds.iter().enumerate() {
        glow(dc, CMD + i as i32, *r, pal().bg, pal().hover, rr(dz::R_CONTROL), hot == CMD + i as i32);
        text(dc, CMD_GLYPHS[i], *r, pal().text, DT_CENTER);
    }

    // address pill: accent outline while it is being edited
    let focused = !edit.is_null() && GetFocus() == edit;
    if focused { fill(dc, rc(l.pill.left - sc(dz::ESP_2), l.pill.top - sc(dz::ESP_2), l.pill.right + sc(dz::ESP_2), l.pill.bottom + sc(dz::ESP_2)), dz::focus_halo(), rr(dz::R_PILL)); } // halo, then the orange border (ETA-1)
    fill(dc, l.pill, if focused { dz::orange() } else { dz::divider() }, rr(dz::R_PILL));
    fill(dc, rc(l.pill.left + 1, l.pill.top + 1, l.pill.right - 1, l.pill.bottom - 1), pill(), rr(dz::R_PILL) - sc(dz::ESP_2));
    SelectObject(dc, f_glyph);
    let searching = SEARCHING.with_borrow(|s| s.clone());
    text(dc, if searching.is_some() { ic::SEARCH } else { ic::FOLDER_OPEN }, rc(l.pill.left + sc(dz::SP_2), l.pill.top, l.pill.left + sc(dz::SP_2 + dz::ICON_L), l.pill.bottom), dz::atone(), DT_CENTER);
    // not being edited: the path as clickable parts, like Windows 11 Explorer ("C: > Users > me"); the edit box is hidden
    let mut crumbs = vec![];
    if !focused {
        let (x0, x1) = (l.pill.left + sc(PILL_TEXT_X), l.pill.right - sc(dz::SP_3));
        let (t, b) = (l.pill.top + sc(dz::SP_1), l.pill.bottom - sc(dz::SP_1));
        if let Some(q) = &searching {
            SelectObject(dc, f_txt);
            text(dc, &format!("Résultats pour \u{00AB}\u{202F}{q}\u{202F}\u{00BB}"), rc(x0 + sc(dz::SP_1), l.pill.top, x1, l.pill.bottom), pal().text, DT_LEFT);
        } else {
            let parts = crumbs_of(&dir);
            let width = |s: &str| { let mut r = rc(0, 0, 0, 0); DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX); r.right + sc(dz::ESP_16) };
            let chev = sc(dz::ICON_S);
            SelectObject(dc, f_txt);
            let ws: Vec<i32> = parts.iter().map(|p| width(&p.0)).collect();
            // too long: drop parts from the left; a "..." part then opens the last one dropped
            let mut first = 0;
            while first + 1 < parts.len() && ws[first..].iter().sum::<i32>() + chev * (parts.len() - first) as i32 + width("\u{2026}") > x1 - x0 { first += 1; }
            let mut shown: Vec<(String, PathBuf, i32)> = vec![];
            if first > 0 { shown.push(("\u{2026}".into(), parts[first - 1].1.clone(), width("\u{2026}"))); }
            shown.extend(parts[first..].iter().zip(&ws[first..]).map(|(p, &wd)| (p.0.clone(), p.1.clone(), wd)));
            let mut x = x0;
            let last = shown.len().saturating_sub(1);
            for (i, (label, path, wd)) in shown.into_iter().enumerate() {
                let r = rc(x, t, (x + wd).min(x1), b);
                glow(dc, CRUMB + i as i32, r, pill(), pal().hover, rr(dz::R_PILL), hot == CRUMB + i as i32);
                SelectObject(dc, f_txt); // the last step is in full text colour, same weight: 600 looked too thick
                text(dc, &label, r, if i == last || hot == CRUMB + i as i32 { dz::texte() } else { dz::texte_2() }, DT_CENTER);
                crumbs.push((r, path));
                x = r.right;
                if i < last {
                    SelectObject(dc, f_small);
                    text(dc, ic::CHEVRON_RIGHT, rc(x, t, x + chev, b), dz::discret(), DT_CENTER);
                    x += chev;
                }
            }
        }
    }
    CRUMBS.set(crumbs);

    let nw = nav_w(cr.right);
    fill(dc, rc(0, sc(TOP_H) - 1, nw, sc(TOP_H)), dz::divider(), 0); // hairline above the side pane
    fill(dc, rc(nw, cr.bottom - 1, cr.right, cr.bottom), dz::divider(), 0); // and under the command row
    ExcludeClipRect(wdc, 0, sc(TOP_H), nw, cr.bottom); // the side pane is a window over this corner: never paint under it
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, of);
    for f in [f_txt, f_glyph] { DeleteObject(f); }
    SelectObject(dc, old);
    DeleteDC(dc); // the bitmap stays in BACKBUF for the next paint
    if BUSY.get() { SetTimer(hwnd, 4, 16, None); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}

/// Item / selection counts and the sort order, along the bottom edge.
pub unsafe fn paint_status(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let dc = BeginPaint(h, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let strip = rc(0, cr.bottom - sc(STATUS_H), cr.right, cr.bottom);
    let bg = CreateSolidBrush(pal().bg);
    // the whole invalid area first: the list's old border (hairlines left where the card used to be while resizing) is painted over
    FillRect(dc, &ps.rcPaint, bg);
    FillRect(dc, &strip, bg);
    DeleteObject(bg);
    fill(dc, rc(0, strip.top, cr.right, strip.top + 1), dz::divider(), 0); // hairline above the status line
    // the list is a card: its 1 px border (charter, PAN-3), drawn around the child window that covers the inside
    let list = ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.list));
    if !list.is_null() && IsWindowVisible(list) != 0 {
        let mut lr: RECT = std::mem::zeroed();
        GetWindowRect(list, &mut lr);
        let mut p = POINT { x: lr.left, y: lr.top };
        ScreenToClient(h, &mut p);
        let outer = rc(p.x - 1, p.y - 1, p.x + (lr.right - lr.left) + 1, p.y + (lr.bottom - lr.top) + 1);
        fill(dc, outer, dz::divider(), rr(dz::R_CARD) + 2);
    }
    let snap = ST.with(|c| {
        c.try_borrow().ok().map(|s| {
            // selected count and the total size of the selected files
            let (mut n, mut bytes, mut i) = (0usize, 0u64, -1isize);
            loop {
                i = SendMessageW(s.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
                let Some(r) = usize::try_from(i).ok().and_then(|i| s.rows.get(i)) else { break };
                if r.hdr { continue; }
                n += 1;
                if !r.dir { bytes += r.size; }
            }
            (s.rows.iter().filter(|r| !r.hdr).count(), n, bytes)
        })
    });
    if let Some((n, sel, bytes)) = snap {
        let selected = |s: usize| if s == 1 { "1 sélectionné".to_string() } else { format!("{s} sélectionnés") };
        let left = match (sel, bytes) {
            (0, _) => items_text(n),
            (s, 0) => format!("{}  \u{00B7}  {}", items_text(n), selected(s)),
            (s, b) => format!("{}  \u{00B7}  {}  \u{00B7}  {}", items_text(n), selected(s), size_text(b)),
        };
        let left = crate::jobs::status_text().unwrap_or(left); // a copy, packing or unpacking in progress
        let left = if is_loading() { "Chargement du dossier…".to_string() } else { left };
        let by = [
            "Nom",
            "Date",
            "Type",
            "Taille",
        ][SORT_COL.load(Relaxed).min(3)];
        let f = tfont(dz::CAPTION) as HFONT;
        let of = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        let ax = strip.right - sc(dz::SP_4) - sc(dz::ICON_S); // the sort direction is a chevron of the icon font
        // a copy, packing or unpacking in progress: a 6 px track, the progress in orange (the charter's one use of it)
        let mut text_right = strip.right / 2;
        if let Some(fr) = crate::jobs::fraction() {
            let tw = sc(G160);
            let track = rc(ax - sc(dz::SP_1) - sc(G48) - tw, (strip.top + strip.bottom - sc(dz::ESP_6)) / 2, ax - sc(dz::SP_1) - sc(G48), (strip.top + strip.bottom + sc(dz::ESP_6)) / 2);
            fill(dc, track, dz::bord(), rr(dz::R_TRACK));
            fill(dc, rc(track.left, track.top, track.left + ((track.right - track.left) as f32 * fr) as i32, track.bottom), dz::orange(), rr(dz::R_TRACK));
            text_right = track.left - sc(dz::ESP_12);
        }
        if let Some((start, len)) = marquee() {
            let tw = sc(G160);
            let track = rc(ax - sc(dz::SP_1) - sc(G48) - tw, (strip.top + strip.bottom - sc(dz::ESP_6)) / 2, ax - sc(dz::SP_1) - sc(G48), (strip.top + strip.bottom + sc(dz::ESP_6)) / 2);
            fill(dc, track, dz::bord(), rr(dz::R_TRACK));
            let l = track.left + (tw as f32 * start) as i32;
            fill(dc, rc(l, track.top, l + (tw as f32 * len) as i32, track.bottom), dz::orange(), rr(dz::R_TRACK));
            text_right = track.left - sc(dz::ESP_12);
        }
        text(dc, &left, rc(strip.left + sc(dz::SP_4), strip.top, text_right, strip.bottom), dz::atone(), DT_LEFT);
        text(dc, by, rc(strip.right / 2 + sc(G100), strip.top, ax - sc(dz::SP_1), strip.bottom), dz::atone(), DT_RIGHT);
        let g = gfont(dz::ICON_S) as HFONT;
        SelectObject(dc, g);
        text(dc, if SORT_ASC.load(Relaxed) { ic::CHEVRON_UP } else { ic::CHEVRON_DOWN }, rc(ax, strip.top, ax + sc(dz::ICON_S), strip.bottom), pal().dim, DT_CENTER);
        SelectObject(dc, f);
        DeleteObject(g);
        SelectObject(dc, of);
        DeleteObject(f);
    }
    EndPaint(h, &ps);
}

pub unsafe fn status_dirty(h: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let strip = rc(0, cr.bottom - sc(STATUS_H), cr.right, cr.bottom);
    InvalidateRect(h, &strip, 0);
}


pub unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
    let layout_now = || {
        let mut r: RECT = std::mem::zeroed();
        GetClientRect(h, &mut r);
        layout(r.right, ST.with(|c| c.try_borrow().map_or(1, |s| s.tabs.len())))
    };
    match m {
        WM_PAINT => paint_chrome(h),
        WM_ERASEBKGND => return 1,
        // the caption row's empty part, the system buttons and the top edge belong to the window behind (drag, buttons, resize)
        WM_NCHITTEST => {
            let mut p = POINT { x, y };
            ScreenToClient(h, &mut p);
            let l = layout_now();
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(h, &mut cr);
            let on_button = cap_buttons(cr.right).iter().any(|r| inside(r, p.x, p.y));
            if (p.y < caption_h() && hit(&l, p.x, p.y) == NONE) || on_button || (p.y < sc(G5) && IsZoomed(GetParent(h)) == 0) { return HTTRANSPARENT as LRESULT; }
            return HTCLIENT as LRESULT; // not the trailing 0: that is HTNOWHERE and nothing of the row (tabs, crumbs, buttons) would click
        }
        WM_SIZE => { place_edit(h); InvalidateRect(h, ptr::null(), 0); } // the pill and the tabs re-flow: repaint it all
        WM_TIMER if wp == 4 => { InvalidateRect(h, ptr::null(), 0); }
        WM_MOUSEMOVE => {
            let k = match hit(&layout_now(), x, y) { NONE => crumb_at(x, y).map_or(NONE, |i| CRUMB + i as i32), k => k };
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            if HOT.replace(k) != k { InvalidateRect(h, ptr::null(), 0); }
        }
        WM_MOUSELEAVE => {
            HOT.set(NONE);
            InvalidateRect(h, ptr::null(), 0);
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN => {
            let l = layout_now();
            let k = hit(&l, x, y);
            if k == NONE {
                if let Some(i) = crumb_at(x, y) {
                    PRESS.set((CRUMB + i as i32, now()));
                    PostMessageW(GetParent(h), WM_UI, 21, i as isize); // a path part: go there
                } else if inside(&l.pill, x, y) {
                    // the rest of the pill: type a path
                    let edit = ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |s| s.edit));
                    SetFocus(edit);
                    SendMessageW(edit, EM_SETSEL, 0, -1);
                }
                InvalidateRect(h, ptr::null(), 0);
                return 0;
            }
            PRESS.set((k, now()));
            InvalidateRect(h, ptr::null(), 0);
            let (act, idx) = match k {
                k if (CMD..CMD + 5).contains(&k) => (k as usize - CMD as usize + 10, 0), BACK => (4, 0), FWD => (5, 0), UP => (6, 0), RELOAD => (7, 0), SEARCH => (9, 0), VIEW => (8, 0), PLUS => (3, 0),
                k if k >= CLOSE => (2, (k - CLOSE) as isize),
                k => (if m == WM_MBUTTONDOWN { 2 } else { 1 }, (k - TAB) as isize), // middle click on a tab closes it
            };
            PostMessageW(GetParent(h), WM_UI, act, idx);
        }
        WM_COMMAND if (wp >> 16) == 0x0100 || (wp >> 16) == 0x0200 => {
            // edit got / lost focus: shown only while typing (the path parts otherwise), outline colour
            ShowWindow(lp as HWND, if (wp >> 16) == 0x0100 { SW_SHOW } else { SW_HIDE });
            InvalidateRect(h, ptr::null(), 0);
        }
        WM_CTLCOLOREDIT => {
            // the address box: white text on the pill's colour
            let dc = wp as HDC;
            SetTextColor(dc, pal().text);
            SetBkColor(dc, pill());
            if BRUSH.get() == 0 { BRUSH.set(CreateSolidBrush(pill()) as isize); }
            return BRUSH.get();
        }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}


