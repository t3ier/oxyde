//! The system clipboard, like Explorer: files plus the "Preferred DropEffect" (copy or cut).
use super::*;

/// Puts `paths` on the system clipboard like Explorer: the shell's own data object plus the "Preferred DropEffect"
/// marker (copy or cut), so Ctrl+V works in a real Explorer window and in other file managers.
pub fn clip_set(h: *mut c_void, paths: &[PathBuf], cut: bool) -> Result<()> {
    unsafe {
        let data: IDataObject = ui(HWND(h), paths)?;
        let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let hg = GlobalAlloc(GMEM_MOVEABLE, 4)?;
        *(GlobalLock(hg) as *mut u32) = if cut { DROPEFFECT_MOVE.0 } else { DROPEFFECT_COPY.0 };
        let _ = GlobalUnlock(hg);
        let med = STGMEDIUM { tymed: TYMED_HGLOBAL.0 as u32, u: STGMEDIUM_0 { hGlobal: hg }, pUnkForRelease: std::mem::ManuallyDrop::new(None) };
        data.SetData(&fmt, &med, true)?; // the data object owns the memory from here
        OleSetClipboard(&data)
    }
}

/// What is on the system clipboard as files: (paths, cut?). None = no files there.
pub fn clip_get() -> Option<(Vec<PathBuf>, bool)> {
    unsafe {
        let o = OleGetClipboard().ok()?;
        let paths = hdrop_paths(&o).ok().filter(|p| !p.is_empty())?;
        let fmt = FORMATETC { cfFormat: RegisterClipboardFormatW(w!("Preferred DropEffect")) as u16, ptd: std::ptr::null_mut(), dwAspect: DVASPECT_CONTENT.0, lindex: -1, tymed: TYMED_HGLOBAL.0 as u32 };
        let cut = o.GetData(&fmt).ok().is_some_and(|mut m| {
            let p = GlobalLock(m.u.hGlobal) as *const u32;
            let v = if p.is_null() { 0 } else { *p };
            let _ = GlobalUnlock(m.u.hGlobal);
            ReleaseStgMedium(&mut m);
            v & DROPEFFECT_MOVE.0 != 0
        });
        Some((paths, cut))
    }
}

pub fn clip_clear() { unsafe { let _ = OleSetClipboard(None); } }
