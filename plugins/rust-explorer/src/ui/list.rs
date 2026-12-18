//! The file list: painted rows and thumbnails, sync badges, column widths kept per user, the list subclass (hover, clicks).
use super::*;

pub const ROW_H: i32 = dz::H_ROW_S; // Windows 11's details rows are ~28

/// Table header: fond_2 (charter); in the dark theme the card is fond_2 already, so the header takes the page tone.
pub(crate) fn header_bg() -> u32 { if oxyde_common::style::style().light() { dz::fond_2() } else { dz::fond() } }

/// Details rows get ROW_H tall through an empty 1 px wide state image list (a row is as tall as its tallest image).
/// Off for the thumbnail view, where a state image would take room next to every thumbnail.
pub fn row_height(list: HWND, on: bool) {
    unsafe {
        let il = if on { ImageList_Create(1, sc(ROW_H), ILC_COLOR32, 1, 1) as isize } else { 0 };
        let old = SendMessageW(list, LVM_SETIMAGELIST, LVSIL_STATE as usize, il);
        if old != 0 { ImageList_Destroy(old as _); }
    }
}

thread_local! {
    pub(crate) static ROWHOT: Cell<isize> = const { Cell::new(-1) }; // list row under the pointer
    pub(crate) static FONTS: RefCell<Vec<(Type, isize)>> = const { RefCell::new(Vec::new()) }; // cfont's cache, by type-scale step
}

/// The date and time as the user's Windows writes them ("24/04/2026 13:30"), the way Explorer's details view does.
pub(crate) fn friendly_date(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Globalization::{GetDateFormatW, GetTimeFormatW}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    if ft == 0 { return String::new(); }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        let (mut d, mut t) = ([0u16; 40], [0u16; 40]);
        let nd = GetDateFormatW(0x0400, 1, &l, ptr::null(), d.as_mut_ptr(), 40).max(1) as usize - 1; // LOCALE_USER_DEFAULT, DATE_SHORTDATE
        let nt = GetTimeFormatW(0x0400, 2, &l, ptr::null(), t.as_mut_ptr(), 40).max(1) as usize - 1; // TIME_NOSECONDS
        format!("{} {}", String::from_utf16_lossy(&d[..nd]), String::from_utf16_lossy(&t[..nt]))
    }
}

/// "jeudi 11 décembre 2026" (capital first letter): the heading above the files of one day when the list is sorted by date.
pub(crate) fn day_title(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, Globalization::GetDateFormatW, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        let mut d = [0u16; 80];
        let n = GetDateFormatW(0x0400, 2, &l, ptr::null(), d.as_mut_ptr(), 80).max(1) as usize - 1; // DATE_LONGDATE
        let t = String::from_utf16_lossy(&d[..n]);
        let mut c = t.chars();
        c.next().map_or(t.clone(), |f| f.to_uppercase().chain(c).collect())
    }
}

/// "3 items" with the right plural: the status line counts rows and the selection.
pub(crate) fn items_text(k: usize) -> String {
    format!("{k} élément{}", if k > 1 { "s" } else { "" })
}


thread_local! {
    pub(crate) static CLOUD: Cell<bool> = const { Cell::new(false) }; // the folder shown is inside a synced folder (OneDrive, SharePoint, Nextcloud...)
    pub(crate) static BIGICONS: RefCell<HashMap<(i32, i32), isize>> = RefCell::new(HashMap::new()); // (system index, size class) -> HICON
}
pub fn set_cloud(on: bool) { CLOUD.set(on); }

/// Sync state of a row from its file attributes (what the Cloud Files API leaves on every placeholder).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Sync { Online, Local, Pinned }

pub fn sync_state(attr: u32) -> Sync {
    const PINNED: u32 = 0x0008_0000;
    const UNPINNED: u32 = 0x0010_0000;
    const RECALL_ON_OPEN: u32 = 0x0004_0000;
    const RECALL_ON_DATA_ACCESS: u32 = 0x0040_0000;
    const OFFLINE: u32 = 0x1000;
    if attr & (UNPINNED | RECALL_ON_OPEN | RECALL_ON_DATA_ACCESS | OFFLINE) != 0 { Sync::Online } else if attr & PINNED != 0 { Sync::Pinned } else { Sync::Local }
}

/// The sync status at the bottom left of an icon (like Explorer's), as a bare glyph with no disc behind it: a cloud = online only,
/// a check = on this PC, a pin = always kept. Only inside synced folders. `ico` is the icon's rectangle, `s` the glyph size.
/// A one pixel halo in the page colour keeps it readable over the file icon.
pub(crate) unsafe fn sync_badge(dc: HDC, ico: RECT, s: i32, attr: u32) {
    if !CLOUD.get() { return; }
    let (glyph, fg) = match sync_state(attr) {
        Sync::Online => (ic::CLOUD, dz::info()),
        Sync::Local => (ic::CHECK, dz::succes()),
        Sync::Pinned => (ic::PIN, dz::succes()),
    };
    let s = s + sc(dz::ESP_4);
    let o = s / 4; // hangs out of the icon's lower left corner so the file type stays readable
    let r = rc(ico.left - o, ico.bottom - s + o, ico.left - o + s, ico.bottom + o);
    let f = gfont(((s * 3 / 4) as f32 / sc(G100) as f32 * 100.0).round() as i32) as HFONT;
    let of = SelectObject(dc, f);
    SetBkMode(dc, TRANSPARENT as i32);
    for (dx, dy) in [(-1, 0), (1, 0), (0, -1), (0, 1), (-1, -1), (1, 1), (-1, 1), (1, -1)] {
        text(dc, glyph, rc(r.left + dx, r.top + dy, r.right + dx, r.bottom + dy), dz::fond(), DT_CENTER);
    }
    text(dc, glyph, r, fg, DT_CENTER);
    SelectObject(dc, of);
    DeleteObject(f);
}

/// The file type's own icon at 48 or 256 px (the system's extra large / jumbo lists), as an HICON kept for the session.
/// None when the shell has no such list.
pub(crate) unsafe fn big_icon(sys_index: i32, jumbo: bool) -> Option<isize> {
    if sys_index < 0 { return None; }
    let key = (sys_index, jumbo as i32);
    if let Some(h) = BIGICONS.with_borrow(|m| m.get(&key).copied()) { return Some(h); }
    // IID_IImageList
    let iid = windows_sys::core::GUID { data1: 0x46EB5926, data2: 0x582E, data3: 0x4017, data4: [0x9F, 0xDF, 0xE8, 0x99, 0x8D, 0xAA, 0x09, 0x50] };
    let mut il: *mut std::ffi::c_void = ptr::null_mut();
    if windows_sys::Win32::UI::Shell::SHGetImageList(if jumbo { 4 } else { 2 }, &iid, &mut il) != 0 || il.is_null() { return None; }
    let h = ImageList_GetIcon(il as _, sys_index, ILD_TRANSPARENT) as isize;
    if h == 0 { return None; }
    BIGICONS.with_borrow_mut(|m| { m.insert(key, h); });
    Some(h)
}

/// An empty state (charter): icon `discret()` 36 px, title HEADING, one CAPTION sentence, in the upper third of `cr`.
pub(crate) unsafe fn empty_block(dc: HDC, cr: RECT, glyph: &str, msg: &str, hint: &str) {
    let (f_big, f_title, f_txt) = (gfont(dz::ICON_XL) as HFONT, tfont(dz::HEADING) as HFONT, tfont(dz::CAPTION) as HFONT);
    SetBkMode(dc, TRANSPARENT as i32);
    let mid = cr.bottom / 3;
    let title_top = mid + sc(dz::ESP_12);
    let hint_top = title_top + sc(dz::H_CONTROL_S);
    let of = SelectObject(dc, f_big);
    text(dc, glyph, rc(0, mid - sc(dz::ICON_XL + dz::ESP_8), cr.right, mid + sc(dz::ESP_4)), dz::glyphe_teinte(glyph).unwrap_or(dz::discret()), DT_CENTER);
    SelectObject(dc, f_title);
    text(dc, msg, rc(0, title_top, cr.right, hint_top), dz::texte(), DT_CENTER);
    SelectObject(dc, f_txt);
    text(dc, hint, rc(0, hint_top, cr.right, hint_top + sc(dz::ESP_20)), dz::atone(), DT_CENTER);
    SelectObject(dc, of);
    for f in [f_big, f_title, f_txt] { DeleteObject(f); }
}

/// An empty folder says so instead of showing a blank list (shared by the details and the tile views).
pub(crate) unsafe fn empty_state(dc: HDC, cr: RECT) {
    let searching = SEARCHING.with_borrow(|s| s.is_some());
    let (glyph, msg, hint) = match (LOAD_ERR.get(), searching) {
        (1, _) => (ic::WARNING, "Dossier introuvable", "Il a peut-être été déplacé ou supprimé."),
        (2, _) => (ic::LOCK, "Accès refusé", "Vous n’avez pas l’autorisation d’ouvrir ce dossier."),
        (3, _) => (ic::WARNING, "Ce dossier ne répond pas", "Le serveur ou le service de synchronisation est injoignable. F5 pour réessayer."),
        (_, true) => (ic::SEARCH, "Aucun résultat", "Essayez d’autres termes."),
        _ => (ic::FOLDER, "Ce dossier est vide", "Déposez-y des fichiers pour commencer."),
    };
    empty_block(dc, cr, glyph, msg, hint);
}

/// The thumbnail view's tiles, painted by hand: the system's own selection is the accent blue with a dotted frame.
/// Selected = anthracite tile with its text, hovered = fond_3 (charter), the thumbnail and the label on top.
pub(crate) unsafe fn thumb_draw(lp: LPARAM) -> LRESULT {
    let cd = &*(lp as *const NMLVCUSTOMDRAW);
    let (list, dc) = (cd.nmcd.hdr.hwndFrom, cd.nmcd.hdc);
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => {
            if SendMessageW(list, LVM_GETITEMCOUNT, 0, 0) == 0 {
                let mut cr: RECT = std::mem::zeroed();
                GetClientRect(list, &mut cr);
                fill(dc, cr, listbg(), 0);
                empty_state(dc, cr);
            }
            CDRF_NOTIFYITEMDRAW as isize
        }
        CDDS_ITEMPREPAINT => {
            let i = cd.nmcd.dwItemSpec;
            // the default drawing asks for the thumbnail (LVN_GETDISPINFO); drawing by hand, we ask for it here
            let row = ST.with(|c| {
                let mut st = c.try_borrow_mut().ok()?;
                let State { dir, rows, list, .. } = &mut *st;
                let r = rows.get_mut(i)?;
                if r.thumb == -2 && !r.hdr {
                    r.thumb = -1;
                    sh::request_thumb(*list, i, dir.join(&r.name));
                }
                // the file type's icon is always there: it shows while the thumbnail is made, and stays when there is none
                if r.icon < 0 && !r.hdr { r.icon = icon_of(&dir.join(&r.name), r.dir, &r.name); }
                Some((r.name.clone(), r.thumb, r.hdr, r.icon, r.attr))
            });
            let Some((name, thumb, hdr, sysicon, attr)) = row else { return CDRF_DODEFAULT as isize };
            if hdr { return CDRF_SKIPDEFAULT as isize; }
            let rect = |kind: u32| { let mut r = RECT { left: kind as i32, ..std::mem::zeroed() }; SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize); r };
            let (bounds, icon, label) = (rect(LVIR_BOUNDS), rect(LVIR_ICON), rect(LVIR_LABEL));
            let sel = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) as u32 & (LVIS_SELECTED | LVIS_DROPHILITED) != 0;
            let (strong, soft) = (sel && GetFocus() == list, sel && GetFocus() != list);
            let hot = ROWHOT.get() == i as isize;
            let tile = rc(bounds.left + sc(dz::ESP_2), bounds.top + sc(dz::ESP_2), bounds.right - sc(dz::ESP_2), bounds.bottom - sc(dz::ESP_2));
            let b = CreateSolidBrush(listbg());
            FillRect(dc, &bounds, b);
            DeleteObject(b);
            if let Some(bg) = if strong { Some(dz::anthracite()) } else if soft { Some(dz::selected()) } else if hot { Some(dz::row_hover()) } else { None } { fill(dc, tile, bg, rr(dz::R_CONTROL)); }
            let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_NORMAL as usize, 0);
            let cx = (icon.left + icon.right) / 2;
            let ty = icon.top;
            let ih_ = icon.bottom - icon.top;
            let mut shown_icon = rc(cx - ih_ / 2, ty, cx + ih_ / 2, icon.bottom);
            if thumb >= 0 && himl != 0 {
                let (mut iw, mut ih) = (0, 0);
                ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
                ImageList_Draw(himl as _, thumb, dc, cx - iw / 2, ty + (ih_ - ih) / 2, ILD_TRANSPARENT);
            } else if let Some(h) = big_icon(sysicon, true) {
                let s = ih_ * 5 / 6;
                let (x, y) = (cx - s / 2, ty + (ih_ - s) / 2);
                DrawIconEx(dc, x, y, h as _, s, s, 0, ptr::null_mut(), DI_NORMAL);
                shown_icon = rc(x, y, x + s, y + s);
            }
            sync_badge(dc, shown_icon, sc(dz::ESP_24), attr);
            let of = SelectObject(dc, cfont(dz::FILE_TEXT));
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, if strong { dz::sur_anthracite() } else { dz::texte() });
            // the name under the icon, up to two lines, centred in the whole tile
            let mut lr = rc(tile.left + sc(dz::ESP_4), label.top, tile.right - sc(dz::ESP_4), bounds.bottom - sc(dz::ESP_2));
            let p = Path::new(&name);
            let shown = if p.is_absolute() { p.file_name().map_or(name.clone(), |n| n.to_string_lossy().into_owned()) } else { name };
            let shown = shown_name(&shown, attr & 0x10 != 0);
            DrawTextW(dc, w(&shown).as_ptr(), -1, &mut lr, DT_CENTER | DT_WORDBREAK | DT_END_ELLIPSIS | DT_NOPREFIX | DT_EDITCONTROL);
            SelectObject(dc, of);
            CDRF_SKIPDEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

/// The details rows, painted by hand (NM_CUSTOMDRAW of the list): a rounded accent pill with a marker for the selection,
/// a soft one under the pointer, the name bright and the rest dimmed. The thumbnail view keeps the list's own drawing.
/// The name as listed: without its extension when « Masquer les extensions » is on (folders keep theirs).
pub(crate) fn shown_name(name: &str, dir: bool) -> String {
    if dir || !HIDE_EXT.load(Relaxed) { return name.to_string(); }
    match Path::new(name).file_stem() { Some(st) if Path::new(name).extension().is_some() => st.to_string_lossy().into_owned(), _ => name.to_string() }
}

/// Where the name starts in the list's client area (the left of the text of row `i`): the rename box starts there.
pub(crate) unsafe fn name_x(list: HWND, i: usize) -> i32 {
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
    let mut ord = [0i32, 1, 2, 3];
    SendMessageW(list, LVM_GETCOLUMNORDERARRAY, 4, ord.as_mut_ptr() as isize);
    let before: i32 = ord.iter().take_while(|&&o| o != 0).map(|&o| SendMessageW(list, LVM_GETCOLUMNWIDTH, o as usize, 0) as i32).sum();
    let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
    let (mut iw, mut ih) = (0, 0);
    ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
    r.left + before + sc(dz::ESP_16) + iw + sc(dz::ESP_12)
}

pub unsafe fn list_draw(lp: LPARAM) -> LRESULT {
    let cd = &*(lp as *const NMLVCUSTOMDRAW);
    let list = cd.nmcd.hdr.hwndFrom;
    if ST.with(|c| c.try_borrow().map_or(true, |s| s.thumbs)) { return thumb_draw(lp); }
    let dc = cd.nmcd.hdc;
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize,
        CDDS_POSTPAINT => {
            // below the last row (or the header, when empty) the list draws column lines of its own: back to the card colour
            let n = SendMessageW(list, LVM_GETITEMCOUNT, 0, 0);
            let mut top = 0;
            let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
            if !hdr.is_null() { let mut hr: RECT = std::mem::zeroed(); GetWindowRect(hdr, &mut hr); top = hr.bottom - hr.top; }
            if n > 0 {
                let mut lr = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
                if SendMessageW(list, LVM_GETITEMRECT, (n - 1) as usize, &mut lr as *mut _ as isize) != 0 { top = top.max(lr.bottom); }
            }
            if top < cr.bottom { fill(dc, rc(0, top, cr.right, cr.bottom), listbg(), 0); }
            if n == 0 { empty_state(dc, cr); }
            CDRF_DODEFAULT as isize
        }
        CDDS_ITEMPREPAINT => {
            let i = cd.nmcd.dwItemSpec;
            let row = ST.with(|c| {
                let mut st = c.try_borrow_mut().ok()?;
                let State { dir, rows, .. } = &mut *st;
                let r = rows.get_mut(i)?;
                if r.icon < 0 && !r.hdr { r.icon = icon_of(&dir.join(&r.name), r.dir, &r.name); }
                Some((r.name.clone(), r.dir, r.time, r.size, r.icon, r.hdr, r.attr))
            });
            let Some((name, is_dir, time, size, icon, hdr, attr)) = row else { return CDRF_DODEFAULT as isize };
            let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
            SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize);
            let row_r = rc(0, r.top, cr.right, r.bottom);
            let b = CreateSolidBrush(listbg());
            FillRect(dc, &row_r, b);
            DeleteObject(b);
            if hdr {
                // a date heading: only its name, in the accent colour, never highlighted
                let x0 = r.left;
                SetBkMode(dc, TRANSPARENT as i32);
                let of = SelectObject(dc, cfont(CAPTION_STRONG));
                text(dc, &name[1..], rc(x0 + sc(dz::ESP_16), r.top + sc(dz::ESP_8), cr.right, r.bottom), dz::atone(), DT_LEFT);
                fill(dc, rc(sc(dz::ESP_16), r.bottom - 1, cr.right - sc(dz::ESP_16), r.bottom), dz::divider(), 0);
                SelectObject(dc, of);
                return CDRF_SKIPDEFAULT as isize;
            }
            let sel = SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) as u32 & (LVIS_SELECTED | LVIS_DROPHILITED) != 0; // or a drag is over it
            let hot = ROWHOT.get() == i as isize;
            let focus = GetFocus() == list;
            // selection = anthracite with its own text colour (charter COU-4); out of focus: the discreet active fill; hover: fond_3
            let pill = rc(sc(dz::ESP_6), r.top + sc(dz::ESP_2), cr.right - sc(dz::ESP_6), r.bottom - sc(dz::ESP_2));
            let (sel_strong, sel_soft) = (sel && focus, sel && !focus);
            let row_bg = if sel_strong { Some(dz::anthracite()) } else if sel_soft { Some(dz::selected()) } else if hot { Some(dz::row_hover()) } else { None };
            if let Some(bg) = row_bg { fill(dc, pill, bg, rr(dz::R_CONTROL)); }
            let hidden = attr & 0x2 != 0; // FILE_ATTRIBUTE_HIDDEN: shown (Ctrl+H) like Windows does, faded
            // no hairline between rows (Windows 11's details view has none)
            let (c_name, c_det) = if sel_strong { (dz::sur_anthracite(), dz::sur_anthracite()) } else if hidden { (dz::atone(), dz::atone()) } else { (dz::texte(), dz::texte_2()) };
            // columns from the header widths (left of the row = minus the horizontal scroll)
            let cw: Vec<i32> = (0..4).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).collect();
            // columns can be dragged into another order: a column starts after the widths of those displayed before it
            let mut ord = [0i32, 1, 2, 3];
            SendMessageW(list, LVM_GETCOLUMNORDERARRAY, 4, ord.as_mut_ptr() as isize);
            let x: Vec<i32> = (0..4).map(|k| r.left + ord.iter().take_while(|&&o| o as usize != k).map(|&o| cw[o as usize]).sum::<i32>()).collect();
            let xe: Vec<i32> = (0..4).map(|k| x[k] + cw[k]).collect();
            let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
            let (mut iw, mut ih) = (0, 0);
            ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
            if icon >= 0 {
                let (ix, iy) = (x[0] + sc(dz::ESP_16), (r.top + r.bottom - ih) / 2);
                if hidden { faded_icon(dc, himl, icon, ix, iy, iw, ih, row_bg.unwrap_or(listbg())); } else { ImageList_Draw(himl as _, icon, dc, ix, iy, ILD_TRANSPARENT); }
            }
            { let (ix, iy) = (x[0] + sc(dz::ESP_16), (r.top + r.bottom - ih) / 2); sync_badge(dc, rc(ix, iy, ix + iw, iy + ih), sc(dz::ESP_12), attr); }
            SetBkMode(dc, TRANSPARENT as i32);
            let of = SelectObject(dc, cfont(dz::FILE_TEXT)); // name and details alike: 12 / 400, like Explorer
            let p = Path::new(&name);
            let hit_of_search = p.is_absolute(); // search hits are absolute paths: show the name, and where it lies in the type column
            let shown = if hit_of_search { p.file_name().map_or(name.clone(), |n| n.to_string_lossy().into_owned()) } else { name.clone() };
            let shown = shown_name(&shown, is_dir);
            if EDITING.load(Relaxed) != i as isize { text(dc, &shown, rc(x[0] + sc(dz::ESP_16) + iw + sc(dz::ESP_12), r.top, xe[0] - sc(dz::ESP_8), r.bottom), c_name, DT_LEFT); }
            let dim = c_det;
            text(dc, &friendly_date(time), rc(x[1] + sc(dz::ESP_12), r.top, xe[1] - sc(dz::ESP_8), r.bottom), dim, DT_LEFT);
            let kind = if hit_of_search { p.parent().map_or(String::new(), |d| d.to_string_lossy().into_owned()) } else { type_text(&name, is_dir) };
            text(dc, &kind, rc(x[2] + sc(dz::ESP_12), r.top, xe[2] - sc(dz::ESP_8), r.bottom), dim, DT_LEFT | DT_PATH_ELLIPSIS);
            if !is_dir { text(dc, &size_text(size), rc(x[3], r.top, xe[3] - sc(dz::ESP_16), r.bottom), dim, DT_RIGHT); }
            SelectObject(dc, of);
            CDRF_SKIPDEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

/// An icon at half strength on the row's own colour (hidden files and folders): drawn on a copy of the background, then blended back.
pub(crate) unsafe fn faded_icon(dc: HDC, himl: isize, icon: i32, x: i32, y: i32, w: i32, h: i32, bg: u32) {
    let (mdc, bmp) = (CreateCompatibleDC(dc), CreateCompatibleBitmap(dc, w, h));
    let old = SelectObject(mdc, bmp as _);
    let b = CreateSolidBrush(bg);
    FillRect(mdc, &rc(0, 0, w, h), b);
    DeleteObject(b);
    ImageList_Draw(himl as _, icon, mdc, 0, 0, ILD_TRANSPARENT);
    AlphaBlend(dc, x, y, w, h, mdc, 0, 0, w, h, BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 120, AlphaFormat: 0 });
    SelectObject(mdc, old);
    DeleteObject(bmp as _);
    DeleteDC(mdc);
}

/// Widths of the date, type and size columns and the order of the four, kept in %APPDATA%\rust-explorer\columns.txt:
/// `w1 w2 w3 o0 o1 o2 o3` (the name column's width is whatever is left).
pub(crate) fn cols_file() -> Option<PathBuf> { crate::cfg_file("columns.txt") }

pub(crate) unsafe fn cols_save(list: HWND) {
    let mut ord = [0i32, 1, 2, 3];
    SendMessageW(list, LVM_GETCOLUMNORDERARRAY, 4, ord.as_mut_ptr() as isize);
    let wd: Vec<i32> = (1..4).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).collect();
    let line = format!("{} {} {} {} {} {} {}", wd[0], wd[1], wd[2], ord[0], ord[1], ord[2], ord[3]);
    let Some(f) = cols_file() else { return };
    oxyde_common::atomic::save(&f, line).log_err("rust-explorer", "colonnes");
}

/// Puts the remembered widths and order back (a fresh list keeps the defaults when nothing is saved or the file is odd).
pub unsafe fn cols_restore(list: HWND) {
    let Some(t) = cols_file().and_then(|f| fs::read_to_string(f).ok()) else { return };
    let v: Vec<i32> = t.split_whitespace().filter_map(|p| p.parse().ok()).collect();
    if v.len() != 7 { return; }
    let mut seen = [false; 4];
    if !v[3..].iter().all(|&o| (0..4).contains(&o) && !std::mem::replace(&mut seen[o as usize], true)) { return; }
    // dates et types : jamais plus étroits que leur contenu courant (une largeur enregistrée trop petite les tronquait)
    for (k, min) in [G150, G150, G56].into_iter().enumerate() { SendMessageW(list, LVM_SETCOLUMNWIDTH, k + 1, v[k].clamp(sc(min), sc(G600)) as isize); }
    SendMessageW(list, LVM_SETCOLUMNORDERARRAY, 4, v[3..].as_ptr() as isize);
}

/// Name column takes what the other three leave, so the list never needs a horizontal scrollbar.
pub unsafe fn fit_columns(list: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let rest: i32 = (1..4).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).sum();
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, (cr.right - rest).max(sc(G200)) as isize);
}

/// Repaints one row (hover moved on or off it).
pub(crate) unsafe fn redraw_row(list: HWND, i: isize) {
    if i < 0 { return; }
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, i as usize, &mut r as *mut _ as isize) != 0 {
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(list, &mut cr);
        InvalidateRect(list, &rc(0, r.top, cr.right, r.bottom), 0);
    }
}

/// Le clavier ne s'arrête pas sur un titre de date : aucun fichier n'y est sélectionné, et l'aperçu rapide, qui suit la
/// sélection, se fermait.
unsafe fn leave_heading(list: HWND, down: bool) {
    let Ok(i) = usize::try_from(SendMessageW(list, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize)) else { return };
    let to = ST.with(|c| c.try_borrow().ok().and_then(|st| past_heading(st.rows.len(), i, down, |k| st.rows[k].hdr)));
    let Some(to) = to else { return };
    let mut it: LVITEMW = std::mem::zeroed();
    it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
    SendMessageW(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
    // Ctrl+flèche déplace le repère sans toucher à la sélection
    it.state = if GetKeyState(VK_CONTROL as i32) < 0 { LVIS_FOCUSED } else { LVIS_SELECTED | LVIS_FOCUSED };
    SendMessageW(list, LVM_SETITEMSTATE, to, &it as *const _ as isize);
    SendMessageW(list, LVM_ENSUREVISIBLE, to, 0);
}

/// Column header, drawn by hand: bar colour, white / dim title, a sort arrow on the sorted column. The header reports its
/// custom draw to its parent, the list, so the hook sits on the list.
pub(crate) unsafe extern "system" fn list_sub(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, _id: usize, _data: usize) -> LRESULT {
    // ↑ ↓ Page préc./suiv. Début Fin : la liste déplace d'abord la sélection, qui quitte ensuite un éventuel titre de date
    if m == WM_KEYDOWN && matches!(wp, 0x21..=0x24 | 0x26 | 0x28) {
        let r = DefSubclassProc(h, m, wp, lp);
        leave_heading(h, matches!(wp, 0x22 | 0x24 | 0x28));
        return r;
    }
    if m == WM_MOUSEMOVE {
        let mut ht: LVHITTESTINFO = std::mem::zeroed();
        ht.pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
        let i = SendMessageW(h, LVM_HITTEST, 0, &mut ht as *mut _ as isize);
        let old = ROWHOT.replace(i);
        if old != i {
            redraw_row(h, old);
            redraw_row(h, i);
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
        }
    } else if m == WM_TIMER && wp == 77 {
        KillTimer(h, 77);
        cols_save(h);
        InvalidateRect(h, ptr::null(), 0);
    } else if m == WM_MOUSELEAVE {
        redraw_row(h, ROWHOT.replace(-1));
    } else if m == WM_SETFOCUS || m == WM_KILLFOCUS {
        InvalidateRect(h, ptr::null(), 0); // the selection is accent-coloured only while the list has the focus
    }
    if m == WM_NOTIFY {
        let nm = &*(lp as *const NMCUSTOMDRAW);
        let hdr = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
        // a column resized: rows repaint whole (a partial repaint left the selection pill cut or doubled on the right)
        const HDN_ITEMCHANGEDW: i32 = -321; // HDN_FIRST - 21
        const HDN_TRACKW: i32 = -327;       // HDN_FIRST - 27
        const HDN_ENDTRACKW: i32 = -323;    // HDN_FIRST - 23
        const HDN_ENDDRAG: i32 = -311;      // HDN_FIRST - 11 (HDN_ENDDRAGW is -381: both reach us)
        const HDN_ENDDRAGW: i32 = -381;
        const HDN_DIVIDERDBLCLICKW: i32 = -325; // HDN_FIRST - 25: double click on a divider (auto width)
        if nm.hdr.hwndFrom == hdr && [HDN_ENDTRACKW, HDN_ENDDRAG, HDN_ENDDRAGW, HDN_DIVIDERDBLCLICKW].contains(&(nm.hdr.code as i32)) { SetTimer(h, 77, 150, None); } // saved once the new order is in place
        if nm.hdr.hwndFrom == hdr && [HDN_ITEMCHANGEDW, HDN_TRACKW, HDN_ENDTRACKW].contains(&(nm.hdr.code as i32)) { InvalidateRect(h, ptr::null(), 0); }
        if nm.hdr.hwndFrom == hdr && nm.hdr.code == NM_CUSTOMDRAW {
            return match nm.dwDrawStage {
                CDDS_PREPAINT => {
                    let b = CreateSolidBrush(header_bg()); // charter: header on fond_2
                    FillRect(nm.hdc, &nm.rc, b);
                    DeleteObject(b);
                    CDRF_NOTIFYITEMDRAW as isize
                }
                CDDS_ITEMPREPAINT => {
                    let (dc, r, i) = (nm.hdc, nm.rc, nm.dwItemSpec);
                    let b = CreateSolidBrush(header_bg());
                    FillRect(dc, &r, b);
                    DeleteObject(b);
                    fill(dc, rc(r.left, r.bottom - 1, r.right, r.bottom), dz::divider(), 0);
                    // a light separator at the right edge of each column (inset from the top and bottom): where one column stops and the next starts
                    let inset = sc(dz::ESP_8);
                    fill(dc, rc(r.right - 1, r.top + inset, r.right, r.bottom - inset), dz::divider(), 0);
                    let mut buf = [0u16; 128];
                    let mut it: HDITEMW = std::mem::zeroed();
                    it.mask = HDI_TEXT | HDI_FORMAT;
                    it.pszText = buf.as_mut_ptr();
                    it.cchTextMax = 128;
                    SendMessageW(hdr, HDM_GETITEMW, i, &mut it as *mut _ as isize);
                    let sorted = SORT_COL.load(Relaxed) == i;
                    let label = wstr(buf.as_ptr()); // sentence case as typed (TYP-4: no capitals, no letter spacing)
                    let f = cfont(dz::COLUMN_HEAD);
                    let of = SelectObject(dc, f);
                    SetBkMode(dc, TRANSPARENT as i32);
                    let mut meas = rc(0, 0, 0, 0);
                    DrawTextW(dc, w(&label).as_ptr(), -1, &mut meas, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
                    let tw = meas.right + sc(dz::ESP_2);
                    let right = it.fmt & HDF_RIGHT != 0; // the numeric columns (date, size) are right-aligned like their digits
                    let tx = if right { r.right - sc(dz::SP_4) - tw } else { r.left + sc(if i == 0 { dz::SP_4 } else { dz::SP_3 }) };
                    text(dc, &label, rc(tx, r.top, tx + tw, r.bottom), if sorted { dz::texte() } else { dz::atone() }, DT_LEFT);
                    if sorted {
                        // the sort direction: a chevron of the icon font, after the title (before it on the right-aligned column)
                        let g = gfont(dz::ICON_S) as HFONT;
                        SelectObject(dc, g);
                        let ax = if right { tx - sc(dz::SP_1) - sc(dz::ICON_S) } else { tx + tw + sc(dz::SP_1) };
                        text(dc, if SORT_ASC.load(Relaxed) { ic::CHEVRON_UP } else { ic::CHEVRON_DOWN }, rc(ax, r.top, ax + sc(dz::ICON_S), r.bottom), dz::texte(), DT_CENTER);
                        SelectObject(dc, f);
                        DeleteObject(g);
                    }
                    SelectObject(dc, of);
                    CDRF_SKIPDEFAULT as isize
                }
                _ => 0,
            };
        }
    }
    DefSubclassProc(h, m, wp, lp)
}
