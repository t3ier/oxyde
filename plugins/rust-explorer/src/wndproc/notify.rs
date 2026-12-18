//! WM_NOTIFY from the list: virtual-list text and icons, find-as-you-type, clicks, keys, the rename box.
//! One function per notification; `on_notify` only routes.
use crate::*;

#[allow(unsafe_op_in_unsafe_fn)]
pub(super) unsafe fn on_notify(h: HWND, lp: LPARAM) -> LRESULT {
    let nm = &*(lp as *const NMHDR);
    let list = ST.with_borrow(|st| st.list);
    match nm.code {
        NM_CUSTOMDRAW if nm.hwndFrom == list => ui::list_draw(lp), // the rows are painted by hand
        LVN_ITEMCHANGED | LVN_ODSTATECHANGED => { ui::status_dirty(h); 0 } // selection count in the status line
        LVN_ODFINDITEMW if nm.hwndFrom == list => find_item(lp),
        LVN_GETDISPINFOW => disp_info(lp),
        LVN_ITEMACTIVATE => item_activate(h, lp),
        // a double click on empty space (a single one in single-click mode) goes up one folder, like QTTabBar (#139)
        NM_CLICK | NM_DBLCLK if nm.hwndFrom == list && (*(lp as *const NMITEMACTIVATE)).iItem < 0 && (nm.code == NM_CLICK) == single_click() => { PostMessageW(h, WM_NAV, 4, 0); 0 }
        NM_RCLICK if nm.hwndFrom == list => right_click(h),
        LVN_COLUMNCLICK => column_click(list, lp),
        LVN_BEGINDRAG => begin_drag(h),
        LVN_KEYDOWN => key_down(h, lp),
        LVN_BEGINLABELEDITW => label_begin(lp),
        LVN_ENDLABELEDITW => label_end(h, lp),
        _ => 0,
    }
}

/// Type-ahead: typing a name in the list selects the matching row (#130); -1 = no match, the selection stays.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn find_item(lp: LPARAM) -> LRESULT {
    let f = &*(lp as *const NMLVFINDITEMW);
    if f.lvfi.flags & LVFI_STRING == 0 || f.lvfi.psz.is_null() { return -1; }
    let mut n = 0;
    while *f.lvfi.psz.add(n) != 0 { n += 1; }
    let typed = String::from_utf16_lossy(std::slice::from_raw_parts(f.lvfi.psz, n));
    let start = usize::try_from(f.iStart).unwrap_or(0);
    let hit = ST.with(|c| c.try_borrow().ok().and_then(|st| {
        find_row(st.rows.len(), start, &typed, |i| st.rows.get(i).filter(|r| !r.hdr).map(|r| shown_name(&r.name, is_favs(&st.dir))))
    }));
    hit.map_or(-1, |i| i as LRESULT)
}

/// The virtual list asks for the text and icon of a row. A request that arrives while ST is borrowed is skipped: the list repaints later.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn disp_info(lp: LPARAM) -> LRESULT {
    let it = &mut (*(lp as *mut NMLVDISPINFOW)).item;
    ST.with(|c| {
        let Ok(mut st) = c.try_borrow_mut() else { return };
        let State { dir, rows, thumbs, list, .. } = &mut *st;
        let Some(i) = usize::try_from(it.iItem).ok() else { return };
        let Some(r) = rows.get_mut(i) else { return };
        if it.mask & LVIF_TEXT != 0 && it.cchTextMax > 0 {
            let s = if r.hdr { if it.iSubItem == 0 { r.name[1..].to_string() } else { String::new() } } else { match it.iSubItem { 0 => shown_name(&r.name, is_favs(dir)), 1 => date_text(r.time), 2 => type_text(&r.name, r.dir), _ if r.dir && r.size == 0 => String::new(), _ => size_text(r.size) } };
            let u: Vec<u16> = s.encode_utf16().take(it.cchTextMax as usize - 1).collect();
            ptr::copy_nonoverlapping(u.as_ptr(), it.pszText, u.len());
            *it.pszText.add(u.len()) = 0;
        }
        if r.hdr { if it.mask & LVIF_IMAGE != 0 { it.iImage = I_IMAGENONE; } return; }
        if it.mask & LVIF_IMAGE != 0 && *thumbs {
            if r.thumb == -2 {
                r.thumb = -1;
                sh::request_thumb(*list, i, dir.join(&r.name));
            }
            it.iImage = if r.thumb >= 0 { r.thumb } else { I_IMAGENONE };
        } else if it.mask & LVIF_IMAGE != 0 {
            if r.icon < 0 { r.icon = icon_of(&dir.join(&r.name), r.dir, &r.name); }
            it.iImage = r.icon;
        }
    });
    0
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn item_activate(h: HWND, lp: LPARAM) -> LRESULT {
    let a = &*(lp as *const NMITEMACTIVATE);
    // single-click mode: Ctrl / Shift clicks (2 | 4) only extend the selection
    if a.uKeyFlags & 6 != 0 && single_click() { return 0; }
    let i = a.iItem;
    let hit = ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| !r.hdr).map(|r| (st.dir.join(&r.name), r.dir)));
    if let Some((p, is_dir)) = hit { activate(h, p, is_dir); }
    0
}

/// Right click: the item menu, or the folder menu on empty space.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn right_click(h: HWND) -> LRESULT {
    let (_, dir, paths) = selected();
    if !paths.is_empty() { item_menu(h, &dir, &paths); } else { bg_menu(h); }
    1// else WM_CONTEXTMENU opens a second menu (#262)
}

/// A column header: sorts by it (again: the other way) and remembers it for this folder.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn column_click(list: HWND, lp: LPARAM) -> LRESULT {
    let c = (*(lp as *const NMLISTVIEW)).iSubItem as usize;
    let asc = if SORT_COL.load(Relaxed) == c { !SORT_ASC.load(Relaxed) } else { true };
    SORT_COL.store(c, Relaxed);
    SORT_ASC.store(asc, Relaxed);
    remember_sort(&cur_dir(), c, asc);
    let n = ST.with_borrow_mut(|st| {
        st.rows.retain(|r| !r.hdr);
        sort_rows(&mut st.rows, c, asc);
        add_headers(&mut st.rows);
        st.rows.iter_mut().for_each(|r| r.thumb = -2); // rows moved: thumbnails are asked for again
        st.rows.len()
    });
    reset_thumbs();
    put(list, LVM_REDRAWITEMS, 0, n as isize - 1);
    0
}

/// Starts an OLE drag of the selected rows.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn begin_drag(h: HWND) -> LRESULT {
    let (_, _, paths) = selected();
    drag_log(&format!("BEGINDRAG selected={}", paths.len()));
    if !paths.is_empty() {
        let r = sh::drag(h, &paths);
        drag_log(&format!("drag finished: {r:?}"));
        reload(h);
    }
    0
}

/// The keyboard shortcuts of the list.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn key_down(h: HWND, lp: LPARAM) -> LRESULT {
    let vk = (*(lp as *const NMLVKEYDOWN)).wVKey as u32;
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let (list, dir, paths) = selected();
    match vk {
        0x08 => if let Some(p) = dir.parent() { load(h, p.to_path_buf()) },
        0x1B if quicklook::is_open() => { quicklook::close(); return 0; }
        // the preview follows the selection: ← → step through the files like ↑ ↓ (a details list has no use for them)
        0x25 | 0x27 if quicklook::is_open() && !THUMBS.load(Relaxed) => { PostMessageW(list, WM_KEYDOWN, if vk == 0x25 { 0x26 } else { 0x28 }, 0); }
        0x1B if jobs::busy() => { jobs::cancel(); return 0; } // Esc stops the copy
        0x2E if !paths.is_empty() => { let _ = sh::fileop(h, sh::Op::Delete, &paths, &dir); }
        // Space: the quick look (a floating preview that follows the selection; Space or Esc closes it)
        0x20 => { if let Some(p) = paths.first() { quicklook::toggle(h, p); } }
        0x71 => {
            let i = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
            if i >= 0 { put(list, LVM_EDITLABELW, i as usize, 0); }
            return 0; // a reload would close the box
        }
        0x46 | 0x4B if ctrl => { search_focus(); return 0; } // Ctrl+F / Ctrl+K: address bar in search mode
        0x73 | 0x4C if vk == 0x73 || ctrl => { // F4 / Ctrl+L: address bar
            let edit = ST.with_borrow(|st| st.edit);
            SetFocus(edit);
            put(edit, EM_SETSEL, 0, -1);
            return 0;
        }
        0x5D if !paths.is_empty() => item_menu(h, &dir, &paths),
        0x43 | 0x58 if ctrl && !paths.is_empty() => {
            let _ = sh::clip_set(h, &paths, vk == 0x58);
            return 0;
        }
        0x41 if ctrl => { // Ctrl+A: select all (state mask LVIS_SELECTED, item -1 = every row)
            let mut it: LVITEMW = std::mem::zeroed();
            it.stateMask = LVIS_SELECTED;
            it.state = LVIS_SELECTED;
            put(list, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
            return 0;
        }
        0x56 if ctrl => paste(h, &dir),
        0x4E if ctrl => {
            let made = new_entry(&dir, "Nouveau dossier", true);
            reload(h);
            rename_new(made);
            return 0;
        }
        0x48 if ctrl => { SHOW_HIDDEN.fetch_xor(true, Relaxed); } // Ctrl+H: hidden files
        0x74 => {} // F5: just the reload below
        0x4D if ctrl => { toggle_view(h); return 0; } // Ctrl+M: details <-> thumbnails
        0x54 if ctrl => tab_new(),
        0x57 if ctrl => { tab_close(h); return 0; }
        0x09 if ctrl => {
            let next = ST.with_borrow(|st| (st.active + 1) % st.tabs.len());
            tab_select(h, next);
            return 0;
        }
        _ => return 0,
    }
    reload(h);
    0
}

/// Before a rename: a heading or the Recycle Bin cannot be renamed; the box gets its own key handling.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn label_begin(lp: LPARAM) -> LRESULT {
    let hdr = ST.with_borrow(|st| usize::try_from((*(lp as *const NMLVDISPINFOW)).item.iItem).ok().and_then(|i| st.rows.get(i)).is_some_and(|r| r.hdr));
    if hdr || ST.with_borrow(|st| usize::try_from((*(lp as *const NMLVDISPINFOW)).item.iItem).ok().and_then(|i| st.rows.get(i)).is_some_and(|r| r.name == BIN)) { return 1; } // a heading or the Recycle Bin cannot be renamed
    EDITING.store((*(lp as *const NMLVDISPINFOW)).item.iItem as isize, std::sync::atomic::Ordering::Relaxed);
    let e = SendMessageW(ST.with_borrow(|st| st.list), LVM_GETEDITCONTROL, 0, 0) as HWND;
    if e != 0 as HWND { LABEL_OLD.store(SetWindowLongPtrW(e, GWLP_WNDPROC, label_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed); }
    0
}

/// After a rename: the shell renames, then the list reloads once the edit box is gone.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn label_end(h: HWND, lp: LPARAM) -> LRESULT {
    let it = &(*(lp as *const NMLVDISPINFOW)).item;
    EDITING.store(-1, std::sync::atomic::Ordering::Relaxed);
    InvalidateRect(ST.with_borrow(|st| st.list), std::ptr::null(), 0);
    if !it.pszText.is_null() {
        let new = wstr(it.pszText);
        // reject separators so a rename can never move the item
        if !new.is_empty() && !new.contains(['\\', '/', ':']) {
            let from = ST.with_borrow(|st| usize::try_from(it.iItem).ok().and_then(|i| st.rows.get(i)).map(|r| st.dir.join(&r.name)));
            if let Some(from) = from { let _ = sh::rename(h as _, &from, &new); } // the shell reports failures itself
            PostMessageW(h, WM_APP, 0, 0); // reload after the edit control is gone
        }
    }
    0
}
