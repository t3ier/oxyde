//! L'éditeur d'une note : le champ de texte riche de Windows (RichEdit), aux couleurs de la charte.
use crate::scene::Format;
use ffi::*;
use oxyde_common::{design, style, wstr::wide};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, RECT},
    Graphics::Gdi::{CreateRectRgn, SetWindowRgn},
    System::LibraryLoader::{GetModuleHandleW, LoadLibraryW},
    UI::{Input::KeyboardAndMouse::SetFocus, WindowsAndMessaging::*},
};

mod ffi;

fn send(h: HWND, msg: u32, wp: usize, lp: LPARAM) -> isize {
    // SAFETY: les pointeurs passés en `lp` vivent pendant l'appel (envoi synchrone).
    unsafe { SendMessageW(h, msg, wp, lp) }
}

struct Stream<'a> {
    data: &'a mut Vec<u8>,
    at: usize,
}

unsafe extern "system" fn read_cb(cookie: usize, buf: *mut u8, n: i32, done: *mut i32) -> u32 {
    // SAFETY: `cookie` est le `Stream` vivant de `set_rtf` ; `buf` a `n` octets.
    unsafe {
        let s = &mut *(cookie as *mut Stream);
        let take = (s.data.len() - s.at).min(n as usize);
        std::ptr::copy_nonoverlapping(s.data.as_ptr().add(s.at), buf, take);
        s.at += take;
        *done = take as i32;
    }
    0
}

unsafe extern "system" fn write_cb(cookie: usize, buf: *mut u8, n: i32, done: *mut i32) -> u32 {
    // SAFETY: `cookie` est le `Stream` vivant de `rtf` ; `buf` a `n` octets.
    unsafe {
        let s = &mut *(cookie as *mut Stream);
        s.data.extend_from_slice(std::slice::from_raw_parts(buf, n as usize));
        *done = n;
    }
    0
}

pub struct Editor {
    pub hwnd: HWND,
}

impl Editor {
    pub fn new(parent: HWND, rtf: &str) -> Option<Editor> {
        // SAFETY: la bibliothèque reste chargée ; la classe qu'elle inscrit sert à la fenêtre enfant créée ici.
        let hwnd = unsafe {
            LoadLibraryW(wide("Msftedit.dll").as_ptr());
            CreateWindowExW(0, wide("RICHEDIT50W").as_ptr(), null(), WS_CHILD | WS_VSCROLL | ES_MULTILINE as u32 | ES_AUTOVSCROLL as u32 | ES_WANTRETURN as u32, 0, 0, 0, 0, parent, null_mut(), GetModuleHandleW(null()), null())
        };
        if hwnd.is_null() {
            return None;
        }
        let e = Editor { hwnd };
        send(hwnd, EM_EXLIMITTEXT, 0, 500_000);
        let mut data = rtf.as_bytes().to_vec();
        let mut stream = Stream { data: &mut data, at: 0 };
        let es = EditStream { cookie: &mut stream as *mut _ as usize, error: 0, callback: read_cb };
        if !rtf.is_empty() {
            send(hwnd, EM_STREAMIN, SF_RTF, &es as *const _ as LPARAM);
        }
        e.theme();
        send(hwnd, EM_SETEVENTMASK, 0, ENM_CHANGE as isize);
        // RichEdit s'inscrit comme cible de dépôt : un fichier lâché irait dans la note au lieu des pièces jointes
        // SAFETY: fenêtre créée ci-dessus ; sans inscription, l'appel échoue sans effet.
        unsafe { windows_sys::Win32::System::Ole::RevokeDragDrop(hwnd) };
        Some(e)
    }

    /// Fond, police et couleur du texte du thème courant. La couleur enregistrée dans la note est toujours remplacée.
    pub fn theme(&self) {
        send(self.hwnd, EM_SETBKGNDCOLOR, 0, style::card() as isize);
        // SAFETY: structure C de champs simples.
        let mut f: CharFormat = unsafe { std::mem::zeroed() };
        f.size = size_of::<CharFormat>() as u32;
        f.mask = CFM_COLOR | CFM_FACE | CFM_SIZE;
        f.color = design::texte();
        // en twips : 13 px logiques
        f.height = design::BODY.px * 1440 / 96;
        for (i, c) in style::sans_face().encode_utf16().take(31).enumerate() {
            f.face[i] = c;
        }
        send(self.hwnd, EM_SETCHARFORMAT, SCF_ALL, &f as *const _ as LPARAM);
        send(self.hwnd, EM_SETCHARFORMAT, SCF_DEFAULT, &f as *const _ as LPARAM);
    }

    /// `hidden` : la hauteur passée sous la rangée du haut, à ne pas dessiner.
    pub fn place(&self, r: RECT, hidden: i32) {
        let (w, h) = (r.right - r.left, r.bottom - r.top);
        // SAFETY: fenêtre enfant vivante ; la région passe à la fenêtre, qui la libère.
        unsafe {
            SetWindowPos(self.hwnd, null_mut(), r.left, r.top, w, h, SWP_NOZORDER | SWP_SHOWWINDOW | SWP_NOACTIVATE);
            let region = if hidden > 0 { CreateRectRgn(0, hidden.min(h), w, h) } else { null_mut() };
            SetWindowRgn(self.hwnd, region, 1);
        }
    }

    pub fn rtf(&self) -> String {
        let mut data = vec![];
        let mut stream = Stream { data: &mut data, at: 0 };
        let es = EditStream { cookie: &mut stream as *mut _ as usize, error: 0, callback: write_cb };
        send(self.hwnd, EM_STREAMOUT, SF_RTF, &es as *const _ as LPARAM);
        String::from_utf8_lossy(&data).trim_end_matches('\0').to_string()
    }

    pub fn text(&self) -> String {
        crate::app::window_text(self.hwnd)
    }

    /// Bascule la mise en forme sur la sélection (ou pour la suite de la saisie).
    pub fn format(&self, f: Format) {
        if f == Format::Bullets {
            // SAFETY: structure C de champs simples.
            let mut p: ParaFormat = unsafe { std::mem::zeroed() };
            p.size = size_of::<ParaFormat>() as u32;
            send(self.hwnd, EM_GETPARAFORMAT, 0, &mut p as *mut _ as LPARAM);
            let on = p.numbering != PFN_BULLET;
            p.mask = PFM_NUMBERING | PFM_OFFSET | PFM_NUMBERINGTAB;
            p.numbering = if on { PFN_BULLET } else { 0 };
            p.offset = if on { 300 } else { 0 };
            p.numbering_tab = 300;
            send(self.hwnd, EM_SETPARAFORMAT, 0, &p as *const _ as LPARAM);
        } else {
            let bit = match f {
                Format::Bold => CFM_BOLD,
                Format::Italic => CFM_ITALIC,
                Format::Underline => CFM_UNDERLINE,
                _ => CFM_STRIKEOUT,
            };
            // SAFETY: structure C de champs simples.
            let mut c: CharFormat = unsafe { std::mem::zeroed() };
            c.size = size_of::<CharFormat>() as u32;
            send(self.hwnd, EM_GETCHARFORMAT, SCF_SELECTION, &mut c as *mut _ as LPARAM);
            // les effets ont les mêmes bits que leurs masques
            c.effects = if c.effects & bit != 0 { 0 } else { bit };
            c.mask = bit;
            send(self.hwnd, EM_SETCHARFORMAT, SCF_SELECTION, &c as *const _ as LPARAM);
        }
        // SAFETY: fenêtre enfant vivante.
        unsafe { SetFocus(self.hwnd) };
    }

    /// Collage en texte seul : ni couleurs, ni polices, ni images venues d'ailleurs.
    pub fn paste_plain(&self) {
        send(self.hwnd, EM_PASTESPECIAL, 13 /* CF_UNICODETEXT */, 0);
    }
}

impl Drop for Editor {
    fn drop(&mut self) {
        // SAFETY: fenêtre enfant ; déjà détruite avec son parent, l'appel échoue sans effet.
        unsafe { DestroyWindow(self.hwnd) };
    }
}
