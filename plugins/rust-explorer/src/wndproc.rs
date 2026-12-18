//! The window procedure of the file manager and the subclasses of its edit boxes: every message the window answers.
use super::*;
mod create; mod ui_cmd; mod notify; // the big message arms, one file each


/// Trace of the icon drags (%TEMP%\rx-drag.log), to find out where one stops working. Cheap: a few lines per drag.
pub(crate) fn drag_log(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("rx-drag.log");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); }
}

/// Ctrl+Backspace in an edit box (it arrives as WM_CHAR 0x7F): deletes back to the start of the previous word.
pub(crate) unsafe fn delete_word(h: HWND) {
    unsafe {
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
        if a == b {
            let n = GetWindowTextLengthW(h) as usize;
            let mut buf = vec![0u16; n + 1];
            GetWindowTextW(h, buf.as_mut_ptr(), n as i32 + 1);
            let mut i = a as usize;
            while i > 0 && buf[i - 1] == b' ' as u16 { i -= 1; }
            while i > 0 && buf[i - 1] != b' ' as u16 { i -= 1; }
            SendMessageW(h, EM_SETSEL, i, a as isize);
        }
        SendMessageW(h, EM_REPLACESEL, 1, w("").as_ptr() as isize);
    }
}

/// Rename box subclass: only Ctrl+Backspace is ours.
pub(crate) unsafe extern "system" fn label_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_CHAR && wp == 0x7F { delete_word(h); return 0; }
        if m == WM_WINDOWPOSCHANGING {
            // the list puts the box under the icon (it knows nothing of the custom-drawn name): start it on the name's first letter
            let i = EDITING.load(std::sync::atomic::Ordering::Relaxed);
            let list = GetParent(h);
            if i >= 0 && !list.is_null() {
                let p = &mut *(lp as *mut WINDOWPOS);
                let nx = ui::name_x(list, i as usize) - ui::sc(oxyde_common::design::ESP_4);
                if p.flags & SWP_NOMOVE == 0 || p.flags & SWP_NOSIZE == 0 {
                    let right = p.x + p.cx;
                    p.x = nx;
                    p.cx = (right - nx).max(ui::sc(oxyde_common::design::W_SIDEBAR) / 2);
                    p.flags &= !(SWP_NOMOVE | SWP_NOSIZE);
                }
            }
        }
        CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(LABEL_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp)
    }
}

/// Address bar subclass: Enter / Esc go to the main window, everything else is the normal edit control.
pub(crate) unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if matches!(wp, 13 | 27) && matches!(m, WM_KEYDOWN | WM_CHAR) {
            if m == WM_KEYDOWN { PostMessageW(GetAncestor(h, GA_ROOT), WM_GO, wp, 0); }
            return 0; // WM_CHAR swallowed so there is no beep
        }
        if m == WM_CHAR && wp == 0x7F { delete_word(h); return 0; }
        CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp)
    }
}

pub(crate) unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let m = oxyde_common::style::fold_system_change(m, lp); // Windows' light/dark or accent change = a style change
        if m == oxyde_common::style::msg() {
            // Oxyde switched the style: take it now
            oxyde_common::style::reload();
            ui::restyle(h);
            return 0;
        }
        // a setting of the Fichiers page changed (hidden items, extensions, folders first…): list again
        if m == oxyde_common::modcfg::changed_msg() { reload(h); return 0; }
        // the title bar is gone: DWM's caption buttons, the resize edges and the dragging of the tab row are answered here
        match m {
            WM_NCCALCSIZE => if let Some(r) = ui::nc_calc(h, wp, lp) { return r; },
            WM_NCHITTEST => return ui::nc_hit(h, lp),
            WM_NCMOUSEMOVE => {
                ui::cap_hot(ST.with_borrow(|st| st.tab), match wp as u32 { HTMINBUTTON => 0, HTMAXBUTTON => 1, HTCLOSE => 2, _ => -1 });
                if matches!(wp as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) {
                    let mut t = windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT { cbSize: size_of::<windows_sys::Win32::UI::Input::KeyboardAndMouse::TRACKMOUSEEVENT>() as u32, dwFlags: windows_sys::Win32::UI::Input::KeyboardAndMouse::TME_LEAVE | 0x2 /* TME_NONCLIENT */, hwndTrack: h, dwHoverTime: 0 };
                    windows_sys::Win32::UI::Input::KeyboardAndMouse::TrackMouseEvent(&mut t);
                    return 0;
                }
            }
            0x02A2 /* WM_NCMOUSELEAVE */ => { ui::cap_hot(ST.with_borrow(|st| st.tab), -1); return 0; }
            // the buttons act on mouse-up (Windows' own behaviour); the press itself is swallowed
            WM_NCLBUTTONDOWN if matches!(wp as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => return 0,
            WM_NCLBUTTONUP if matches!(wp as u32, HTMINBUTTON | HTMAXBUTTON | HTCLOSE) => {
                let cmd = match wp as u32 { HTMINBUTTON => SC_MINIMIZE, HTMAXBUTTON => if IsZoomed(h) != 0 { SC_RESTORE } else { SC_MAXIMIZE }, _ => SC_CLOSE };
                PostMessageW(h, WM_SYSCOMMAND, cmd as usize, 0);
                return 0;
            }
            // the grip between the side pane and the list: drag to resize the pane
            WM_SETCURSOR => {
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                ScreenToClient(h, &mut pt);
                if ui::split_active() || ((lp & 0xFFFF) as u32 == HTCLIENT && ui::split_zone(h, pt.x, pt.y)) {
                    SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEWE));
                    return 1;
                }
            }
            WM_LBUTTONDOWN if ui::split_zone(h, (lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32) => { ui::split_begin(h); return 0; }
            WM_MOUSEMOVE if ui::split_active() => { ui::split_move(h, (lp & 0xFFFF) as i16 as i32); return 0; }
            WM_LBUTTONUP if ui::split_active() => { ui::split_end(); return 0; }
            _ => {}
        }
        match m {
            WM_CREATE => create::on_create(h),
            // mouse buttons 4 / 5 (and keyboard media keys) arrive as APPCOMMAND_BROWSER_BACKWARD / _FORWARD
            0x0319 if matches!((lp >> 16) & 0x7FF, 1 | 2) => { nav(h, (lp >> 16) & 0x7FF == 1); 1 }
            // the list reports its button downs here: middle click on a folder row opens it in a new tab
            WM_PARENTNOTIFY if (wp & 0xFFFF) as u32 == WM_MBUTTONDOWN => {
                let list = ST.with_borrow(|st| st.list);
                let mut pt: POINT = std::mem::zeroed();
                GetCursorPos(&mut pt);
                if WindowFromPoint(pt) == list {
                    ScreenToClient(list, &mut pt);
                    let mut ht: LVHITTESTINFO = std::mem::zeroed();
                    ht.pt = pt;
                    let i = put(list, LVM_SUBITEMHITTEST, 0, &mut ht as *mut _ as isize);
                    let dir = ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| r.dir && !r.hdr).map(|r| st.dir.join(&r.name)));
                    if let Some(d) = dir { tab_open(d); }
                }
                0
            }
            WM_SIZE => {
                let (cw, ch) = ((lp & 0xFFFF) as i32, ((lp >> 16) & 0xFFFF) as i32);
                ui::layout_children(cw, ch);
                InvalidateRect(h, ptr::null(), 0);
                0
            }
            WM_ERASEBKGND => 1, // paint_status fills everything itself
            WM_PAINT => { ui::paint_status(h); 0 }
            WM_COPYDATA => {
                let c = &*(lp as *const windows_sys::Win32::System::DataExchange::COPYDATASTRUCT);
                if c.dwData != TAB_MAGIC || c.lpData.is_null() { return 0; }
                let s: Vec<u16> = std::slice::from_raw_parts(c.lpData as *const u8, c.cbData as usize).as_chunks::<2>().0.iter().map(|b| u16::from_le_bytes([b[0], b[1]])).collect();
                // later: a slow folder must not hold up the sender
                oxyde_common::ui_post::post(h, WM_TAB, String::from_utf16_lossy(&s));
                1
            }
            WM_TAB => {
                let s = oxyde_common::ui_post::take::<String>(wp);
                if let Some((dir, name)) = parse_tab(s.strip_suffix('\0').unwrap_or(&s)) {
                    tab_new();
                    load_now(h, dir); // the file is selected right after
                    if let Some(n) = name { select_row(&n); }
                    if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
                    SetForegroundWindow(h);
                }
                0
            }
            ui::WM_UI => ui_cmd::on_ui(h, wp, lp),
            // WM_DEVICECHANGE: a drive came or went (device tree changed, arrival, removal): the pane lists them (#186)
            0x0219 if matches!(wp, 0x0007 | 0x8000 | 0x8004) => { ui::nav_refresh(); 1 }
            WM_INITMENUPOPUP if sh::menu_msg(m, wp, lp) => 0,
            WM_DRAWITEM | WM_MEASUREITEM if sh::menu_msg(m, wp, lp) => 1,
            WM_NOTIFY => notify::on_notify(h, lp),
            WM_SETFOCUS => { SetFocus(ST.with_borrow(|st| st.list)); 0 }
            WM_TIMER if ui::on_timer(h, wp) => 0,
            WM_TIMER if wp == T_GIVE_UP => { give_up(h); 0 }
            WM_TIMER if wp == 77 => {
                KillTimer(h, 77);
                // captures only (OXYDE_PREVIEW_STATE=tabs,thumbs,select=Name,edit): puts the window in a state to look at
                for tok in env::var("OXYDE_PREVIEW_STATE").unwrap_or_default().split(',') {
                    match tok.split_once('=').unwrap_or((tok, "")) {
                        ("tabs", _) => { tab_open(PathBuf::from(r"C:\Windows\System32")); tab_open(PathBuf::from(r"C:\Users")); ST.with_borrow(|st| ui::place_edit(st.tab)); }
                        ("thumbs", _) => toggle_view(h),
                        ("progress", _) => { jobs::preview_job(); ui::status_dirty(h); }
                        ("select", n) => select_row(n),
                        ("quicklook", n) => { let p = PathBuf::from(n); if let Some(f) = p.file_name() { select_row(&f.to_string_lossy()); } quicklook::toggle(h, &p); }
                        ("edit", t) => { let edit = ST.with_borrow(|st| st.edit); ShowWindow(edit, SW_SHOW); SetWindowTextW(edit, w(if t.is_empty() { r"C:\Windows\System32" } else { t }).as_ptr()); SetFocus(edit); }
                        _ => {}
                    }
                }
                if env::var_os("OXYDE_PREVIEW_MENU").is_some() { PostMessageW(h, WM_PMENU, 0, 0); }
                0
            }
            WM_PMENU => {                match env::var("OXYDE_PREVIEW_MENU").as_deref() {
                    Ok("item") => item_menu(h, Path::new(r"C:\Windows"), &[PathBuf::from(r"C:\Windows\notepad.exe")]),
                    Ok("checks") => { // the look of checked and unchecked entries, with and without an icon
                        use oxyde_common::design::icon as ic;
                        let m = CreatePopupMenu();
                        menu::item(m, 1, ic::SORT_NAME, "Nom", true);
                        menu::item(m, 2, ic::CALENDAR, "Date de modification", false);
                        menu::item(m, 3, ic::SIZE, "Taille", false);
                        menu::sep(m);
                        menu::item(m, 4, ic::UP, "Croissant", true);
                        menu::item(m, 5, ic::DOWN, "Décroissant", false);
                        menu::track(h, m);
                    }
                    Ok("folder") => item_menu(h, Path::new(r"C:\Windows"), &[PathBuf::from(r"C:\Windows\Fonts")]),
                    _ => bg_menu(h),
                }
                0
            }
            WM_APP => { reload(h); 0 }
            WM_SELECT => { select_row(&oxyde_common::ui_post::take::<String>(wp)); 0 }
            shellwin::WM_SHELL_SELECT => { shell_select(h as isize, oxyde_common::ui_post::take::<PathBuf>(lp as usize)); 0 }
            WM_JOB => {
                let err = oxyde_common::ui_post::take::<Option<String>>(wp);
                reload(h);
                ui::status_dirty(h);
                if let Some(e) = err { oxyde_common::dialog::alert(h as _, "Oxyde Explorer", &e); }
                0
            }
            WM_NAV => {
                match wp {
                    1 => nav(h, true),
                    2 => nav(h, false),
                    3 => { let (_, dir, sel) = selected(); properties(&sel.first().cloned().unwrap_or(dir)); }
                    _ => if let Some(p) = cur_dir().parent() { load(h, p.to_path_buf()) },
                }
                0
            }
            watch::WM_WATCH => {
                // another program changed the folder: refresh, unless that would pull the rug from under the user
                // (search hits shown, a name being typed, a mouse drag, a copy running: its end refreshes anyway)
                let list = ST.with_borrow(|st| st.list);
                let cur = cur_dir();
                let calm = !ui::searching() && !jobs::busy() && put(list, LVM_GETEDITCONTROL, 0, 0) == 0 && windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture().is_null()
                    && !is_favs(&cur) && !is_bin(&cur) && !sh::is_portable(&cur);
                if calm && watch::current(wp) {
                    match watch::take() {
                        Some(names) if names.is_empty() => {} // déjà traités par un message précédent
                        Some(names) => refresh_some(h, cur, names),
                        None => load_with(h, cur, true, LISTING_WAIT),
                    }
                }
                0
            }
            WM_LISTED => { listed(h, oxyde_common::ui_post::take::<Listed>(wp)); 0 }
            WM_FOUND => { found(h, oxyde_common::ui_post::take::<search::Found>(wp)); 0 }
            WM_DIRSIZE => {
                let (era, name, n) = oxyde_common::ui_post::take::<(u32, String, u64)>(wp);
                if era == GEN.load(Relaxed) {
                    let (list, row) = ST.with_borrow_mut(|st| (st.list, st.rows.iter_mut().position(|r| r.dir && r.name == name).inspect(|&i| st.rows[i].size = n)));
                    if let Some(i) = row { put(list, LVM_REDRAWITEMS, i, i as isize); }
                }
                0
            }
            WM_DRIVES => { ui::nav_refresh(); 0 }
            WM_ICON => {
                let (era, name, icon) = oxyde_common::ui_post::take::<(u32, String, i32)>(wp);
                if era == GEN.load(std::sync::atomic::Ordering::Relaxed) {
                    let (list, row) = ST.with_borrow_mut(|st| {
                        let i = st.rows.iter().position(|r| !r.hdr && r.name == name);
                        if let Some(r) = i.and_then(|i| st.rows.get_mut(i)) { r.icon = icon; }
                        (st.list, i)
                    });
                    if let Some(i) = row { put(list, LVM_REDRAWITEMS, i, i as isize); }
                }
                0
            }
            WM_THUMB => {
                let (era, row, bmp) = oxyde_common::ui_post::take::<(u32, usize, isize)>(wp);
                let (list, himl) = ST.with_borrow(|st| (st.list, st.himl));
                if era == GEN.load(std::sync::atomic::Ordering::Relaxed) && bmp == 0 {
                    // ligne hors de la zone visible, vignette non faite : elle sera redemandée quand on y revient
                    ST.with_borrow_mut(|st| if let Some(r) = st.rows.get_mut(row).filter(|r| r.thumb == -1) { r.thumb = -2; });
                } else if era == GEN.load(std::sync::atomic::Ordering::Relaxed) {
                    let idx = ImageList_Add(himl as _, bmp as _, ptr::null_mut());
                    let ok = idx >= 0 && ST.with_borrow_mut(|st| st.rows.get_mut(row).map(|r| r.thumb = idx).is_some());
                    if ok { put(list, LVM_REDRAWITEMS, row, row as isize); }
                }
                windows_sys::Win32::Graphics::Gdi::DeleteObject(bmp as _);
                0
            }
            WM_GO => {
                let (edit, list) = ST.with_borrow(|st| (st.edit, st.list));
                if wp == 13 {
                    let mut buf = vec![0u16; GetWindowTextLengthW(edit) as usize + 1];
                    let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32) as usize;
                    let p = PathBuf::from(String::from_utf16_lossy(&buf[..n]).trim().trim_matches('"'));
                    let text = String::from_utf16_lossy(&buf[..n]);
                    if let Some(q) = text.trim().strip_prefix('?') {
                        if !q.trim().is_empty() { search(h, q.trim()); SetFocus(list); return 0; } // keep the query in the bar
                    } else if p.is_dir() { load(h, p); }
                }
                SetWindowTextW(edit, w(&cur_dir().to_string_lossy()).as_ptr()); // also undoes a bad path / Esc
                SetFocus(list);
                0
            }
            WM_DESTROY => { ui::cols_save(ST.with_borrow(|st| st.list)); save_place(h); shellwin::revoke(); PostQuitMessage(0); 0 }
            _ => DefWindowProcW(h, m, wp, lp),
        }
    }
}
