//! Commands of the painted chrome and of the left pane (WM_UI): tabs, back / forward / up, cut / copy / paste, the pane clicks.
use crate::*;

#[allow(unsafe_op_in_unsafe_fn)]
pub(super) unsafe fn on_ui(h: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match wp {
            1 => { let n = ST.with_borrow(|st| st.tabs.len()); if (lp as usize) < n { tab_select(h, lp as usize); } }
            2 => tab_close_at(h, lp as usize),
            3 => tab_new(),
            4 => nav(h, true),
            5 => nav(h, false),
            6 => { if let Some(p) = cur_dir().parent() { load(h, p.to_path_buf()) } }
            7 => { ui::nav_refresh(); reload(h) }
            8 => toggle_view(h),
            9 => search_focus(),
            10..=14 => {
                let (list, dir, paths) = selected();
                match wp {
                    10 | 11 if !paths.is_empty() => { let _ = sh::clip_set(h, &paths, wp == 10); }
                    12 => { paste(h, &dir); reload(h); }
                    13 => {
                        let i = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
                        if i >= 0 { SetFocus(list); put(list, LVM_EDITLABELW, i as usize, 0); }
                    }
                    14 if !paths.is_empty() => { let _ = sh::fileop(h, sh::Op::Delete, &paths, &dir); reload(h); }
                    _ => {}
                }
            }
            20 => { if let Some(p) = ui::nav_path(lp as usize) { if is_bin(&p) { activate(h, p, true); } else if p.is_file() { activate(h, p, false); } else { load(h, p); } } } // an item of the left pane: a folder or a pinned file
            24 => { if let Some(p) = ui::nav_path(lp as usize).filter(|p| p.is_dir() && !is_bin(p)) { tab_open(p); } } // middle click in the left pane
            23 => bg_menu(h), // the folder menu: a long list leaves no empty spot to right-click (#320)
            21 => { if let Some(p) = ui::crumb_path(lp as usize) { load(h, p); } } // a part of the path in the address pill
            22 => { if let Some(p) = ui::nav_context(h, lp as usize) { if let Some(t) = p.to_string_lossy().strip_prefix("\u{1}tab\u{1}") { tab_open(PathBuf::from(t)); } else if is_bin(&p) { activate(h, p, true); } else if p.is_file() { activate(h, p, false); } else { load(h, p); } } } // right-click in the left pane: its own menu
            _ => {}
        }
        0
}
