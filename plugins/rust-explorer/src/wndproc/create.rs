//! WM_CREATE: builds the chrome, the left pane, the address box and the virtual list, then opens the first folder.
use crate::*;

#[allow(unsafe_op_in_unsafe_fn)]
pub(super) unsafe fn on_create(h: HWND) -> LRESULT {
        let inst = GetModuleHandleW(ptr::null());
        oxyde_common::win::set_window_icons(h); // the File Explorer icon (app.ico, extracted from explorer.exe), big and small
        ui::frame_init(h);
        // the chrome (tabs, toolbar, address pill) is one painted window; the address box is a real edit inside its pill
        let tab = CreateWindowExW(0, w("RxChrome").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | WS_CLIPCHILDREN, 0, 0, 0, 0, h, 0 as _, inst, ptr::null());
        ui::nav_init(CreateWindowExW(0, w("RxNav").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 0, 0, h, 0 as _, inst, ptr::null()));
        let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32, 0, 0, 0, 0, tab, 0 as _, inst, ptr::null());
        put(edit, WM_SETFONT, ui::tfont(oxyde_common::design::BODY) as usize, 1);
        EDIT_OLD.store(SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
        let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_OWNERDATA | LVS_EDITLABELS | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS, 0, 0, 0, 0, h, 0 as _, inst, ptr::null());
        put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER | LVS_EX_HEADERDRAGDROP) as isize);
        let mut fi: SHFILEINFOW = std::mem::zeroed();
        let il = SHGetFileInfoW(w("C:\\").as_ptr(), 0, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON);
        put(list, LVM_SETIMAGELIST, LVSIL_SMALL as usize, il as isize);
        let himl = ImageList_Create(THUMB, THUMB, ILC_COLOR32, 64, 64) /* thumbnails are drawn 1:1; sc(THUMB) frames them */;
        put(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, himl as isize);
        // tile: width THUMB + 40 (low word), height THUMB + 36 (high word)
        put(list, LVM_SETICONSPACING, 0, (((ui::sc(THUMB + oxyde_common::design::ESP_20 + oxyde_common::design::ESP_16)) as isize) << 16) | (ui::sc(THUMB + oxyde_common::design::H_ROW)) as isize);
        sh::start_thumbs(h as isize);
        sh::start_icons(h as isize);
        ST.with_borrow_mut(|st| st.himl = himl as isize);
        // the same columns, in the same order, as Explorer's details view
        col(list, 0, "Nom", ui::sc(G360), false);
        col(list, 1, "Modifié le", ui::sc(G200), false); // dates left, sizes right-aligned (Segoe UI Variable digits are proportional)
        col(list, 2, "Type", ui::sc(G150), false);
        col(list, 3, "Taille", ui::sc(G104), true);
        ui::cols_restore(list);
        ui::style_list(list);
        if single_click() { put(list, LVM_SETEXTENDEDLISTVIEWSTYLE, LVS_EX_ONECLICKACTIVATE as usize, LVS_EX_ONECLICKACTIVATE as isize); }
        ST.with_borrow_mut(|st| { st.list = list; st.tab = tab; st.edit = edit; st.tabs = vec![PathBuf::new()]; });
        ui::place_edit(tab);
        let _ = sh::register_drop(list as _, h as isize);
        let _ = sh::register_drop(ui::nav_window() as _, h as isize); // drops onto the left pane's folders
        let (start, pick) = start_target();
        load_now(h, start);
        // the list is still 0x0 here, so scrolling to the row now is lost: select it once the window is shown and sized
        if let Some(name) = pick { oxyde_common::ui_post::post(h, WM_SELECT, name); }
        shellwin::navigated(&cur_dir());
        shellwin::register(h as isize);
        if std::env::var_os("OXYDE_PREVIEW").is_none() { sh::warm(); quicklook::warm(); }
        0
}
