use std::{cell::RefCell, ffi::c_void, path::PathBuf};
use windows::{core::*, Win32::{Foundation::*, System::{Com::*, DataExchange::RegisterClipboardFormatW, Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock}, Ole::*, SystemServices::MODIFIERKEYS_FLAGS}, UI::{Shell::{Common::ITEMIDLIST, *}, WindowsAndMessaging::*}}};

#[derive(Clone, Copy)]
pub enum Op { Copy, Move, Delete }

/// A known folder where Windows says it is (it may be moved to another drive).
pub fn known_dir(id: &GUID) -> Option<PathBuf> {
    unsafe {
        let p = SHGetKnownFolderPath(id, KF_FLAG_DEFAULT, None).ok()?;
        let s = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const c_void));
        s.map(PathBuf::from)
    }
}

pub fn init() { unsafe { let _ = OleInitialize(None); } }

// the pieces, each in its own file; everything they offered stays reachable as sh::name
mod portable; mod thumbs; mod thumbcache; mod icons; mod iconcache; mod menuskip; mod clip; mod dnd;
pub use {portable::*, thumbs::*, icons::*, clip::*, dnd::*};


use oxyde_common::wstr::wide_os as wide;

/// The shell item of a path: a file, or something on a phone (listed before).
fn item(p: &PathBuf) -> Result<IShellItem> {
    match ITEMS.with_borrow(|m| m.get(p).cloned()) {
        Some(it) => Ok(it),
        None => unsafe { SHCreateItemFromParsingName(PCWSTR(wide(p).as_ptr()), None) },
    }
}

/// Pastes what is on the clipboard but has no path: files copied from a phone (#160).
pub fn paste_items(h: *mut c_void, to: &PathBuf) -> Result<()> {
    unsafe {
        let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        fo.SetOwnerWindow(HWND(h))?;
        fo.SetOperationFlags(FOF_RENAMEONCOLLISION)?;
        fo.CopyItems(&OleGetClipboard()?, &item(to)?)?;
        fo.PerformOperations()
    }
}

/// Copy / move into `to`, or recycle. Must not be called while ST is borrowed (the shell pumps messages).
pub fn fileop(h: *mut c_void, op: Op, from: &[PathBuf], to: &PathBuf) -> Result<()> {
    unsafe {
        let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        fo.SetOwnerWindow(HWND(h))?;
        fo.SetOperationFlags(if matches!(op, Op::Delete) { FOF_ALLOWUNDO } else { FOF_RENAMEONCOLLISION })?;
        let dest = if matches!(op, Op::Delete) { None } else { Some(item(to)?) };
        for p in from {
            let it = item(p)?;
            match (op, &dest) {
                (Op::Copy, Some(d)) => fo.CopyItem(&it, d, PCWSTR::null(), None)?,
                (Op::Move, Some(d)) => fo.MoveItem(&it, d, PCWSTR::null(), None)?,
                _ => fo.DeleteItem(&it, None)?,
            }
        }
        fo.PerformOperations()
    }
}

/// Rename through the shell: a file in use gets its "Try again" box and a taken name is asked about (#385).
/// Like `fileop`, not while ST is borrowed.
pub fn rename(h: *mut c_void, from: &PathBuf, new: &str) -> Result<()> {
    unsafe {
        let fo: IFileOperation = CoCreateInstance(&FileOperation, None, CLSCTX_ALL)?;
        fo.SetOwnerWindow(HWND(h))?;
        fo.SetOperationFlags(FOF_ALLOWUNDO)?;
        fo.RenameItem(&item(from)?, PCWSTR(wide(PathBuf::from(new)).as_ptr()), None)?;
        fo.PerformOperations()
    }
}


struct Pidls(Vec<*mut ITEMIDLIST>);
impl Drop for Pidls { fn drop(&mut self) { for p in &self.0 { unsafe { CoTaskMemFree(Some(*p as *const c_void)) }; } } }

/// A shell UI object (IContextMenu, IDataObject...) for items that all live in one folder.
fn ui<T: Interface>(h: HWND, paths: &[PathBuf]) -> Result<T> {
    // une grande sélection : le dossier est ouvert une fois, les noms sont résolus dans ce dossier (un seul appel par fichier,
    // au lieu d'un chemin complet à analyser par le shell)
    if paths.len() > 2 && let Some(parent) = common_parent(paths) && let Ok(o) = by_parent::<T>(h, parent, paths) { return Ok(o); }
    unsafe {
        let mut abs = Pidls(vec![]);
        for p in paths {
            abs.0.push(SHGetIDListFromObject(&item(p)?)?);
        }
        let parent: IShellFolder = SHBindToParent(abs.0[0], None)?;
        let kids: Vec<*const ITEMIDLIST> = abs.0.iter().map(|&p| ILFindLastID(p) as *const _).collect();
        parent.GetUIObjectOf(h, &kids, None)
    }
}

/// Le dossier commun à tous les chemins, hors éléments connus du shell seul (téléphone).
pub(crate) fn common_parent(paths: &[PathBuf]) -> Option<&std::path::Path> {
    let parent = paths.first()?.parent()?;
    paths.iter().all(|p| p.parent() == Some(parent) && p.file_name().is_some() && ITEMS.with_borrow(|m| !m.contains_key(p))).then_some(parent)
}

fn by_parent<T: Interface>(h: HWND, parent: &std::path::Path, paths: &[PathBuf]) -> Result<T> {
    unsafe {
        let folder: IShellFolder = item(&parent.to_path_buf())?.BindToHandler(None::<&IBindCtx>, &BHID_SFObject)?;
        let mut kids = Pidls(vec![]);
        for p in paths {
            let name = p.file_name().ok_or_else(|| Error::from(E_FAIL))?;
            let mut pidl = std::ptr::null_mut();
            folder.ParseDisplayName(h, None::<&IBindCtx>, PCWSTR(wide(PathBuf::from(name)).as_ptr()), None, &mut pidl, std::ptr::null_mut())?;
            kids.0.push(pidl);
        }
        let rel: Vec<*const ITEMIDLIST> = kids.0.iter().map(|&p| p as *const _).collect();
        folder.GetUIObjectOf(h, &rel, None)
    }
}

/// The first right click used to wait for every shell extension (OneDrive, 7-Zip, Git...) to load: this loads them ahead, on a
/// thread of its own, by building one file menu and one folder menu nobody sees.
pub fn warm() {
    let _ = oxyde_common::guard::spawn("rx", "sh#1", || unsafe {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let win = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_default());
        for p in [win.join("win.ini"), win] {
            if let Ok(cm) = ui::<IContextMenu>(HWND::default(), &[p]) && let Ok(menu) = CreatePopupMenu() {
                let _ = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL);
                let _ = DestroyMenu(menu);
            }
        }
        CoUninitialize();
    });
}

thread_local! { static CM2: RefCell<Option<IContextMenu2>> = const { RefCell::new(None) }; }

/// Forwards owner-draw / init-popup menu messages so submenus like "Send to" get filled in.
pub fn menu_msg(m: u32, wp: usize, lp: isize) -> bool {
    CM2.with_borrow(|c| c.as_ref().is_some_and(|c| unsafe { c.HandleMenuMsg(m, WPARAM(wp), LPARAM(lp)).is_ok() }))
}

/// The name Windows shows for its own "Send to > Compressed (zipped) folder": the stem of the .ZFSendToTarget file in SendTo.
/// Lu une fois : appelé à chaque ouverture de sous-menu, le dossier SendTo ne change pas pendant la session.
pub(crate) fn system_zip_name() -> Option<String> {
    static NAME: std::sync::OnceLock<Option<String>> = std::sync::OnceLock::new();
    NAME.get_or_init(|| {
        let dir = oxyde_common::paths::appdata(r"Microsoft\Windows\SendTo")?;
        let f = std::fs::read_dir(dir).ok()?.flatten().map(|e| e.path()).find(|p| p.extension().is_some_and(|x| x.eq_ignore_ascii_case("ZFSendToTarget")))?;
        f.file_stem().map(|s| s.to_string_lossy().into_owned())
    }).clone()
}

/// Takes Windows' own zip entry out of `m` and its already built submenus: archives are made with 7-Zip, whose entries stay.
/// Nothing is initialised here: the Send to submenu is filled only when it is opened (see `show`), which
/// keeps its folder listing and icons out of the time the menu takes to appear.
unsafe fn strip_system_zip(m: HMENU) {
    use windows::Win32::UI::WindowsAndMessaging::{DeleteMenu, GetMenuItemCount, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
    let Some(name) = system_zip_name() else { return };
    unsafe fn strip(m: HMENU, name: &str) { unsafe {
        for i in (0..GetMenuItemCount(Some(m)).max(0)).rev() {
            let mut b = [0u16; 256];
            let n = GetMenuStringW(m, i as u32, Some(&mut b), MF_BYPOSITION);
            if String::from_utf16_lossy(&b[..n.max(0) as usize]).replace('&', "").eq_ignore_ascii_case(name) {
                let _ = DeleteMenu(m, i as u32, MF_BYPOSITION);
                continue;
            }
            let sub = GetSubMenu(m, i);
            if !sub.is_invalid() { strip(sub, name); }
        }
    } }
    unsafe { strip(m, &name) };
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    unsafe { (*(lp.0 as *mut Vec<isize>)).push(h.0 as isize); }
    TRUE
}

pub(crate) fn top_windows() -> Vec<isize> {
    let mut v: Vec<isize> = vec![];
    unsafe { let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize)); }
    v
}

pub(crate) fn keep_on_screen(before: Vec<isize>) { super::keep_on_screen(before) }

/// The real shell context menu for `paths`, so 7-Zip/Git/etc. entries show up. `extra` = our own items on top
/// (ids above the shell's range); returns the one picked, None when the shell handled the pick or nothing was picked.
pub fn show(h: *mut c_void, paths: &[PathBuf], extra: &[(u32, &str)]) -> Result<Option<u32>> {
    unsafe {
        let hwnd = HWND(h);
        let skip = menuskip::skip_for(paths);
        let cm: IContextMenu = ui(hwnd, paths)?;
        let menu = CreatePopupMenu()?;
        // Shift: the extended verbs like in Explorer, "Copy as path" among them (#239)
        let shift = windows_sys::Win32::UI::Input::KeyboardAndMouse::GetKeyState(0x10) < 0; // VK_SHIFT
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, if shift { CMF_NORMAL | CMF_EXTENDEDVERBS } else { CMF_NORMAL }).ok()?;
        drop(skip);
        strip_system_zip(menu);
        if !extra.is_empty() {
            let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in extra.iter().rev() {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_STRING, *id as usize, PCWSTR(t.as_ptr()));
                let bmp = crate::menu::icon_bitmap(super::extra_glyph(*id));
                if !bmp.is_null() {
                    let mi = windows_sys::Win32::UI::WindowsAndMessaging::MENUITEMINFOW { cbSize: size_of::<windows_sys::Win32::UI::WindowsAndMessaging::MENUITEMINFOW>() as u32, fMask: 0x80, hbmpItem: bmp, ..std::mem::zeroed() }; // MIIM_BITMAP
                    windows_sys::Win32::UI::WindowsAndMessaging::SetMenuItemInfoW(menu.0 as _, *id, 0, &mi);
                }
            }
        }
        CM2.set(cm.cast::<IContextMenu2>().ok());
        let pt = { let p = crate::menu::pos(h); POINT { x: p.x, y: p.y } };
        // the charter's own popup draws the shell's items (what installed apps add included); the shell only gets its messages
        let owner = |msg: u32, wp: usize, lp: isize| {
            let c = CM2.take();
            if let Some(c) = &c { let _ = c.HandleMenuMsg(msg, WPARAM(wp), LPARAM(lp)); }
            CM2.set(c);
            if msg == 0x0117 { strip_system_zip(HMENU(wp as _)); } // WM_INITMENUPOPUP: a submenu has just been filled (Send to)
        };
        oxyde_common::cmenu::organize_next();
        let id = oxyde_common::cmenu::track(h as _, menu.0 as _, windows_sys::Win32::Foundation::POINT { x: pt.x, y: pt.y }, &owner);
        CM2.set(None);
        crate::menu::release();
        if extra.iter().any(|e| e.0 as i32 == id) {
            DestroyMenu(menu)?;
            return Ok(Some(id as u32));
        }
        if id > 0 {
            // ptInvoke: without it dialogs the shell opens ("Open with" > choose another app) land off screen
            let ci = CMINVOKECOMMANDINFOEX {
                cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
                fMask: CMIC_MASK_PTINVOKE,
                hwnd,
                lpVerb: PCSTR((id - 1) as usize as *const u8),
                nShow: SW_SHOWNORMAL.0,
                ptInvoke: pt,
                ..Default::default()
            };
            let before = top_windows();
            cm.InvokeCommand(&ci as *const _ as *const CMINVOKECOMMANDINFO)?;
            keep_on_screen(before);
        }
        DestroyMenu(menu)?;
        Ok(None)
    }
}

#[cfg(test)]
pub fn menu_dump(paths: &[PathBuf]) -> Vec<String> {
    use windows::Win32::UI::WindowsAndMessaging::{GetMenuItemCount, GetMenuItemID, GetMenuStringW, GetSubMenu, MF_BYPOSITION};
    fn walk(m: HMENU, depth: usize, out: &mut Vec<String>) {
        unsafe {
            for i in 0..GetMenuItemCount(Some(m)).max(0) as u32 {
                let mut b = [0u16; 256];
                let n = GetMenuStringW(m, i, Some(&mut b), MF_BYPOSITION);
                out.push(format!("{}{} (id {})", "  ".repeat(depth), String::from_utf16_lossy(&b[..n.max(0) as usize]), GetMenuItemID(m, i as i32)));
                let sub = GetSubMenu(m, i as i32);
                if !sub.is_invalid() { walk(sub, depth + 1, out); }
            }
        }
    }
    let mut out = vec![];
    unsafe {
        let cm: IContextMenu = ui(HWND::default(), paths).unwrap();
        let menu = CreatePopupMenu().unwrap();
        cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok().unwrap();
        strip_system_zip(menu);
        walk(menu, 0, &mut out);
    }
    out
}


/// Ejects a removable drive (USB stick, card) the way Explorer's "Eject" does: the shell's own `eject` verb on the drive, which
/// flushes, locks and dismounts the volume, then tells the device it may be removed. Err = the volume is busy or the verb is missing.
pub fn eject(h: *mut c_void, root: &PathBuf) -> Result<()> {
    unsafe {
        let cm: IContextMenu = ui(HWND(h), std::slice::from_ref(root))?;
        let menu = CreatePopupMenu()?; // the verb only exists once the menu has been queried
        let r = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL).ok();
        let _ = DestroyMenu(menu);
        r?;
        let info = CMINVOKECOMMANDINFO { cbSize: size_of::<CMINVOKECOMMANDINFO>() as u32, hwnd: HWND(h), lpVerb: PCSTR(b"eject\0".as_ptr()), nShow: SW_SHOWNORMAL.0, ..Default::default() };
        cm.InvokeCommand(&info)
    }
}
