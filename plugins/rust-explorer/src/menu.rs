//! The folder's own menus (empty space, left pane, bin, tabs). Native Windows menus, not owner-drawn: Windows 11 only gives
//! the rounded, shadowed, light/dark frame to menus whose items it draws itself (an owner-drawn item brings back the square
//! classic frame). The charter's 16 px icons ride along as bitmaps (`popup::glyph_bitmap`), the shell's own menu looks the same.
#![allow(unsafe_op_in_unsafe_fn)]
use oxyde_common::design::gab::*;
use oxyde_common::{design as dz, popup};
use std::cell::RefCell;
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::*, UI::WindowsAndMessaging::*};

thread_local! {
    static BITMAPS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) }; // alive while the menu is open
}

/// The charter's icon as a menu bitmap (null when the glyph is empty).
pub unsafe fn icon_bitmap(glyph: &str) -> HBITMAP {
    if glyph.is_empty() { return std::ptr::null_mut(); }
    // drawn at twice the size: the menu resamples it to the scale of the screen it opens on (sharp on every monitor)
    let b = popup::glyph_bitmap(glyph, super::ui::sc(dz::ICON_S) * 2, dz::glyphe_teinte(glyph).unwrap_or(dz::atone()));
    if !b.is_null() { BITMAPS.with_borrow_mut(|v| v.push(b as usize)); }
    b
}

/// The check mark (full text colour, it says what is on).
unsafe fn check_bitmap() -> HBITMAP {
    let b = popup::glyph_bitmap(dz::icon::CHECK, super::ui::sc(dz::ICON_S), dz::texte());
    if !b.is_null() { BITMAPS.with_borrow_mut(|v| v.push(b as usize)); }
    b
}

unsafe fn insert(m: HMENU, id: usize, label: &str, glyph: &str, checked: bool, sep: bool, sub: HMENU) {
    let mut mi: MENUITEMINFOW = std::mem::zeroed();
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_STATE | if sub.is_null() { 0 } else { MIIM_SUBMENU };
    mi.fType = if sep { MFT_SEPARATOR } else { MFT_STRING };
    mi.fState = if checked { MFS_CHECKED } else { 0 };
    mi.wID = id as u32;
    mi.hSubMenu = sub;
    if !sep {
        let l: Vec<u16> = label.encode_utf16().chain([0]).collect();
        mi.fMask |= MIIM_STRING;
        mi.dwTypeData = l.as_ptr() as *mut u16;
        // a native menu draws no check mark next to an item image: a checked entry shows the check in place of its icon
        let bmp = if checked { check_bitmap() } else { icon_bitmap(glyph) };
        if !bmp.is_null() { mi.fMask |= MIIM_BITMAP; mi.hbmpItem = bmp; }
        InsertMenuItemW(m, GetMenuItemCount(m) as u32, 1, &mi); // the system copies the label
        return;
    }
    InsertMenuItemW(m, GetMenuItemCount(m) as u32, 1, &mi);
}

pub unsafe fn item(m: HMENU, id: usize, glyph: &'static str, label: &str, checked: bool) {
    insert(m, id, label, glyph, checked, false, std::ptr::null_mut());
}

/// An entry that opens `sub` (its items are added to `sub` first).
pub unsafe fn submenu(m: HMENU, glyph: &'static str, label: &str, sub: HMENU) {
    insert(m, 0, label, glyph, false, false, sub);
}

pub unsafe fn sep(m: HMENU) {
    insert(m, 0, "", "", false, true, std::ptr::null_mut());
}

/// Where a menu opens: at the pointer; in preview captures (OXYDE_PREVIEW_MENU) at a fixed spot of the window.
pub unsafe fn pos(h: HWND) -> POINT {
    let mut pt: POINT = std::mem::zeroed();
    if std::env::var_os("OXYDE_PREVIEW").is_some() && std::env::var_os("OXYDE_PREVIEW_MENU").is_some() {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(h, &mut r);
        return POINT { x: r.left + super::ui::sc(G420), y: r.top + super::ui::sc(G200) };
    }
    GetCursorPos(&mut pt);
    pt
}

/// Frees what a finished menu left behind (bitmaps of the icons).
pub unsafe fn release() {
    BITMAPS.with_borrow_mut(|v| for b in v.drain(..) { DeleteObject(b as _); });
}

/// Shows the menu at the pointer and returns the picked id (0: none). Destroys the menu.
pub unsafe fn track(h: HWND, m: HMENU) -> i32 {
    let pt = pos(h);
    let id = oxyde_common::cmenu::track(h, m, pt, &|_, _, _| {});
    DestroyMenu(m);
    release();
    id
}
