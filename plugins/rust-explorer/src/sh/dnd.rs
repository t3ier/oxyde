//! OLE drag and drop: dragging files out of the list, and the list as a drop target.
use super::*;

/// Starts an OLE drag of `paths` (blocks until dropped).
pub fn drag(h: *mut c_void, paths: &[PathBuf]) -> Result<()> {
    unsafe {
        let hwnd = HWND(h);
        let data: IDataObject = ui(hwnd, paths)?;
        SHDoDragDrop(Some(hwnd), &data, None, DROPEFFECT_COPY | DROPEFFECT_MOVE | DROPEFFECT_LINK)?;
        Ok(())
    }
}

pub(super) fn hdrop_paths(o: &IDataObject) -> Result<Vec<PathBuf>> {
    unsafe {
        let fmt = FORMATETC { cfFormat: CF_HDROP.0, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let mut med = o.GetData(&fmt)?;
        let hd = HDROP(med.u.hGlobal.0);
        let mut out = vec![];
        for i in 0..DragQueryFileW(hd, u32::MAX, None) {
            let mut buf = vec![0u16; DragQueryFileW(hd, i, None) as usize + 1];
            let n = DragQueryFileW(hd, i, Some(&mut buf)) as usize;
            out.push(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
        }
        ReleaseStgMedium(&mut med);
        Ok(out)
    }
}

#[implement(IDropTarget)]
struct DropT { main: isize, own: isize, dragged: std::cell::RefCell<Vec<PathBuf>>, lit: std::cell::Cell<isize> }


/// Same drive moves, another drive copies, Ctrl forces a copy, like Explorer.
fn copies(k: MODIFIERKEYS_FLAGS, from: Option<&PathBuf>, to: &std::path::Path) -> bool {
    k.0 & 8 != 0 || from.and_then(|p| p.components().next()) != to.components().next() // 8 = MK_CONTROL
}

/// What a drop onto `to` really has to do: nothing for a folder onto itself, or a move into the folder it is in.
pub(super) fn to_do(paths: Vec<PathBuf>, to: &std::path::Path, copy: bool) -> Vec<PathBuf> {
    paths.into_iter().filter(|p| p != to && (copy || p.parent() != Some(to))).collect()
}

impl DropT {
    /// The folder a drop at screen point `pt` goes into, lighting what the pointer is over (#187): a folder of the
    /// left pane, a folder row, else the folder shown.
    fn target(&self, pt: &POINTL) -> Option<PathBuf> {
        use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::ScreenToClient};
        let mut p = POINT { x: pt.x, y: pt.y };
        let nav = crate::ui::nav_window();
        if self.own == nav {
            unsafe { ScreenToClient(nav as _, &mut p) };
            let hit = crate::ui::nav_at(p.y);
            crate::ui::nav_hot(hit.as_ref().map_or(-1, |h| h.0 as i32));
            return hit.map(|h| h.1);
        }
        let list = crate::ST.with_borrow(|st| st.list);
        unsafe { ScreenToClient(list, &mut p) };
        let mut ht: crate::LVHITTESTINFO = unsafe { std::mem::zeroed() };
        ht.pt = p;
        let i = crate::put(list, crate::LVM_HITTEST, 0, &mut ht as *mut _ as isize);
        let row = crate::ST.with_borrow(|st| usize::try_from(i).ok().and_then(|i| st.rows.get(i)).filter(|r| (r.dir || r.name == crate::BIN) && !r.hdr).map(|r| st.dir.join(&r.name)));
        // a folder that is being dragged is no target for itself
        let row = row.filter(|t| !self.dragged.borrow().contains(t));
        self.light(if row.is_some() { i } else { -1 });
        Some(row.unwrap_or_else(crate::cur_dir))
    }

    fn light(&self, i: isize) {
        let old = self.lit.replace(i);
        if old == i { return; }
        let list = crate::ST.with_borrow(|st| st.list);
        for (row, state) in [(old, 0), (i, crate::LVIS_DROPHILITED)] {
            if row < 0 { continue; }
            let mut it: crate::LVITEMW = unsafe { std::mem::zeroed() };
            it.stateMask = crate::LVIS_DROPHILITED;
            it.state = state;
            crate::put(list, crate::LVM_SETITEMSTATE, row as usize, &it as *const _ as isize);
            crate::put(list, crate::LVM_REDRAWITEMS, row as usize, row);
        }
    }

    fn unlight(&self) {
        if self.own == crate::ui::nav_window() { crate::ui::nav_hot(-1); } else { self.light(-1); }
    }

    unsafe fn offer(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) {
        let to = self.target(pt);
        unsafe {
            *e = match to {
                None => DROPEFFECT_NONE,
                Some(to) if crate::is_bin(&to) => DROPEFFECT_MOVE,
                Some(to) if copies(k, self.dragged.borrow().first(), &to) => DROPEFFECT_COPY,
                Some(_) => DROPEFFECT_MOVE,
            }
        };
    }
}

impl IDropTarget_Impl for DropT_Impl {
    fn DragEnter(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        *self.dragged.borrow_mut() = o.ok().and_then(hdrop_paths).unwrap_or_default();
        unsafe { self.offer(k, pt, e) };
        Ok(())
    }
    fn DragOver(&self, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        unsafe { self.offer(k, pt, e) };
        Ok(())
    }
    fn DragLeave(&self) -> Result<()> {
        self.unlight();
        Ok(())
    }
    fn Drop(&self, o: Ref<'_, IDataObject>, k: MODIFIERKEYS_FLAGS, pt: &POINTL, e: *mut DROPEFFECT) -> Result<()> {
        let to = self.target(pt);
        self.unlight();
        let Some(to) = to else {
            unsafe { *e = DROPEFFECT_NONE };
            return Ok(());
        };
        let paths = hdrop_paths(o.ok()?)?;
        if crate::is_bin(&to) {
            // onto the Recycle Bin icon: into the bin, undoable, like Explorer
            unsafe { *e = DROPEFFECT_MOVE };
            let _ = fileop(self.main as *mut c_void, Op::Delete, &paths, &to);
            unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
            return Ok(());
        }
        let copy = copies(k, paths.first(), &to);
        let paths = to_do(paths, &to, copy);
        if paths.is_empty() {
            unsafe { *e = DROPEFFECT_NONE };
            return Ok(());
        }
        unsafe { *e = if copy { DROPEFFECT_COPY } else { DROPEFFECT_MOVE } };
        let fast = crate::jobs::can_fast_copy(&paths, &to) && !(!copy && paths.iter().all(|p| crate::jobs::same_volume(p, &to))) && crate::jobs::writable(&to);
        if fast && !crate::jobs::busy() {
            // hors du thread d'interface : la source du glisser-déposer n'attend pas la fin de la copie ; l'écran se recharge à la fin du travail
            // la suppression de la source est faite par le travail : annoncer COPY, sinon la source supprimerait avant la fin de la copie
            unsafe { *e = DROPEFFECT_COPY };
            crate::jobs::copy(self.main, paths, to, !copy);
            return Ok(());
        }
        let _ = fileop(self.main as *mut c_void, if copy { Op::Copy } else { Op::Move }, &paths, &to);
        unsafe { let _ = PostMessageW(Some(HWND(self.main as *mut c_void)), crate::WM_APP, WPARAM(0), LPARAM(0)); }
        Ok(())
    }
}

pub fn register_drop(list: *mut c_void, main: isize) -> Result<()> {
    let t: IDropTarget = DropT { main, own: list as isize, dragged: Default::default(), lit: std::cell::Cell::new(-1) }.into();
    unsafe { RegisterDragDrop(HWND(list), &t) }
}

#[cfg(test)]
mod drop_tests {
    use std::path::PathBuf;

    #[test]
    fn a_drop_that_changes_nothing_is_skipped() {
        let p = |s: &str| PathBuf::from(s);
        let to = p(r"C:\a");
        let list = || vec![p(r"C:\a"), p(r"C:\a\x.txt"), p(r"C:\b\y.txt")];
        assert_eq!(super::to_do(list(), &to, false), [p(r"C:\b\y.txt")]);
        assert_eq!(super::to_do(list(), &to, true), [p(r"C:\a\x.txt"), p(r"C:\b\y.txt")]); // Ctrl: a copy next to it
    }
}
