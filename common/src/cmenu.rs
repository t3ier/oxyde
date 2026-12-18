//! Context menus drawn in the charter: rounded card, 1 px `bord()` border, strong shadow, 32 px items of 4 px radius, 16 px icons,
//! 14 px text, submenus beside their item. It reads a native `HMENU` (ours, or the one the shell fills through `IContextMenu`,
//! so the entries that installed apps add - OneDrive, Nextcloud, archivers - are all there) and returns the picked command id,
//! exactly as `TrackPopupMenu(TPM_RETURNCMD)` does. Without it the shell's items bring back Windows' square classic frame.
//!
//! Owner-drawn items (some extensions) are drawn by their owner through `owner`; everything else is text + the item's bitmap.
#![allow(unsafe_op_in_unsafe_fn)]
use crate::design::gab::*;
use crate::design as dz;
use std::cell::{Cell, RefCell};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{UI::Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODA_DRAWENTIRE, ODS_DISABLED, ODS_GRAYED, ODS_SELECTED, ODT_MENU}, Foundation::*, Graphics::Dwm::DwmSetWindowAttribute, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW, UI::Input::KeyboardAndMouse::*, UI::WindowsAndMessaging::*};

/// The shell menu owner (window + its `IContextMenu2` forwarder).
type OwnerSlot = (HWND, *const (dyn Fn(u32, usize, isize) + 'static));

thread_local! {
    static SCALE: Cell<f32> = const { Cell::new(1.0) };
    static FONTS: RefCell<Vec<(dz::Type, usize)>> = const { RefCell::new(Vec::new()) };
    static GLYPHS: RefCell<Vec<(u32, &'static str)>> = const { RefCell::new(Vec::new()) };
}

fn sc(v: i32) -> i32 { (v as f32 * SCALE.get()).round() as i32 }
/// A corner radius as the diameter `fill` wants.
fn rr(r: i32) -> i32 { sc(r * G2).min(sc(G200)) }
fn card() -> u32 { crate::style::card() }

fn font(px: i32, weight: i32, face: &str) -> HFONT {
    unsafe { CreateFontW(-sc(px), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, w(face).as_ptr()) }
}
/// One font per type-scale step, kept for the menu's life (freed by `track`).
fn cfont(t: dz::Type) -> HFONT {
    FONTS.with_borrow_mut(|v| {
        if let Some(&(_, f)) = v.iter().find(|(k, _)| *k == t) { return f as HFONT; }
        let f = font(t.px, t.weight, t.face());
        v.push((t, f as usize));
        f
    })
}
fn gfont(px: i32) -> HFONT { cfont_icon(px) }
fn cfont_icon(px: i32) -> HFONT {
    // the icon face at `px`: keyed by a weight no text step uses
    cfont_keyed(dz::Type { px, weight: 1, display: false }, crate::style::icon_face(), 400)
}
fn cfont_keyed(t: dz::Type, face: &str, weight: i32) -> HFONT {
    FONTS.with_borrow_mut(|v| {
        if let Some(&(_, f)) = v.iter().find(|(k, _)| *k == t) { return f as HFONT; }
        let f = font(t.px, weight, face);
        v.push((t, f as usize));
        f
    })
}
fn free_fonts() { FONTS.with_borrow_mut(|v| for (_, f) in v.drain(..) { unsafe { DeleteObject(f as _) }; }); }

unsafe fn text(dc: HDC, s: &str, mut r: RECT, c: u32, flags: u32) {
    SetTextColor(dc, c);
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, flags | DT_SINGLELINE | DT_VCENTER | DT_NOPREFIX | DT_END_ELLIPSIS);
}

/// Fills `r` (right / bottom exclusive) in `c`; `rad` > 0 rounds the corners (rad = corner diameter), anti-aliased.
unsafe fn fill(dc: HDC, r: RECT, c: u32, rad: i32) {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (wd, ht) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if wd <= 0.0 || ht <= 0.0 { return; }
    let mut g: *mut GpGraphics = null_mut();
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
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + wd - d, y + ht - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + ht - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255), &mut br); // COLORREF -> ARGB
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

const CLASS: &str = "OxydeCMenu";
const ITEM_H: i32 = dz::H_CONTROL;
const SEP_H: i32 = dz::ESP_8 + 1;
const PAD: i32 = dz::ESP_4; // between the card's edge and the items
const MIN_W: i32 = 220;
const MAX_W: i32 = 460;

/// Called by the menu for what only the shell's `IContextMenu2` can do: `(WM_INITMENUPOPUP | WM_MEASUREITEM | WM_DRAWITEM, wp, lp)`.
pub type Owner<'a> = &'a dyn Fn(u32, usize, isize);

struct Item {
    id: u32,
    label: String,
    hint: String,
    sep: bool,
    disabled: bool,
    checked: bool,
    default: bool,
    quick: bool, // one of the icon row at the top (cut, copy, rename, share, delete): icon only, side by side
    bmp: HBITMAP,
    glyph: &'static str, // the charter's icon when the item brings no image of its own
    owner_data: Option<usize>, // MFT_OWNERDRAW: its dwItemData
    sub: HMENU,
}

struct Level {
    hwnd: HWND,
    items: Vec<Item>,
    rects: Vec<RECT>, // client coordinates
    hot: i32,
    from: i32, // the item of the parent that opened this level
}

thread_local! {
    static ORGANIZE: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    static LEVELS: RefCell<Vec<Level>> = const { RefCell::new(Vec::new()) };
    static DONE: RefCell<Option<i32>> = const { RefCell::new(None) };
    static OWNER: RefCell<Option<OwnerSlot>> = const { RefCell::new(None) };
    static OPEN_AT: RefCell<(i32, i32)> = const { RefCell::new((-1, -1)) }; // (level, item) waiting for the submenu delay
}

/// Icons for the next menu's entries by command id (a plain menu has no room for an image): `(id, glyph)`.
pub fn glyphs(v: &[(u32, &'static str)]) { GLYPHS.with_borrow_mut(|g| *g = v.to_vec()); }

/// The next menu opened is a file menu: its entries are sorted by category (most used first) and every action gets an icon.
pub fn organize_next() { ORGANIZE.set(true); }

// (group, label, exact, icon). Groups, in order: 0 open / create, 1 edit, 2 organise, 3 view, 4 share and archive, 5 other apps,
// 6 tools, 7 system. Inside a group the order is the one of this table; the longest matching label wins.
use dz::icon as ic;
const RULES: &[(u8, &str, bool, &str)] = &[
    (0, "ouvrir", true, ic::FOLDER_OPEN),
    (0, "nouveau", true, ic::ADD),
    (0, "ouvrir avec", false, ic::NEW_WINDOW),
    (0, "modifier dans le bloc-notes", false, ic::EDIT), // right under "Ouvrir avec"
    (0, "modifier", true, ic::EDIT),
    (0, "imprimer", true, ic::PRINT),
    (0, "nouveau dossier", false, ic::NEW_FOLDER),
    (0, "nouveau fichier", false, ic::FILE),
    (0, "coller", true, ic::PASTE),
    (1, "couper", true, ic::CUT),
    (1, "copier", true, ic::COPY),
    (1, "copier en tant que chemin", false, ic::COPY),
    (1, "renommer", true, ic::RENAME),
    (1, "supprimer", true, ic::DELETE),
    (2, "favoris", false, ic::FAVORITE),
    (2, "épingler à l", false, ic::PIN),
    (2, "épingler au menu", false, ic::PIN),
    (2, "épingler aux", false, ic::PIN),
    (2, "détacher", false, ic::UNPIN),
    (2, "créer un raccourci", false, ic::LINK),
    (2, "envoyer vers", false, ic::SEND),
    (3, "icônes du bureau", false, ic::VIEW),
    (3, "actualiser", true, ic::REFRESH),
    (4, "7-zip", false, ic::ARCHIVE),
    (4, "partager", true, ic::SHARE),
    (4, "accorder l'accès", false, ic::USER),
    (4, "accorder l’accès", false, ic::USER),
    (6, "priorité", false, ic::BOOST),
    (6, "cœurs du processeur", false, ic::TM_PERFORMANCE),
    (6, "ouvrir cmd", false, ic::TERMINAL),
    (6, "administrateur", false, ic::ADMIN),
    (6, "git", true, ic::CODE), // le sous-menu « Git »
    (6, "open git", false, ic::CODE),
    (6, "visual studio", false, ic::CODE),
    (6, "bitlocker", false, ic::LOCK),
    (6, "formater", false, ic::CLEAR),
    (7, "paramètres d", false, ic::DISPLAY),
    (7, "personnaliser", true, ic::PERSONALIZE),
    (7, "propriétés", true, ic::INFO),
];

fn norm(label: &str) -> String { label.trim().trim_end_matches('…').trim_end_matches("...").to_lowercase() }

/// (group, rank in the table, icon) of a label; None for what the table does not know.
fn classify(label: &str) -> Option<(u8, usize, &'static str)> {
    let l = norm(label);
    // the player's entries sit with the other applications', not at the very top
    if l.contains("vlc") { return Some((5, 0, if l.contains("liste") { ic::ADD } else { ic::PLAY })); }
    RULES.iter().enumerate()
        .filter(|(_, (_, pat, exact, _))| if *exact { l == *pat } else { l.contains(pat) })
        .max_by_key(|(_, (_, pat, ..))| pat.len())
        .map(|(i, (g, _, _, glyph))| (*g, i, *glyph))
}

/// Sorts a file menu by category, a separator between two categories; "Properties" stays last.
fn organize(items: Vec<Item>) -> Vec<Item> {
    // the quick actions leave the list for the icon row on top
    let (mut quick, items): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| !i.sep && i.sub.is_null() && i.owner_data.is_none() && QUICK.iter().any(|q| norm(&i.label) == q.0));
    quick.sort_by_key(|i| QUICK.iter().position(|q| norm(&i.label) == q.0));
    // Windows and an installed app can both offer « Partager » (or any other quick action): one button each
    let mut seen: Vec<String> = vec![];
    quick.retain(|i| { let l = norm(&i.label); let new = !seen.contains(&l); if new { seen.push(l); } new });
    quick.retain(|i| !(norm(&i.label) == "coller" && i.disabled)); // rien à coller : pas de bouton
    for q in quick.iter_mut() { q.quick = true; q.glyph = QUICK.iter().find(|x| norm(&q.label) == x.0).map_or("", |x| x.1); }
    let items = group_apps(items);
    let mut keyed: Vec<(u8, usize, usize, Item)> = items.into_iter().filter(|i| !i.sep).enumerate()
        .map(|(pos, it)| { let (g, r) = classify(&it.label).map_or((5, 0), |(g, r, _)| (g, r)); (g, r, pos, it) })
        .collect();
    keyed.sort_by_key(|(g, r, pos, _)| (*g, *r, *pos));
    let mut out: Vec<Item> = vec![];
    let mut last = None;
    for (g, _, _, it) in keyed {
        if last.is_some_and(|l| l != g) { out.push(Item { id: 0, label: String::new(), hint: String::new(), sep: true, disabled: false, checked: false, default: false, quick: false, bmp: null_mut(), glyph: "", owner_data: None, sub: null_mut() }); }
        last = Some(g);
        out.push(it);
    }
    if quick.is_empty() { return out; }
    if !out.is_empty() { quick.push(Item { id: 0, label: String::new(), hint: String::new(), sep: true, disabled: false, checked: false, default: false, quick: false, bmp: null_mut(), glyph: "", owner_data: None, sub: null_mut() }); }
    quick.extend(out);
    quick
}

/// An application that adds several entries gets one submenu of its own: (name, icon, label parts of its entries).
const APP_GROUPS: &[(&str, &str, &[&str])] = &[
    ("OneDrive", ic::CLOUD, &["onedrive", "conserver sur cet appareil", "libérer de l'espace", "libérer de l’espace", "partager un lien", "afficher en ligne", "consulter en ligne", "copier le lien", "gérer l'accès", "gérer l’accès", "historique des versions"]),
    ("Nextcloud", ic::CLOUD, &["nextcloud"]),
    ("VLC", ic::PLAY, &["vlc"]),
    ("Git", ic::CODE, &["git gui here", "git bash here"]),
];

/// Gathers the entries of each application of `APP_GROUPS` into a submenu (only when it has at least two: one alone stays where it is).
fn group_apps(items: Vec<Item>) -> Vec<Item> {
    let mut items = items;
    for (name, glyph, parts) in APP_GROUPS {
        let mine = |i: &Item| !i.sep && i.owner_data.is_none() && i.sub.is_null() && !i.quick && { let l = norm(&i.label); parts.iter().any(|p| l.contains(p)) };
        if items.iter().filter(|i| mine(i)).count() < 2 { continue; }
        let (group, rest): (Vec<Item>, Vec<Item>) = items.into_iter().partition(|i| mine(i));
        items = rest;
        unsafe {
            let sub = CreatePopupMenu();
            for g in &group {
                let l = w(&g.label);
                let mut mi: MENUITEMINFOW = std::mem::zeroed();
                mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
                mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_STRING | if g.bmp.is_null() { 0 } else { MIIM_BITMAP };
                mi.fType = MFT_STRING;
                mi.fState = if g.disabled { MFS_DISABLED } else { 0 };
                mi.wID = g.id;
                mi.dwTypeData = l.as_ptr() as *mut u16;
                mi.hbmpItem = g.bmp;
                InsertMenuItemW(sub, GetMenuItemCount(sub) as u32, 1, &mi);
            }
            items.push(Item { id: 0, label: name.to_string(), hint: String::new(), sep: false, disabled: false, checked: false, default: false, quick: false, bmp: null_mut(), glyph, owner_data: None, sub });
        }
    }
    items
}

/// Visual Studio's entries only mean something when the IDE is there (`devenv.exe` of some edition): the shell keeps its
/// entries after an uninstall, and an empty `Microsoft Visual Studio` folder is not an install.
fn vs_installed() -> bool {
    ["ProgramFiles", "ProgramFiles(x86)"].iter().filter_map(std::env::var_os).any(|pf| {
        let root = std::path::Path::new(&pf).join("Microsoft Visual Studio");
        std::fs::read_dir(root).into_iter().flatten().flatten().any(|version| {
            std::fs::read_dir(version.path()).into_iter().flatten().flatten().any(|edition| edition.path().join(r"Common7\IDE\devenv.exe").is_file())
        })
    })
}

/// Entries nobody asked for (rotate, scan, previous versions, library, "New", sort / group / view of the folder): dropped from every menu.
const DROP: &[&str] = &["accès rapide", "accorder l'accès", "accorder l’accès", "pivoter", "analyser avec", "restaurer les versions", "inclure dans la bibliothèque", "grouper", "organiser les icônes", "trier", "éléments masqués", "ouvrir dans le terminal", "ouvrir dans terminal", "ouvrir dans windows terminal", "couleur du dossier", "windows media", "déplacer vers onedrive", "déplacer vers one drive"];
/// Des applications proposées dans « Ouvrir avec » dont on ne veut pas (nom exact).
const DROP_EXACT: &[&str] = &["paint", "visionneuse de photos windows", "visionneuse de photos"];
/// Les anciennes applications de Windows que « Modifier avec … » propose encore (début du nom).
const LEGACY_EDITORS: &[&str] = &["paint", "visionneuse", "windows photo viewer", "éditeur vidéo", "wordpad", "windows media"];

/// « Modifier avec Paint », « Modifier avec Visionneuse d'images »… : une application que Windows n'entretient plus.
fn legacy_edit_with(l: &str) -> bool {
    ["modifier avec ", "edit with "].iter().find_map(|p| l.strip_prefix(p)).is_some_and(|app| LEGACY_EDITORS.iter().any(|a| app.starts_with(a)))
}

fn dropped(label: &str) -> bool {
    dropped_with(label, vs_installed)
}

/// `dropped`, with the Visual Studio test given (a closure: it reads the disk, and only entries that name Visual Studio ask).
fn dropped_with(label: &str, vs: impl FnOnce() -> bool) -> bool {
    let l = norm(label);
    l == "ouvrir" /* le double clic ouvre */ || DROP_EXACT.contains(&l.as_str()) || DROP.iter().any(|d| l.contains(d)) || legacy_edit_with(&l)
        || (l.contains("visual studio") && !l.contains("code") && !vs()) // "Open with Visual Studio" left by a removed install
}

/// Quick actions, in the order of the icon row: (label starts with, glyph).
const QUICK: &[(&str, &str)] = &[("couper", ic::CUT), ("copier", ic::COPY), ("coller", ic::PASTE), ("renommer", ic::RENAME), ("partager", ic::SHARE), ("supprimer", ic::DELETE)];

use crate::wstr::wide as w;

#[cfg(test)]
mod tests;
mod bitmap;

unsafe fn read(hm: HMENU, owner: Owner, parent_init: bool) -> Vec<Item> {
    if parent_init { owner(WM_INITMENUPOPUP, hm as usize, 0); }
    let mut v = vec![];
    for pos in 0..GetMenuItemCount(hm).max(0) {
        let mut buf = [0u16; 512];
        let mut mi: MENUITEMINFOW = std::mem::zeroed();
        mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
        mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_STATE | MIIM_SUBMENU | MIIM_BITMAP | MIIM_DATA | MIIM_STRING;
        mi.dwTypeData = buf.as_mut_ptr();
        mi.cch = 511;
        if GetMenuItemInfoW(hm, pos as u32, 1, &mut mi) == 0 { continue; }
        if mi.fState & MFS_HILITE != 0 && false { continue; }
        let sep = mi.fType & MFT_SEPARATOR != 0;
        let ownerdraw = mi.fType & MFT_OWNERDRAW != 0;
        let raw = String::from_utf16_lossy(&buf[..(mi.cch as usize).min(511)]);
        let (label, hint) = match raw.split_once('\t') { Some((a, b)) => (a.to_string(), b.to_string()), None => (raw, String::new()) };
        // "&Open" -> "Open", "&&" -> "&"
        let mut clean = String::new();
        let mut it = label.chars().peekable();
        while let Some(c) = it.next() {
            if c == '&' { if it.peek() == Some(&'&') { clean.push('&'); it.next(); } } else { clean.push(c); }
        }
        let bmp = if (mi.hbmpItem as usize) > 11 { mi.hbmpItem } else { null_mut() }; // HBMMENU_* are small ints: no image
        v.push(Item {
            id: mi.wID,
            label: clean,
            hint,
            sep,
            disabled: mi.fState & (MFS_DISABLED | MFS_GRAYED) != 0,
            checked: mi.fState & MFS_CHECKED != 0,
            default: mi.fState & MFS_DEFAULT != 0,
            quick: false,
            bmp,
            glyph: "",
            owner_data: ownerdraw.then_some(mi.dwItemData),
            sub: mi.hSubMenu,
        });
    }
    // "Add to favourites" comes from the shell and from us: one is enough (ours, the highest id)
    let fav = |i: &Item| !i.sep && norm(&i.label).contains("favoris");
    let best = v.iter().filter(|i| fav(i)).map(|i| i.id).max();
    v.retain(|i| i.sep || (!dropped(&i.label) && (!fav(i) || Some(i.id) == best)));
    // a separator at the ends or twice in a row says nothing
    let mut out: Vec<Item> = vec![];
    for it in v {
        if it.sep && out.last().is_none_or(|l| l.sep) { continue; }
        out.push(it);
    }
    while out.last().is_some_and(|l| l.sep) { out.pop(); }
    out
}

unsafe fn measure(items: &mut [Item], owner: Owner) -> (Vec<i32>, i32) {
    let dc = GetDC(null_mut());
    let of = SelectObject(dc, cfont(dz::BODY) as _);
    let mut widest = 0;
    let mut hs = vec![];
    for it in items.iter() {
        if it.sep { hs.push(sc(SEP_H)); continue; }
        if it.quick { hs.push(sc(ITEM_H)); continue; }
        let mut h = sc(ITEM_H);
        let mut wd;
        if let Some(data) = it.owner_data {
            let mut m: MEASUREITEMSTRUCT = std::mem::zeroed();
            m.CtlType = ODT_MENU;
            m.itemID = it.id;
            m.itemData = data;
            owner(WM_MEASUREITEM, 0, &mut m as *mut _ as isize);
            wd = m.itemWidth as i32;
            h = h.max(m.itemHeight as i32);
        } else {
            let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
            DrawTextW(dc, w(&it.label).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
            wd = sc(dz::ESP_12 + dz::ICON_S + dz::ESP_8) + r.right + sc(dz::ESP_16);
            if !it.hint.is_empty() {
                let mut hr = RECT { left: 0, top: 0, right: 0, bottom: 0 };
                DrawTextW(dc, w(&it.hint).as_ptr(), -1, &mut hr, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                wd += hr.right + sc(dz::ESP_24);
            }
            if !it.sub.is_null() { wd += sc(dz::ESP_16); }
        }
        hs.push(h);
        widest = widest.max(wd);
    }
    SelectObject(dc, of);
    ReleaseDC(null_mut(), dc);
    (hs, (widest + 2 * sc(PAD)).clamp(sc(MIN_W), sc(MAX_W)))
}

unsafe fn work_area(pt: POINT) -> RECT {
    let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = std::mem::zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(mon, &mut mi);
    mi.rcWork
}

/// Opens a level for `hm` at screen `(x, y)`; `side_x` = where to put it instead if it does not fit on the right (a submenu opens
/// on its parent's left then).
unsafe fn open_level(hm: HMENU, x: i32, y: i32, side_x: i32, from: i32, owner: Owner, init: bool) {
    let mut items = read(hm, owner, init);
    if items.is_empty() { return; }
    if from < 0 { bitmap::clear(); } // les images du menu précédent n'existent plus : une poignée réutilisée ne doit pas retrouver l'ancienne
    if from < 0 && ORGANIZE.replace(false) { items = organize(items); }
    // an icon for every action: the table's, else the one of the item that opened this submenu, else a generic one
    let parent = LEVELS.with_borrow(|l| l.last().and_then(|p| p.items.get(from.max(0) as usize)).map(|i| i.glyph)).filter(|_| from >= 0);
    for it in items.iter_mut().filter(|i| !i.sep && !i.quick && i.bmp.is_null() && !i.checked && i.owner_data.is_none()) {
        if let Some(g) = GLYPHS.with_borrow(|g| g.iter().find(|x| x.0 == it.id && it.id != 0).map(|x| x.1)) { it.glyph = g; continue; }
        it.glyph = classify(&it.label).map(|c| c.2).or(parent).unwrap_or(ic::APPS);
    }
    let (hs, width) = measure(&mut items, owner);
    let mut rects = vec![];
    let mut yy = sc(PAD) + 1;
    let nq = items.iter().filter(|i| i.quick).count() as i32;
    let cells = nq.max(4); // peu de boutons : alignés à gauche, pas étirés sur toute la largeur
    let (inner_l, inner_w) = (sc(PAD) + 1, width - 2 * (sc(PAD) + 1));
    let mut qi = 0;
    for (k, h) in hs.iter().enumerate() {
        if items[k].quick {
            rects.push(RECT { left: inner_l + inner_w * qi / cells, top: yy, right: inner_l + inner_w * (qi + 1) / cells, bottom: yy + h });
            qi += 1;
            if qi == nq { yy += h; }
            continue;
        }
        rects.push(RECT { left: sc(PAD) + 1, top: yy, right: width - sc(PAD) - 1, bottom: yy + h });
        yy += h;
    }
    let height = yy + sc(PAD) + 1;
    let wa = work_area(POINT { x, y });
    let mut px = if x + width > wa.right { if side_x >= 0 { side_x - width } else { wa.right - width } } else { x };
    px = px.max(wa.left);
    let py = if y + height > wa.bottom { (y - height).max(wa.top).max(wa.bottom - height) } else { y };
    let hi = GetModuleHandleW(null());
    let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, w(CLASS).as_ptr(), null(), WS_POPUP, px, py, width, height, null_mut(), null_mut(), hi, null());
    if hwnd.is_null() { return; }
    let set = |a: u32, v: i32| DwmSetWindowAttribute(hwnd, a, &v as *const i32 as *const _, 4);
    set(20, (!crate::style::style().light()) as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND: smooth corners and the system shadow
    set(34, dz::bord() as i32); // DWMWA_BORDER_COLOR
    SetWindowPos(hwnd, HWND_TOPMOST, px, py, width, height, SWP_NOACTIVATE | SWP_SHOWWINDOW);
    LEVELS.with_borrow_mut(|l| l.push(Level { hwnd, items, rects, hot: -1, from }));
}

fn close_from(depth: usize) {
    let gone: Vec<HWND> = LEVELS.with_borrow_mut(|l| l.drain(depth.min(l.len())..).map(|x| x.hwnd).collect());
    if LEVELS.with_borrow(|l| l.is_empty()) { bitmap::clear(); }
    for h in gone { unsafe { DestroyWindow(h) }; }
}

unsafe fn level_at(pt: POINT) -> Option<usize> {
    LEVELS.with_borrow(|l| (0..l.len()).rev().find(|&i| { let mut r: RECT = std::mem::zeroed(); GetWindowRect(l[i].hwnd, &mut r); pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom }))
}

unsafe fn item_at(depth: usize, pt: POINT) -> i32 {
    LEVELS.with_borrow(|l| {
        let lv = &l[depth];
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(lv.hwnd, &mut wr);
        let (x, y) = (pt.x - wr.left, pt.y - wr.top);
        lv.rects.iter().position(|r| x >= r.left && x < r.right && y >= r.top && y < r.bottom && true).map_or(-1, |i| i as i32)
    })
}

/// Hover: the item lights up; one with a submenu opens it after a short delay (a click opens it at once).
unsafe fn set_hot(depth: usize, i: i32, owner: Owner, now: bool) {
    let (changed, sub) = LEVELS.with_borrow_mut(|l| {
        let Some(lv) = l.get_mut(depth) else { return (false, null_mut()) };
        let ok = i >= 0 && lv.items.get(i as usize).is_some_and(|it| !it.sep && !it.disabled);
        let i = if ok { i } else { -1 };
        let ch = lv.hot != i;
        lv.hot = i;
        (ch, if ok { lv.items[i as usize].sub } else { null_mut() })
    });
    if changed {
        // leaving an item closes the submenus it opened, unless the pointer goes into one of them
        let keep = LEVELS.with_borrow(|l| l.get(depth + 1).is_some_and(|n| n.from == i));
        if !keep { close_from(depth + 1); }
        if let Some(h) = LEVELS.with_borrow(|l| l.get(depth).map(|x| x.hwnd)) { InvalidateRect(h, null(), 0); }
        if !sub.is_null() {
            if now { open_sub(depth, i, owner); } else {
                OPEN_AT.set((depth as i32, i));
                if let Some(h) = LEVELS.with_borrow(|l| l.first().map(|x| x.hwnd)) { SetTimer(h, 1, 220, None); }
            }
        }
    }
}

unsafe fn open_sub(depth: usize, i: i32, owner: Owner) {
    let Some((sub, x, y, left)) = LEVELS.with_borrow(|l| {
        let lv = l.get(depth)?;
        let it = lv.items.get(i as usize)?;
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(lv.hwnd, &mut wr);
        let r = lv.rects[i as usize];
        Some((it.sub, wr.right - 2, wr.top + r.top - sc(PAD), wr.left + 2))
    }) else { return };
    if LEVELS.with_borrow(|l| l.get(depth + 1).is_some_and(|n| n.from == i)) { return; }
    close_from(depth + 1);
    open_level(sub, x, y, left, i, owner, true);
}

unsafe fn paint(hwnd: HWND, owner: Owner) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, cr.right, cr.bottom));
    let old = SelectObject(dc, bmp as _);
    fill(dc, cr, dz::bord(), rr(dz::R_CARD));
    fill(dc, RECT { left: 1, top: 1, right: cr.right - 1, bottom: cr.bottom - 1 }, card(), rr(dz::R_CARD) - sc(G2));
    SetBkMode(dc, TRANSPARENT as i32);
    let (f_txt, f_strong, f_glyph) = (cfont(dz::BODY), cfont(dz::BODY_STRONG), gfont(dz::ICON_S) as HFONT);
    LEVELS.with_borrow(|l| {
        let Some(lv) = l.iter().find(|x| x.hwnd == hwnd) else { return };
        for (i, it) in lv.items.iter().enumerate() {
            let r = lv.rects[i];
            if it.sep {
                fill(dc, RECT { left: r.left + sc(dz::ESP_8), top: (r.top + r.bottom) / 2, right: r.right - sc(dz::ESP_8), bottom: (r.top + r.bottom) / 2 + 1 }, dz::divider(), 0);
                continue;
            }
            let hot = lv.hot == i as i32;
            if hot { fill(dc, r, dz::row_hover(), rr(dz::R_ITEM)); }
            if let Some(data) = it.owner_data {
                let mut d: DRAWITEMSTRUCT = std::mem::zeroed();
                d.CtlType = ODT_MENU;
                d.itemID = it.id;
                d.itemAction = ODA_DRAWENTIRE;
                d.itemState = if hot { ODS_SELECTED } else { 0 } | if it.disabled { ODS_DISABLED | ODS_GRAYED } else { 0 };
                d.hDC = dc;
                d.rcItem = r;
                d.itemData = data;
                owner(WM_DRAWITEM, 0, &mut d as *mut _ as isize);
                continue;
            }
            let ink = if it.disabled { dz::discret() } else { dz::texte() };
            if it.quick {
                SelectObject(dc, f_glyph as _);
                text(dc, it.glyph, r, if it.disabled { dz::discret() } else { dz::glyphe_teinte(it.glyph).unwrap_or(dz::texte()) }, DT_CENTER);
                continue;
            }
            let icon_box = RECT { left: r.left + sc(dz::ESP_12), top: r.top, right: r.left + sc(dz::ESP_12 + dz::ICON_S), bottom: r.bottom };
            if !it.bmp.is_null() && !it.checked {
                draw_bitmap(dc, it.bmp, icon_box, it.disabled);
            } else if !it.glyph.is_empty() && !it.checked {
                SelectObject(dc, f_glyph as _);
                text(dc, it.glyph, icon_box, if it.disabled { dz::discret() } else { dz::glyphe_teinte(it.glyph).unwrap_or(dz::atone()) }, DT_CENTER);
            } else if it.checked {
                SelectObject(dc, f_glyph as _);
                text(dc, dz::icon::CHECK, icon_box, ink, DT_CENTER);
            }
            SelectObject(dc, (if it.default { f_strong } else { f_txt }) as _);
            let tx = r.left + sc(dz::ESP_12 + dz::ICON_S + dz::ESP_8);
            let right = r.right - sc(if it.sub.is_null() { dz::ESP_12 } else { dz::ESP_28 });
            text(dc, &it.label, RECT { left: tx, top: r.top, right, bottom: r.bottom }, ink, DT_LEFT);
            if !it.hint.is_empty() {
                SelectObject(dc, f_txt as _);
                text(dc, &it.hint, RECT { left: tx, top: r.top, right, bottom: r.bottom }, dz::atone(), DT_RIGHT);
            }
            if !it.sub.is_null() {
                SelectObject(dc, f_glyph as _);
                text(dc, dz::icon::CHEVRON_RIGHT, RECT { left: r.right - sc(dz::ESP_28), top: r.top, right: r.right - sc(dz::ESP_8), bottom: r.bottom }, dz::atone(), DT_CENTER);
            }
        }
    });
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, old);
    DeleteObject(bmp as _);
    DeleteDC(dc);
    EndPaint(hwnd, &ps);
}

/// The item's image at the charter's icon size. The system's `AlphaBlend` stretches by nearest neighbour (pixelated, a 16 px
/// image on a 125 % screen), so the image is resampled here (bilinear, 4 x 4 samples a pixel, premultiplied alpha) and drawn 1:1.
unsafe fn draw_bitmap(dc: HDC, bmp: HBITMAP, into: RECT, dim: bool) {
    let s = sc(dz::ICON_S);
    let (x, y) = ((into.left + into.right - s) / 2, (into.top + into.bottom - s) / 2);
    let out = bitmap::ready(dc, bmp, s);
    if out.is_null() { return; }
    let mdc = CreateCompatibleDC(dc);
    let old = SelectObject(mdc, out as _);
    AlphaBlend(dc, x, y, s, s, mdc, 0, 0, s, s, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: if dim { 110 } else { 255 }, AlphaFormat: AC_SRC_ALPHA as u8 });
    SelectObject(mdc, old);
    DeleteDC(mdc);
}
fn with_owner<R>(f: impl FnOnce(Owner) -> R) -> R {
    let p = OWNER.with_borrow(|o| o.map(|x| x.1));
    match p {
        Some(p) => f(unsafe { &*p }),
        None => f(&|_, _, _| {}),
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => { with_owner(|o| paint(h, o)); 0 }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_TIMER if wp == 1 => {
            KillTimer(h, 1);
            let (d, i) = OPEN_AT.with_borrow(|o| *o);
            let still = LEVELS.with_borrow(|l| l.get(d as usize).is_some_and(|lv| lv.hot == i));
            if d >= 0 && still { with_owner(|o| open_sub(d as usize, i, o)); }
            0
        }
        WM_TIMER if wp == 2 => {
            // the menu follows the window it belongs to: another window in front closes it
            if let Some((owner, _)) = OWNER.with_borrow(|o| *o).filter(|_| std::env::var_os("OXYDE_PREVIEW").is_none()) {
                let fg = GetForegroundWindow();
                if !fg.is_null() && GetAncestor(fg, GA_ROOTOWNER) != GetAncestor(owner, GA_ROOT) && fg != owner && !LEVELS.with_borrow(|l| l.iter().any(|x| x.hwnd == fg)) { DONE.set(Some(0)); }
            }
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

unsafe fn pick(depth: usize, i: i32, owner: Owner) {
    let Some((id, has_sub, ok)) = LEVELS.with_borrow(|l| l.get(depth).and_then(|lv| lv.items.get(i as usize)).map(|it| (it.id, !it.sub.is_null(), !it.sep && !it.disabled))) else { return };
    if !ok { return; }
    if has_sub { set_hot(depth, i, owner, true); open_sub(depth, i, owner); } else { DONE.set(Some(id as i32)); }
}

unsafe fn key(vk: u32, owner: Owner) {
    let depth = LEVELS.with_borrow(|l| l.len()).saturating_sub(1);
    let (n, hot) = LEVELS.with_borrow(|l| (l[depth].items.len() as i32, l[depth].hot));
    let enabled = |i: i32| LEVELS.with_borrow(|l| l[depth].items.get(i as usize).is_some_and(|it| !it.sep && !it.disabled));
    let step = |from: i32, d: i32| { let mut i = from; for _ in 0..n { i = (i + d).rem_euclid(n); if enabled(i) { return i; } } -1 };
    match vk as u16 {
        VK_ESCAPE => if depth == 0 { DONE.set(Some(0)) } else { close_from(depth) },
        VK_DOWN => set_hot(depth, step(if hot < 0 { -1 } else { hot }, 1), owner, false),
        VK_UP => set_hot(depth, step(if hot < 0 { 0 } else { hot }, -1), owner, false),
        VK_HOME => set_hot(depth, step(-1, 1), owner, false),
        VK_END => set_hot(depth, step(0, -1), owner, false),
        VK_RIGHT => if hot >= 0 { pick_sub_only(depth, hot, owner) },
        VK_LEFT => if depth > 0 { close_from(depth) } else { DONE.set(Some(0)) },
        VK_RETURN | VK_SPACE if hot >= 0 => pick(depth, hot, owner),
        _ => {}
    }
}

unsafe fn pick_sub_only(depth: usize, i: i32, owner: Owner) {
    if LEVELS.with_borrow(|l| l[depth].items[i as usize].sub.is_null()) { return; }
    pick(depth, i, owner);
    let d = LEVELS.with_borrow(|l| l.len()).saturating_sub(1);
    if d > depth { set_hot(d, 0, owner, false); let n = LEVELS.with_borrow(|l| l[d].items.iter().position(|it| !it.sep && !it.disabled)); if let Some(n) = n { set_hot(d, n as i32, owner, false); } }
}

/// The scale of the monitor the menu opens on (a per-monitor DPI of 96 / 120 / 144...): the system DPI of the primary screen would
/// make the menu too big or too small on a second screen, and Windows would then stretch what we drew.
unsafe fn monitor_scale(pt: POINT) -> f32 {
    use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_PER_MONITOR_AWARE, GetAwarenessFromDpiAwarenessContext, GetDpiForMonitor, GetThreadDpiAwarenessContext, MDT_EFFECTIVE_DPI};
    let (mut dx, mut dy) = (0u32, 0u32);
    // only a per-monitor aware process draws at the real pixels of each screen; a system-aware one is stretched by Windows anyway
    let per_monitor = GetAwarenessFromDpiAwarenessContext(GetThreadDpiAwarenessContext()) == DPI_AWARENESS_PER_MONITOR_AWARE;
    if per_monitor && GetDpiForMonitor(MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST), MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 { return dx as f32 / 96.0; }
    let sdc = GetDC(null_mut());
    let s = GetDeviceCaps(sdc, LOGPIXELSX as i32) as f32 / 96.0;
    ReleaseDC(null_mut(), sdc);
    s
}

/// Shows `hm` at screen point `pt` and returns the picked command id, 0 when dismissed. The menu is not destroyed. `owner` forwards
/// the shell's `IContextMenu2` messages (a no-op closure for a plain menu).
///
/// # Safety
/// `parent` et `hm` doivent être valides ; à appeler depuis le thread qui possède `parent`.
pub unsafe fn track(parent: HWND, hm: HMENU, pt: POINT, owner: Owner) -> i32 {
    use windows_sys::Win32::Graphics::GdiPlus::{GdiplusStartup, GdiplusStartupInput};
    static GDIP: std::sync::Once = std::sync::Once::new();
    GDIP.call_once(|| { let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed()); inp.GdiplusVersion = 1; GdiplusStartup(&mut tok, &inp, null_mut()); });
    SCALE.set(monitor_scale(pt));
    crate::win::Class::new(CLASS, Some(proc)).style(CS_DROPSHADOW).register();
    // the closure outlives this call only through the thread-local, cleared before returning
    let ptr: *const (dyn Fn(u32, usize, isize) + '_) = owner;
    let ptr: *const (dyn Fn(u32, usize, isize) + 'static) = std::mem::transmute(ptr);
    OWNER.set(Some((parent, ptr)));
    DONE.set(None);
    OPEN_AT.set((-1, -1));
    open_level(hm, pt.x, pt.y, -1, -1, owner, false);
    let Some(first) = LEVELS.with_borrow(|l| l.first().map(|x| x.hwnd)) else { OWNER.set(None); return 0 };
    SetCapture(first);
    SetTimer(first, 2, 200, None);
    let mut msg: MSG = std::mem::zeroed();
    while DONE.with_borrow(|d| d.is_none()) && GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
        match msg.message {
            WM_KEYDOWN | WM_SYSKEYDOWN => { key(msg.wParam as u32, owner); continue; }
            WM_KEYUP | WM_SYSKEYUP | WM_CHAR | WM_SYSCHAR => continue,
            WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONDOWN | WM_RBUTTONUP | WM_MBUTTONDOWN | WM_NCMOUSEMOVE => {
                let mut p: POINT = std::mem::zeroed();
                GetCursorPos(&mut p);
                let at = level_at(p);
                match msg.message {
                    WM_MOUSEMOVE | WM_NCMOUSEMOVE => if let Some(d) = at { let i = item_at(d, p); set_hot(d, i, owner, false); },
                    WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => if at.is_none() { DONE.set(Some(0)) },
                    _ => if let Some(d) = at { let i = item_at(d, p); if i >= 0 && !(msg.message == WM_RBUTTONUP && false) { pick(d, i, owner); } },
                }
                continue;
            }
            WM_QUIT => { PostQuitMessage(msg.wParam as i32); DONE.set(Some(0)); break; }
            _ => {}
        }
        TranslateMessage(&msg);
        DispatchMessageW(&msg);
    }
    ReleaseCapture();
    close_from(0);
    OWNER.set(None);
    free_fonts();
    GLYPHS.with_borrow_mut(|g| g.clear());
    DONE.take().unwrap_or(0)
}
