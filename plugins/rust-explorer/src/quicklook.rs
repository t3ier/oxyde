//! Aperçu rapide (barre d'espace) : une fenêtre flottante, arrondie, centrée sur celle de l'explorateur, qui montre le fichier
//! sélectionné sans l'ouvrir. Images par WIC (le moteur de `oxyde_common::imgview`, celui de la visionneuse Oxyde Photos), texte
//! brut, et PDF / Office / etc. par le gestionnaire d'aperçu du shell (`IPreviewHandler`) s'il en est un d'inscrit.
//!
//! La fenêtre ne prend jamais le focus : la liste de l'explorateur le garde, donc ← → ↑ ↓ changent la sélection comme d'habitude et un
//! minuteur (150 ms) met l'aperçu à jour. Espace ou Échap la ferme (crochets dans `main.rs`), Entrée ouvre le fichier (et ferme).
#![allow(unsafe_op_in_unsafe_fn)]
use oxyde_common::design::gab::*;
use oxyde_common::{design, design::icon as ic, imgview, style};
use std::{cell::RefCell, mem::{size_of, zeroed}, path::{Path, PathBuf}, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Dwm::DwmSetWindowAttribute, Gdi::*},
    System::SystemInformation::GetTickCount64,
    UI::WindowsAndMessaging::*,
};

const CLASS: &str = "OxydeQuickLook";
const WM_LOADED: u32 = WM_APP + 41;
const TEXT_MAX: usize = 96 * 1024;

use oxyde_common::wstr::wide as w;

enum Content {
    Loading,
    Image(imgview::Image),
    Text { lines: Vec<String>, cut: bool },
    /// Le gestionnaire d'aperçu du shell héberge un contrôle enfant : PDF, Office, etc.
    Handler(handler::Hosted),
    /// Rien à montrer (dossier, exécutable, format inconnu) : le nom, le type et la taille.
    Card,
    Error(String),
}

struct Ql {
    hwnd: HWND,
    owner: HWND,
    path: PathBuf,
    gen_: u32,
    frame: usize,
    alpha: bool,
    content: Content,
    kind: String,
    facts: String,
    last_poll_sel: Option<PathBuf>,
    opened_at: u64,
    dir: PathBuf,         // the folder it was opened in: leaving it closes the preview
    nothing_since: u64,   // since when no row is selected (0: one is)
}

thread_local! { static QL: RefCell<Option<Ql>> = const { RefCell::new(None) }; }

fn with<R>(f: impl FnOnce(&mut Ql) -> R) -> Option<R> {
    QL.with(|q| q.try_borrow_mut().ok().and_then(|mut q| q.as_mut().map(f)))
}

pub fn is_open() -> bool {
    QL.with(|q| q.try_borrow().map(|q| q.is_some()).unwrap_or(true))
}

/// Espace : ouvre l'aperçu de `path`, ou le ferme s'il est déjà ouvert.
pub fn toggle(owner: HWND, path: &Path) {
    if is_open() {
        // the key repeating (or a second event of the same press) must not close what it has just opened
        if with(|q| unsafe { GetTickCount64() }.saturating_sub(q.opened_at) < 400).unwrap_or(false) {
            return;
        }
        close();
    } else {
        open(owner, path);
    }
}

pub fn close() {
    let q = QL.with(|q| q.borrow_mut().take());
    if let Some(mut q) = q {
        if let Content::Handler(h) = std::mem::replace(&mut q.content, Content::Card) {
            h.unload();
        }
        unsafe { DestroyWindow(q.hwnd) };
    }
}

/// The big glyph of the card (file, folder, error): twice the largest icon size.
const BIG_GLYPH: i32 = design::ICON_L * 2;
/// Title row: the charter's title bar height; the close button has the window buttons' width.
const HEAD_H: i32 = design::H_APPBAR;
const CLOSE_W: i32 = design::W_WINDOW_BTN;

fn fonts() -> (isize, isize, isize, isize, isize) {
    use crate::ui::{gfont, tfont};
    (tfont(design::BODY), tfont(design::BODY_STRONG), tfont(design::CAPTION), gfont(design::ICON_S), gfont(BIG_GLYPH))
}

fn open(owner: HWND, path: &Path) {
    imgview::gdip_start();
    unsafe {
        let hi = oxyde_common::win::Class::new(CLASS, Some(proc)).style(CS_DROPSHADOW).register();
        let cls = w(CLASS);
        let mut or: RECT = zeroed();
        GetWindowRect(owner, &mut or);
        let (ow, oh) = (or.right - or.left, or.bottom - or.top);
        let (ww, wh) = ((ow * 62 / 100).clamp(crate::ui::sc(G520), crate::ui::sc(G1100)).min(ow), (oh * 72 / 100).clamp(crate::ui::sc(G400), crate::ui::sc(G820)).min(oh));
        let (x, y) = (or.left + (ow - ww) / 2, or.top + (oh - wh) / 2);
        let hwnd = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, cls.as_ptr(), w("Aperçu").as_ptr(), WS_POPUP | WS_CLIPCHILDREN, x, y, ww, wh, owner, null_mut(), hi, null());
        if hwnd.is_null() {
            return;
        }
        let set = |a: u32, v: i32| DwmSetWindowAttribute(hwnd, a, &v as *const i32 as *const _, 4);
        set(20, (!style::style().light()) as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE
        set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
        set(34, design::bord() as i32); // DWMWA_BORDER_COLOR
        QL.with(|q| {
            *q.borrow_mut() = Some(Ql { hwnd, owner, path: PathBuf::new(), gen_: 0, frame: 0, alpha: false, content: Content::Card, kind: String::new(), facts: String::new(), last_poll_sel: Some(path.to_path_buf()), opened_at: GetTickCount64(), dir: crate::cur_dir(), nothing_since: 0 })
        });
        show(path);
        ShowWindow(hwnd, SW_SHOWNOACTIVATE);
        SetTimer(hwnd, 1, 150, None);
    }
}

/// Le type d'un fichier en français, d'après son extension (ce que dit le shell : « Image JPEG »…).
fn type_name(p: &Path) -> String {
    use windows_sys::Win32::{Storage::FileSystem::{FILE_ATTRIBUTE_DIRECTORY, FILE_ATTRIBUTE_NORMAL}, UI::Shell::*};
    unsafe {
        let mut fi: SHFILEINFOW = zeroed();
        let wp = w(&p.to_string_lossy());
        let attr = if p.is_dir() { FILE_ATTRIBUTE_DIRECTORY } else { FILE_ATTRIBUTE_NORMAL };
        SHGetFileInfoW(wp.as_ptr(), attr, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES);
        let n = fi.szTypeName.iter().position(|&c| c == 0).unwrap_or(0);
        String::from_utf16_lossy(&fi.szTypeName[..n])
    }
}

/// Un fichier resté sur le serveur (OneDrive, Nextcloud...) : lire son contenu le télécharge, et l'aperçu qui suit les flèches
/// figeait la fenêtre le temps de chaque téléchargement. Il n'est montré que par sa fiche.
pub(crate) fn online_only(attr: u32) -> bool {
    crate::ui::sync_state(attr) == crate::ui::Sync::Online
}

/// Charge l'aperçu de `p` (le fond, si c'est lent, est fait à part).
fn show(p: &Path) {
    let Some((hwnd, gen_)) = with(|q| {
        if let Content::Handler(h) = std::mem::replace(&mut q.content, Content::Loading) {
            h.unload();
        }
        q.gen_ += 1;
        q.path = p.to_path_buf();
        q.frame = 0;
        q.last_poll_sel = Some(p.to_path_buf());
        (q.hwnd, q.gen_)
    }) else {
        return;
    };
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| p.to_string_lossy().into_owned());
    unsafe { SetWindowTextW(hwnd, w(&name).as_ptr()) };
    let meta = std::fs::metadata(p).ok();
    let kind = type_name(p);
    let mut facts = vec![kind.clone()];
    if let Some(m) = meta.as_ref().filter(|m| m.is_file()) {
        facts.push(oxyde_common::fmt::size_fr(m.len()));
    }
    if let Some(d) = imgview::modified_text(p) {
        facts.push(d);
    }
    with(|q| {
        q.kind = kind;
        q.facts = facts.join("  ·  ");
    });
    use std::os::windows::fs::MetadataExt;
    if meta.as_ref().is_some_and(|m| m.is_dir()) {
        // un dossier du nuage ou du réseau n'est pas compté : le lister attend le serveur, ici sur le thread d'interface
        let n = (!crate::skip_sizes(p)).then(|| std::fs::read_dir(p).map(|r| r.take(10_000).count()).unwrap_or(0));
        with(|q| {
            q.content = Content::Card;
            q.facts = n.map_or("Dossier".into(), |n| format!("Dossier  ·  {n} élément{}", if n > 1 { "s" } else { "" }));
        });
    } else if meta.as_ref().is_some_and(|m| online_only(m.file_attributes())) {
        with(|q| {
            q.content = Content::Card;
            q.facts = format!("{}  ·  En ligne, non téléchargé", q.facts);
        });
    } else if imgview::is_image(p) {
        let (path, h) = (p.to_path_buf(), hwnd as isize);
        let _ = oxyde_common::guard::spawn("rx", "quicklook#1", move || {
            let r = imgview::decode(&path, 2400, true);
            oxyde_common::ui_post::post_lp(h as HWND, WM_LOADED, (gen_, r));
        });
    } else if imgview::is_text(p) {
        with(|q| {
            q.content = match imgview::read_text(&q.path, TEXT_MAX) {
                Ok((t, cut)) => Content::Text { lines: t.lines().take(400).map(|l| l.replace('\t', "    ")).collect(), cut },
                Err(e) => Content::Error(e),
            }
        });
    } else {
        // PDF, Office...: le gestionnaire d'aperçu du shell, s'il y en a un
        let area = with(|q| body_rect(q)).unwrap_or(RECT { left: 0, top: 0, right: 0, bottom: 0 });
        let hosted = handler::host(p, hwnd, area);
        with(|q| q.content = hosted.map_or(Content::Card, Content::Handler));
    }
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

fn body_rect(q: &Ql) -> RECT {
    let mut r: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(q.hwnd, &mut r) };
    let head = crate::ui::sc(HEAD_H);
    RECT { left: r.left + 1, top: r.top + head + 1, right: r.right - 1, bottom: r.bottom - 1 }
}

/// Appelé par le minuteur : l'aperçu suit la sélection de l'explorateur. Il ne se ferme que sur un geste : Espace ou Échap (crochets de
/// `main.rs`), un clic dans le vide de la liste (plus de sélection après un clic), un autre dossier, ou quand on quitte l'application.
/// Un rechargement de la liste (le système touche la photo qu'on ouvre) retire la sélection un instant : cela ne ferme rien.
fn poll() {
    let Some((owner, since, dir)) = with(|q| (q.owner, q.opened_at, q.dir.clone())) else { return };
    let now = unsafe { GetTickCount64() };
    unsafe {
        use windows_sys::Win32::{System::Threading::GetCurrentProcessId, UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON}};
        let fg = GetForegroundWindow();
        let mut pid = 0;
        if !fg.is_null() { GetWindowThreadProcessId(fg, &mut pid); }
        let away = !fg.is_null() && pid != GetCurrentProcessId() && !crate::places::preview() && now.saturating_sub(since) > 600;
        if IsIconic(owner) != 0 || IsWindowVisible(owner) == 0 || away || crate::cur_dir() != dir {
            return close();
        }
        let (_, _, sel) = crate::selected();
        let cur = with(|q| q.last_poll_sel.clone()).flatten();
        match sel.into_iter().next() {
            Some(p) => {
                with(|q| q.nothing_since = 0);
                if Some(&p) != cur.as_ref() { show(&p); }
            }
            None => {
                let (from, clicked) = with(|q| { if q.nothing_since == 0 { q.nothing_since = now; } (q.nothing_since, GetAsyncKeyState(VK_LBUTTON as i32) as u16 & 1 != 0) }).unwrap_or((now, false));
                // a click on the empty part of the list empties the selection; a reload gives it back within a moment
                // le fichier montré n'existe plus et rien ne l'a remplacé dans la sélection (dernier fichier supprimé) : rien à attendre
                let gone = cur.as_ref().is_some_and(|p| !crate::skip_sizes(p) && !p.exists());
                if gone || now.saturating_sub(since) > 600 && (clicked || now.saturating_sub(from) > 1200) { close(); }
            }
        }
    }
}


unsafe fn fill(dc: HDC, r: &RECT, c: u32) {
    let b = CreateSolidBrush(c);
    FillRect(dc, r, b);
    DeleteObject(b as _);
}

unsafe fn text(dc: HDC, s: &str, r: &RECT, font: isize, color: u32, flags: u32) {
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    SetBkMode(dc, TRANSPARENT as i32);
    let mut rr = *r;
    let t = w(s);
    DrawTextW(dc, t.as_ptr(), -1, &mut rr, flags | DT_NOPREFIX | DT_END_ELLIPSIS);
    SelectObject(dc, old);
}

fn paint(h: HWND, wdc: HDC) {
    with(|q| unsafe {
        let mut r: RECT = zeroed();
        GetClientRect(h, &mut r);
        let (cw, ch) = (r.right, r.bottom);
        let dc = CreateCompatibleDC(wdc);
        let bmp = CreateCompatibleBitmap(wdc, cw, ch);
        let old = SelectObject(dc, bmp as _);
        let (body, strong, caption, icon, big) = fonts();
        let sc = crate::ui::sc;
        let pal = style::pal();
        fill(dc, &r, pal.bg);
        // titre : le nom du fichier ; à droite, type, taille et date ; filet dessous
        let name = q.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (head, close_w) = (sc(HEAD_H), sc(CLOSE_W));
        let kind_glyph = if q.path.is_dir() { ic::FOLDER } else if imgview::is_image(&q.path) { ic::PICTURE } else if imgview::is_text(&q.path) { ic::PAGE } else { ic::FILE };
        text(dc, kind_glyph, &RECT { left: sc(design::ESP_16), top: 0, right: sc(design::ESP_16 + design::ICON_S), bottom: head }, icon, design::atone(), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        let facts_w = (cw * 55 / 100).min(sc(G520));
        text(dc, &name, &RECT { left: sc(design::ESP_16 + design::ICON_S + design::ESP_12), top: 0, right: cw - close_w - facts_w - sc(design::ESP_12), bottom: head }, strong, design::texte(), DT_LEFT | DT_VCENTER | DT_SINGLELINE);
        text(dc, &q.facts, &RECT { left: cw - close_w - facts_w, top: 0, right: cw - close_w, bottom: head }, caption, design::atone(), DT_RIGHT | DT_VCENTER | DT_SINGLELINE);
        text(dc, ic::CLOSE, &RECT { left: cw - close_w, top: 0, right: cw, bottom: head }, icon, design::texte_2(), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
        fill(dc, &RECT { left: 0, top: head, right: cw, bottom: head + 1 }, design::divider());
        let body_r = RECT { left: 0, top: head + 1, right: cw, bottom: ch };
        match &q.content {
            Content::Loading => text(dc, "Chargement...", &body_r, body, design::atone(), DT_CENTER | DT_VCENTER | DT_SINGLELINE),
            Content::Image(img) => {
                let m = sc(design::ESP_16);
                let (aw, ah) = ((body_r.right - body_r.left - 2 * m) as f32, (body_r.bottom - body_r.top - 2 * m) as f32);
                // ajusté à la fenêtre, jamais agrandi au-delà de 100 % de l'original
                let z = (aw / img.w as f32).min(ah / img.h as f32).min((img.src_w as f32 / img.w.max(1) as f32).max(1.0)).max(0.01);
                let (cx, cy) = (cw as f32 / 2.0, (body_r.top + body_r.bottom) as f32 / 2.0);
                if q.alpha {
                    let (hw, hh) = (img.w as f32 * z / 2.0, img.h as f32 * z / 2.0);
                    let area = RECT { left: (cx - hw) as i32, top: (cy - hh) as i32, right: (cx + hw) as i32, bottom: (cy + hh) as i32 };
                    fill(dc, &area, design::blend(pal.bg, design::texte(), 0.06));
                }
                img.paint(dc, q.frame, cx, cy, z, 0, z < 2.0);
            }
            Content::Text { lines, cut } => {
                let mono = crate::ui::font(design::CAPTION.px, 400, design::mono_face());
                let lh = sc(design::CAPTION.px * G3 / G2);
                let (mut y, left) = (body_r.top + sc(design::ESP_14), sc(design::ESP_16));
                let max_y = body_r.bottom - sc(design::ESP_10);
                for (i, l) in lines.iter().enumerate() {
                    if y + lh > max_y {
                        break;
                    }
                    text(dc, l, &RECT { left, top: y, right: cw - sc(design::ESP_16), bottom: y + lh }, mono, design::texte(), DT_LEFT | DT_SINGLELINE);
                    y += lh;
                    let _ = i;
                }
                if *cut && y + lh <= max_y {
                    text(dc, "(aperçu tronqué)", &RECT { left, top: y, right: cw - sc(design::ESP_16), bottom: y + lh }, caption, design::atone(), DT_LEFT | DT_SINGLELINE);
                }
                DeleteObject(mono as _);
            }
            Content::Handler(_) => {} // le contrôle enfant du shell dessine
            Content::Card | Content::Error(_) => {
                let mid = (body_r.top + body_r.bottom) / 2;
                let (glyph, color) = match &q.content {
                    Content::Error(_) => (ic::WARNING, design::alerte()),
                    _ if q.path.is_dir() => (ic::FOLDER, design::atone()),
                    _ => (ic::FILE, design::atone()),
                };
                let (title_top, facts_bottom) = (mid - sc(design::H_ROW_S), mid + sc(design::ESP_20));
                let hint_top = facts_bottom + sc(design::ESP_12);
                text(dc, glyph, &RECT { left: 0, top: title_top - sc(design::ESP_12 + BIG_GLYPH + design::ESP_20), right: cw, bottom: title_top - sc(design::ESP_12) }, big, color, DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                let line = match &q.content {
                    Content::Error(e) => e.clone(),
                    _ => name.clone(),
                };
                text(dc, &line, &RECT { left: sc(design::ESP_28), top: title_top, right: cw - sc(design::ESP_28), bottom: mid }, strong, design::texte(), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                text(dc, &q.facts, &RECT { left: sc(design::ESP_28), top: mid, right: cw - sc(design::ESP_28), bottom: facts_bottom }, caption, design::atone(), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                if !matches!(q.content, Content::Error(_)) {
                    text(dc, "Entrée pour ouvrir", &RECT { left: sc(design::ESP_28), top: hint_top, right: cw - sc(design::ESP_28), bottom: hint_top + sc(design::ESP_20) }, caption, design::atone(), DT_CENTER | DT_VCENTER | DT_SINGLELINE);
                }
            }
        }
        BitBlt(wdc, 0, 0, cw, ch, dc, 0, 0, SRCCOPY);
        SelectObject(dc, old);
        DeleteObject(bmp as _);
        DeleteDC(dc);
        for f in [body, strong, caption, icon, big] {
            DeleteObject(f as _);
        }
    });
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let dc = BeginPaint(h, &mut ps);
            paint(h, dc);
            EndPaint(h, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        WM_LBUTTONDOWN => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut r: RECT = zeroed();
            GetClientRect(h, &mut r);
            if x > r.right - crate::ui::sc(CLOSE_W) && y < crate::ui::sc(HEAD_H) {
                PostMessageW(h, WM_APP + 42, 0, 0); // fermer après le retour de ce message
            }
            0
        }
        x if x == WM_APP + 42 => {
            close();
            0
        }
        WM_TIMER => {
            if wp == 1 {
                poll();
            } else if wp == 2 {
                let next = with(|q| {
                    let n = if let Content::Image(i) = &q.content { i.frames.len() } else { 0 };
                    q.frame = (q.frame + 1) % n.max(1);
                    if let Content::Image(i) = &q.content { i.frames[q.frame].delay_ms } else { 100 }
                });
                if let Some(d) = next {
                    SetTimer(h, 2, d.max(20), None);
                    InvalidateRect(h, null(), 0);
                }
            }
            0
        }
        WM_LOADED => {
            let (gen_, r) = oxyde_common::ui_post::take::<(u32, Result<imgview::Image, String>)>(lp as usize);
            let anim = with(|q| {
                if q.gen_ != gen_ {
                    return None;
                }
                match r {
                    Ok(img) => {
                        q.alpha = img.frames[0].px.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
                        q.facts = format!("{}  ·  {} × {} px", q.facts, img.src_w, img.src_h);
                        let d = (img.frames.len() > 1).then(|| img.frames[0].delay_ms);
                        q.content = Content::Image(img);
                        Some(d)
                    }
                    Err(e) => {
                        q.content = Content::Error(e);
                        Some(None)
                    }
                }
            })
            .flatten();
            KillTimer(h, 2);
            if let Some(Some(d)) = anim {
                SetTimer(h, 2, d, None);
            }
            InvalidateRect(h, null(), 0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Hébergement d'un `IPreviewHandler` du shell (PDF, Office, etc.).
pub fn warm() { std::thread::spawn(handler::warm); }

mod handler {
    use super::*;
    use windows::{
        Win32::{
            Foundation::{HWND as WHWND, RECT as WRECT},
            System::Com::{CLSCTX_INPROC_SERVER, CLSCTX_LOCAL_SERVER, CoCreateInstance, IStream},
            UI::Shell::{ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_SHELLEXTENSION, AssocQueryStringW, IInitializeWithItem, IPreviewHandler, IShellItem, PropertiesSystem::{IInitializeWithFile, IInitializeWithStream}, SHCreateItemFromParsingName, SHCreateStreamOnFileEx},
        },
        core::{GUID, Interface, PCWSTR, PWSTR},
    };

    pub struct Hosted(IPreviewHandler);

    impl Hosted {
        pub fn unload(self) {
            unsafe {
                let _ = self.0.Unload();
            }
        }
    }

    /// Le CLSID du gestionnaire d'aperçu inscrit pour l'extension de `p` (le shell suit lui-même le ProgID).
    fn clsid(p: &Path) -> Option<GUID> {
        let ext = format!(".{}", p.extension()?.to_string_lossy());
        let mut buf = [0u16; 64];
        let mut n = buf.len() as u32;
        unsafe {
            AssocQueryStringW(ASSOCF_INIT_IGNOREUNKNOWN, ASSOCSTR_SHELLEXTENSION, PCWSTR(w(&ext).as_ptr()), PCWSTR(w("{8895b1c6-b41f-4c1c-a562-0d564250836f}").as_ptr()), Some(PWSTR(buf.as_mut_ptr())), &mut n).ok().ok()?;
        }
        let s = String::from_utf16_lossy(&buf[..buf.iter().position(|&c| c == 0).unwrap_or(0)]);
        GUID::try_from(s.trim_matches(['{', '}'])).ok()
    }

    /// Loads the preview handlers of the heavy formats ahead (the PDF one starts a browser engine: seconds on a cold start), so the
    /// first space bar on a PDF does not wait for them. Run on a thread of its own, in an apartment.
    pub fn warm() {
        use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
        unsafe {
            let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
            for ext in ["warm.pdf", "warm.docx"] {
                if let Some(id) = clsid(Path::new(ext)) {
                    let _: windows::core::Result<windows::core::IUnknown> = CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER);
                }
            }
            CoUninitialize();
        }
    }

    pub fn host(p: &Path, parent: HWND, area: RECT) -> Option<Hosted> {
        let id = clsid(p)?;
        unsafe {
            let obj: windows::core::IUnknown = CoCreateInstance(&id, None, CLSCTX_LOCAL_SERVER | CLSCTX_INPROC_SERVER).ok()?;
            let path = PCWSTR(w(&p.to_string_lossy()).as_ptr());
            let wp = w(&p.to_string_lossy());
            let inited = if let Ok(i) = obj.cast::<IInitializeWithFile>() {
                i.Initialize(PCWSTR(wp.as_ptr()), 0).is_ok()
            } else if let Ok(i) = obj.cast::<IInitializeWithStream>() {
                let s: windows::core::Result<IStream> = SHCreateStreamOnFileEx(PCWSTR(wp.as_ptr()), 0, 0, false, None);
                s.ok().is_some_and(|s| i.Initialize(&s, 0).is_ok())
            } else if let Ok(i) = obj.cast::<IInitializeWithItem>() {
                let it: windows::core::Result<IShellItem> = SHCreateItemFromParsingName(PCWSTR(wp.as_ptr()), None);
                it.ok().is_some_and(|it| i.Initialize(&it, 0).is_ok())
            } else {
                false
            };
            let _ = path;
            if !inited {
                return None;
            }
            let ph: IPreviewHandler = obj.cast().ok()?;
            let r = WRECT { left: area.left, top: area.top, right: area.right, bottom: area.bottom };
            ph.SetWindow(WHWND(parent), &r).ok()?;
            if ph.DoPreview().is_err() {
                let _ = ph.Unload();
                return None;
            }
            Some(Hosted(ph))
        }
    }
}
