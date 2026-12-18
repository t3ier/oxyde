//! La sélection de zone : l'écran est figé sous un voile, on trace un rectangle (le contenu reste net), puis une barre propose les
//! outils d'édition (edit.rs) et Copier, Enregistrer, Fermer. Échap annule ; Entrée copie ; Ctrl+S enregistre ; Ctrl+Z défait ;
//! Suppr retire la forme choisie ; un double clic dans la zone la copie.
use crate::edit::{self, Ctx, Kind, Shape, Tool, TOOLS};
use crate::{shot, w};
use oxyde_common::design as dz;
use std::{cell::RefCell, ptr::{null, null_mut}};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{Gdi::*, GdiPlus::*},
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

#[derive(Clone, Copy, PartialEq)]
enum St {
    Idle,
    Drag,
    Done,
}

#[derive(Clone, Copy, PartialEq)]
enum Id {
    Select,
    Tool(Tool),
    Undo,
    Redo,
    Del, // la touche Suppr seulement : pas de bouton
    Copy,
    Save,
    Close,
    Color(usize),
    WMinus,
    WPlus,
    Fill,
}

const WIDTHS: [i32; 6] = [2, 3, 4, 6, 8, 12];
/// Les tailles du texte (px logiques) ; la police est celle d'Oxyde.
const SIZES: [i32; 8] = [12, 14, 16, 20, 24, 32, 48, 64];

struct Ov {
    host: HWND,
    scr: shot::Screen,
    dim: HDC,
    dim_bmp: HBITMAP,
    back: HDC,
    back_bmp: HBITMAP,
    sel: RECT,
    anchor: POINT,
    st: St,
    hot: Option<Id>,
    s: f32,
    f_txt: HFONT,
    f_ico: HFONT,
    shapes: Vec<Shape>,
    cur: Option<Shape>,
    tool: Option<Tool>,
    chosen: Option<usize>,
    palette: [u32; 5],
    color: usize,
    width: i32,
    fill: bool,
    size: i32,
    redo: Vec<Shape>,
    /// Le dernier point d'un déplacement de forme en cours.
    moving: Option<POINT>,
    text: Option<(POINT, String)>,
}

impl Drop for Ov {
    fn drop(&mut self) {
        unsafe {
            for d in [self.dim, self.back] { DeleteDC(d); }
            for o in [self.dim_bmp, self.back_bmp, self.f_txt, self.f_ico] { DeleteObject(o); }
        }
    }
}

thread_local! { static OV: RefCell<Option<Ov>> = const { RefCell::new(None) }; }

pub fn active() -> bool {
    OV.with(|o| o.try_borrow().map_or(true, |o| o.is_some()))
}

fn px(s: f32, v: i32) -> i32 {
    (v as f32 * s).round() as i32
}

mod icons;
use icons::{dirty_rect, dirty_rect_raw};

unsafe fn font(face: &str, size: i32, weight: i32) -> HFONT {
    font_q(face, size, weight, 4)
}

/// `quality` 5 : ClearType (texte net sur le fond opaque de la barre) ; 4 : niveaux de gris (icônes, sans franges de couleur).
unsafe fn font_q(face: &str, size: i32, weight: i32, quality: u32) -> HFONT {
    let f = w(face);
    CreateFontW(-size, 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, quality, 0, f.as_ptr())
}

/// Fige l'écran et ouvre la sélection ; avec `preset` (écran entier, fenêtre active) la zone est déjà choisie et seule l'édition reste.
pub unsafe fn start(host: HWND, preset: Option<shot::Target>) {
    shot::gdip();
    let preview = std::env::var_os("OXYDE_PREVIEW").is_some();
    let scr = if preview { shot::grab_demo() } else { shot::grab() };
    let first = match &preset {
        Some(t) => match shot::target_rect(&scr, t) {
            Some(r) => Some(r),
            None => return crate::balloon(host, "Aucune fenêtre à capturer."),
        },
        None => None,
    };
    let hdc = GetDC(null_mut());
    let mk = |bmp_from: bool| {
        let dc = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, scr.w, scr.h);
        SelectObject(dc, bmp);
        if bmp_from { BitBlt(dc, 0, 0, scr.w, scr.h, scr.dc, 0, 0, SRCCOPY); }
        (dc, bmp)
    };
    let (dim, dim_bmp) = mk(true);
    let (back, back_bmp) = mk(false);
    let v = CreateCompatibleDC(hdc);
    let vb = CreateCompatibleBitmap(hdc, 1, 1);
    let old = SelectObject(v, vb);
    SetPixel(v, 0, 0, dz::voile());
    let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: dz::voile_alpha(), AlphaFormat: 0 };
    AlphaBlend(dim, 0, 0, scr.w, scr.h, v, 0, 0, 1, 1, bf);
    SelectObject(v, old);
    DeleteObject(vb);
    DeleteDC(v);
    ReleaseDC(null_mut(), hdc);
    let s = oxyde_common::dpi::system_scale();
    let (x, y, ww, hh) = (scr.x, scr.y, scr.w, scr.h);
    let sel = first.or(preview.then_some(RECT { left: 130, top: 150, right: 640, bottom: 400 }));
    let mut ov = Ov {
        host, scr, dim, dim_bmp, back, back_bmp,
        sel: sel.unwrap_or(RECT { left: 0, top: 0, right: 0, bottom: 0 }),
        anchor: POINT { x: 0, y: 0 },
        st: if sel.is_some() { St::Done } else { St::Idle },
        hot: None,
        s,
        f_txt: font_q(oxyde_common::style::sans_face(), px(s, dz::CAPTION.px), dz::CAPTION.weight, 5),
        f_ico: font(oxyde_common::style::icon_face(), px(s, dz::ESP_16), 400),
        shapes: vec![],
        cur: None,
        tool: None,
        chosen: None,
        palette: [dz::erreur(), dz::alerte(), dz::succes(), dz::info(), dz::anthracite()],
        color: 0,
        width: WIDTHS[2],
        fill: false,
        size: SIZES[2],
        redo: vec![],
        moving: None,
        text: None,
    };
    if preview {
        demo(&mut ov);
    }
    OV.with(|o| *o.borrow_mut() = Some(ov));

    let inst = oxyde_common::win::Class::new("OxydeCaptureOverlay", Some(proc)).cursor(IDC_CROSS).register();
    let class = w("OxydeCaptureOverlay");
    let h = CreateWindowExW(if preview { WS_EX_TOOLWINDOW } else { WS_EX_TOPMOST | WS_EX_TOOLWINDOW }, class.as_ptr(), null(), WS_POPUP, x, y, ww, hh, null_mut(), null_mut(), inst, null());
    if h.is_null() { OV.with(|o| *o.borrow_mut() = None); return; } // sinon `active()` refuserait toute capture suivante
    ShowWindow(h, SW_SHOW);
    if preview { return; }
    // Windows ne donne le premier plan qu'à qui vient de recevoir une touche : une touche Alt à vide suffit
    keybd_event(VK_MENU as u8, 0, 0, 0);
    keybd_event(VK_MENU as u8, 0, KEYEVENTF_KEYUP, 0);
    SetForegroundWindow(h);
    SetFocus(h);
}

/// L'aperçu : quelques annotations de chaque sorte, l'outil carré choisi.
fn demo(o: &mut Ov) {
    let p = |x: i32, y: i32| POINT { x, y };
    let col = o.palette;
    let mk = |kind: Kind, c: usize, width: i32, fill: bool| Shape { kind, color: col[c], width, fill, size: SIZES[3] };
    o.shapes = vec![
        mk(Kind::Rect(RECT { left: 160, top: 180, right: 330, bottom: 260 }), 0, 4, false),
        mk(Kind::Ellipse(RECT { left: 360, top: 190, right: 450, bottom: 250 }), 3, 4, true),
        mk(Kind::Arrow(p(560, 340), p(470, 270)), 0, 4, false),
        mk(Kind::Line(p(160, 300), p(330, 330)), 2, 6, false),
        mk(Kind::Blur(RECT { left: 170, top: 340, right: 300, bottom: 380 }), 0, 4, false),
        mk(Kind::Highlight(RECT { left: 335, top: 286, right: 440, bottom: 314 }), 1, 4, false),
        mk(Kind::Step(p(150, 175)), 0, 4, false),
        mk(Kind::Step(p(470, 185)), 0, 4, false),
        mk(Kind::Text(p(340, 290), "À vérifier".into()), 1, 4, false),
    ];
    o.tool = Some(Tool::Rect);
}

fn norm(a: POINT, b: POINT, w: i32, h: i32) -> RECT {
    RECT { left: a.x.min(b.x).clamp(0, w), top: a.y.min(b.y).clamp(0, h), right: a.x.max(b.x).clamp(0, w), bottom: a.y.max(b.y).clamp(0, h) }
}

unsafe fn text_w(dc: HDC, f: HFONT, t: &str) -> i32 {
    let old = SelectObject(dc, f);
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    let t = w(t);
    DrawTextW(dc, t.as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE);
    SelectObject(dc, old);
    r.right
}

/// Ce que les boutons affichent pour la forme choisie, sinon pour l'outil en cours.
fn current_tool(o: &Ov) -> Option<Tool> {
    o.chosen.and_then(|i| o.shapes.get(i)).map(Shape::tool).or(o.tool)
}

/// Les boutons des deux barres avec leur rectangle : la barre principale (outils, défaire, Copier, Enregistrer, Fermer ; la touche Suppr efface la forme choisie),
/// et sous elle les réglages de l'outil (couleur, épaisseur, fond).
unsafe fn layout(o: &Ov) -> (Option<RECT>, Vec<(Id, RECT)>, Option<RECT>) {
    let s = o.s;
    let (pad, gap, hh, m) = (px(s, dz::ESP_4), px(s, dz::ESP_2), px(s, dz::H_CONTROL), px(s, dz::ESP_8));
    let sep = px(s, dz::ESP_8);
    let txt = |l: &str| px(s, dz::ESP_12) + px(s, dz::ESP_16) + px(s, dz::ESP_6) + text_w(o.back, o.f_txt, l) + px(s, dz::ESP_12);
    let mut main: Vec<(Id, i32)> = vec![(Id::Select, hh)];
    main.extend(TOOLS.iter().map(|t| (Id::Tool(*t), hh)));
    main.push((Id::Undo, hh));
    main.push((Id::Redo, hh));
    for (id, l) in [(Id::Copy, "Copier"), (Id::Save, "Enregistrer"), (Id::Close, "Fermer")] {
        main.push((id, txt(l)));
    }
    let seps = [TOOLS.len() + 1, TOOLS.len() + 3]; // un trait avant « défaire » et avant « Copier »
    let tw = main.iter().map(|m| m.1).sum::<i32>() + gap * (main.len() as i32 - 1) + sep * 2 + pad * 2;
    let th = hh + pad * 2;
    let x = (o.sel.right - tw).clamp(m, (o.scr.w - tw - m).max(m));
    let below = o.sel.bottom + m + th <= o.scr.h - m;
    let y = if below { o.sel.bottom + m } else if o.sel.top - m - th >= m { o.sel.top - m - th } else { (o.sel.bottom - th - m).max(m) };
    let bar = RECT { left: x, top: y, right: x + tw, bottom: y + th };
    let mut items = vec![];
    let mut cx = x + pad;
    for (i, (id, wd)) in main.iter().enumerate() {
        if seps.contains(&i) { cx += sep; }
        items.push((*id, RECT { left: cx, top: y + pad, right: cx + wd, bottom: y + pad + hh }));
        cx += wd + gap;
    }
    let Some(t) = current_tool(o) else { return (Some(bar), items, None) };
    let sw = px(s, dz::ESP_24);
    let mut opts: Vec<(Id, i32)> = vec![];
    if t.has_color() {
        for i in 0..o.palette.len() { opts.push((Id::Color(i), sw)); }
    }
    if t.has_width() || t == Tool::Text {
        opts.push((Id::WMinus, hh));
        opts.push((Id::WPlus, hh));
    }
    if t.has_fill() {
        opts.push((Id::Fill, hh));
    }
    if opts.is_empty() { return (Some(bar), items, None); }
    let label = if t.has_width() || t == Tool::Text { px(s, dz::ESP_8) * 6 } else { 0 }; // « 12 px » entre − et +
    let ow = opts.iter().map(|m| m.1).sum::<i32>() + gap * (opts.len() as i32 - 1) + label + pad * 2 + sep;
    let ox = (o.sel.right - ow).clamp(m, (o.scr.w - ow - m).max(m));
    let oy = if below { bar.bottom + m } else { (bar.top - m - th).max(m) };
    let obar = RECT { left: ox, top: oy, right: ox + ow, bottom: oy + th };
    let mut cx = ox + pad;
    for (id, wd) in opts {
        let r = if matches!(id, Id::Color(_)) { RECT { left: cx, top: oy + (th - wd) / 2, right: cx + wd, bottom: oy + (th + wd) / 2 } } else { RECT { left: cx, top: oy + pad, right: cx + wd, bottom: oy + pad + hh } };
        items.push((id, r));
        cx += wd + gap;
        if id == Id::WMinus { cx += label; }
        if matches!(id, Id::Color(i) if i + 1 == o.palette.len()) { cx += sep; }
    }
    (Some(bar), items, Some(obar))
}

mod draw;
use draw::*;
#[derive(Clone, Copy, PartialEq)]
enum Fin {
    Copy,
    Save,
    Close,
}

unsafe fn finish(h: HWND, act: Fin) {
    let ov = OV.with(|o| o.borrow_mut().take());
    ReleaseCapture();
    DestroyWindow(h);
    let Some(o) = ov else { return };
    let r = o.sel;
    if act == Fin::Close || r.right - r.left < 1 || r.bottom - r.top < 1 {
        return;
    }
    let bmp = render(&o);
    match act {
        Fin::Copy => {
            if let std::result::Result::Ok(mut l) = crate::LAST.lock() { *l = None; }
            let ok = shot::to_clipboard(o.host, bmp);
            crate::balloon(o.host, if ok { "Capture copiée dans le presse-papiers." } else { "La copie a échoué." });
        }
        _ => {
            // l'encodage PNG prend de 0,3 à 1 s en 4K : hors du fil du crochet clavier, qui ralentirait toutes les touches du système
            let (host, b) = (o.host as isize, bmp as isize);
            let spawned = oxyde_common::guard::spawn("rust-capture", "save#1", move || {
                let text = match shot::save_png(b as HBITMAP) {
                    Some(p) => {
                        if let std::result::Result::Ok(mut l) = crate::LAST.lock() { *l = Some(p.clone()); }
                        format!("Enregistrée : {} dans {}. Cliquez pour l'ouvrir.", p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default(), p.parent().map(|d| d.display().to_string()).unwrap_or_default())
                    }
                    None => "L'enregistrement a échoué.".to_string(),
                };
                DeleteObject(b as HBITMAP);
                oxyde_common::ui_post::post_lp(host as HWND, crate::WM_SAVED, text);
            });
            if spawned.is_err() {
                DeleteObject(bmp);
            }
        }
    }
}

fn pt(lp: LPARAM) -> POINT {
    POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 }
}

fn inside(r: RECT, p: POINT) -> bool {
    p.x >= r.left && p.x < r.right && p.y >= r.top && p.y < r.bottom
}

unsafe fn button_at(p: POINT) -> Option<Id> {
    OV.with(|c| {
        let c = c.borrow();
        let o = c.as_ref()?;
        if o.st != St::Done { return None; }
        layout(o).1.iter().find(|(_, r)| inside(*r, p)).map(|(id, _)| *id)
    })
}

unsafe fn over_bar(p: POINT) -> bool {
    OV.with(|c| {
        let c = c.borrow();
        let Some(o) = c.as_ref() else { return false };
        if o.st != St::Done { return false; }
        let (bar, _, obar) = layout(o);
        [bar, obar].into_iter().flatten().any(|r| inside(r, p))
    })
}

fn commit_text(o: &mut Ov) {
    if let Some((p, t)) = o.text.take()
        && !t.trim().is_empty() {
            o.shapes.push(Shape { kind: Kind::Text(p, t), color: o.palette[o.color], width: o.width, fill: false, size: o.size });
            o.redo.clear();
        }
}

/// Choisit une forme (ou aucune) et reprend ses réglages dans la barre : couleur, épaisseur, fond, taille.
fn choose(o: &mut Ov, i: Option<usize>) {
    o.chosen = i;
    if let Some(sh) = i.and_then(|i| o.shapes.get(i)) {
        if let Some(c) = o.palette.iter().position(|c| *c == sh.color) { o.color = c; }
        (o.width, o.fill, o.size) = (sh.width, sh.fill, sh.size);
    }
}

/// Un réglage change : la valeur par défaut, et la forme choisie si elle en a un.
fn apply(o: &mut Ov, f: impl Fn(&mut Shape)) {
    if let Some(sh) = o.chosen.and_then(|i| o.shapes.get_mut(i)) {
        f(sh);
    }
}

unsafe fn click_button(h: HWND, id: Id) {
    let mut close = None;
    OV.with(|c| {
        let mut c = c.borrow_mut();
        let Some(o) = c.as_mut() else { return };
        commit_text(o);
        match id {
            Id::Select => {
                o.tool = None;
            }
            Id::Tool(t) => {
                o.tool = Some(t);
                o.chosen = None;
            }
            Id::Undo => {
                if let Some(sh) = o.shapes.pop() { o.redo.push(sh); }
                o.chosen = None;
            }
            Id::Redo => {
                if let Some(sh) = o.redo.pop() { o.shapes.push(sh); }
                o.chosen = None;
            }
            Id::Del => {
                if let Some(i) = o.chosen.take().filter(|i| *i < o.shapes.len()) {
                    o.shapes.remove(i); // les étapes suivantes se renumérotent d'elles-mêmes
                }
            }
            Id::Color(i) => {
                o.color = i;
                let c = o.palette[i];
                apply(o, |s| s.color = c);
            }
            Id::WMinus | Id::WPlus => {
                let step = |list: &[i32], cur: i32| {
                    let at = list.iter().position(|w| *w >= cur).unwrap_or(list.len() - 1);
                    list[if id == Id::WPlus { (at + 1).min(list.len() - 1) } else { at.saturating_sub(1) }]
                };
                if current_tool(o) == Some(Tool::Text) {
                    o.size = step(&SIZES, o.size);
                    let v = o.size;
                    apply(o, |s| s.size = v);
                } else {
                    o.width = step(&WIDTHS, o.width);
                    let w_ = o.width;
                    apply(o, |s| s.width = w_);
                }
            }
            Id::Fill => {
                o.fill = !o.fill;
                let f = o.fill;
                apply(o, |s| s.fill = f);
            }
            Id::Copy => close = Some(Fin::Copy),
            Id::Save => close = Some(Fin::Save),
            Id::Close => close = Some(Fin::Close),
        }
    });
    match close {
        Some(a) => finish(h, a),
        None => {
            InvalidateRect(h, null(), 0);
        }
    }
}

unsafe extern "system" fn proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match m {
        WM_ERASEBKGND => 1,
        WM_PAINT => {
            paint(h);
            0
        }
        WM_SETCURSOR => {
            let mut p = POINT { x: 0, y: 0 };
            GetCursorPos(&mut p);
            ScreenToClient(h, &mut p);
            let arrow = over_bar(p) || OV.with(|c| c.borrow().as_ref().is_some_and(|o| o.st == St::Done && o.tool.is_none() && inside(o.sel, p)));
            SetCursor(LoadCursorW(null_mut(), if arrow { IDC_ARROW } else { IDC_CROSS }));
            1
        }
        WM_LBUTTONDOWN => {
            let p = pt(lp);
            if let Some(id) = button_at(p) {
                click_button(h, id);
                return 0;
            }
            if over_bar(p) { return 0; }
            let mut capture = false;
            OV.with(|c| {
                let mut c = c.borrow_mut();
                let Some(o) = c.as_mut() else { return };
                let ctx = Ctx { s: o.s };
                commit_text(o);
                if o.st == St::Done && inside(o.sel, p) {
                    let (color, width, fill, size) = (o.palette[o.color], o.width, o.fill, o.size);
                    let mk = |kind: Kind| Shape { kind, color, width, fill, size };
                    match o.tool {
                        Some(Tool::Text) => o.text = Some((p, String::new())),
                        Some(Tool::Step) => { o.shapes.push(mk(Kind::Step(p))); o.redo.clear(); }
                        Some(t) => {
                            o.cur = Some(mk(match t {
                                Tool::Arrow => Kind::Arrow(p, p),
                                Tool::Line => Kind::Line(p, p),
                                Tool::Rect => Kind::Rect(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }),
                                Tool::Ellipse => Kind::Ellipse(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }),
                                Tool::Highlight => Kind::Highlight(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }),
                                _ => Kind::Blur(RECT { left: p.x, top: p.y, right: p.x, bottom: p.y }),
                            }));
                            o.anchor = p;
                            capture = true;
                        }
                        // sans outil : un clic choisit la forme dessous (la plus récente d'abord), ou aucune ; on la déplace en glissant
                        None => {
                            let i = (0..o.shapes.len()).rev().find(|i| edit::hit(&o.shapes[*i], p, &ctx));
                            choose(o, i);
                            if i.is_some() {
                                o.moving = Some(p);
                                capture = true;
                            }
                        }
                    }
                } else {
                    // une nouvelle zone : les annotations de l'ancienne ne la suivent pas
                    o.shapes.clear();
                    (o.tool, o.chosen, o.cur) = (None, None, None);
                    o.anchor = p;
                    o.sel = RECT { left: p.x, top: p.y, right: p.x, bottom: p.y };
                    o.st = St::Drag;
                    o.hot = None;
                    capture = true;
                }
            });
            if capture { SetCapture(h); }
            InvalidateRect(h, null(), 0);
            0
        }
        WM_MOUSEMOVE => {
            let p = pt(lp);
            let hot = button_at(p);
            let dirty = OV.with(|c| {
                let mut c = c.borrow_mut();
                let Some(o) = c.as_mut() else { return None };
                let ctx = Ctx { s: o.s };
                if o.st == St::Drag {
                    o.sel = norm(o.anchor, p, o.scr.w, o.scr.h);
                    return Some(None); // toute la fenêtre : la zone entière change
                }
                if let (Some(last), Some(i)) = (o.moving, o.chosen) {
                    let before = o.shapes.get(i).map(|sh| edit::bounds(sh, &ctx));
                    if let Some(sh) = o.shapes.get_mut(i) { edit::translate(sh, p.x - last.x, p.y - last.y); }
                    o.moving = Some(p);
                    let after = o.shapes.get(i).map(|sh| edit::bounds(sh, &ctx));
                    return Some(dirty_rect(o, [before, after]));
                }
                if let Some(sh) = o.cur.as_mut() {
                    let before = edit::bounds(sh, &ctx);
                    let q = POINT { x: p.x.clamp(o.sel.left, o.sel.right), y: p.y.clamp(o.sel.top, o.sel.bottom) };
                    let a = o.anchor;
                    match &mut sh.kind {
                        Kind::Arrow(_, b) | Kind::Line(_, b) => *b = q,
                        Kind::Rect(r) | Kind::Ellipse(r) | Kind::Blur(r) | Kind::Highlight(r) => *r = edit::norm(a, q),
                        _ => {}
                    }
                    let after = edit::bounds(sh, &ctx);
                    return Some(dirty_rect(o, [Some(before), Some(after)]));
                }
                if o.hot != hot {
                    o.hot = hot;
                    let (bar, _, obar) = layout(o);
                    return Some(dirty_rect_raw([bar, obar].into_iter().flatten().map(Some).collect::<Vec<_>>().as_slice(), o.s));
                }
                None
            });
            match dirty {
                Some(Some(r)) => { InvalidateRect(h, &r, 0); }
                Some(None) => { InvalidateRect(h, null(), 0); }
                None => {}
            }
            0
        }
        WM_LBUTTONUP => {
            let mut release = false;
            OV.with(|c| {
                let mut c = c.borrow_mut();
                let Some(o) = c.as_mut() else { return };
                if o.st == St::Drag {
                    let big = o.sel.right - o.sel.left >= 4 && o.sel.bottom - o.sel.top >= 4;
                    o.st = if big { St::Done } else { St::Idle };
                    release = true;
                } else if o.moving.take().is_some() {
                    release = true;
                } else if let Some(sh) = o.cur.take() {
                    let ok = match &sh.kind {
                        Kind::Arrow(a, b) | Kind::Line(a, b) => (a.x - b.x).abs() + (a.y - b.y).abs() >= 4,
                        Kind::Rect(r) | Kind::Ellipse(r) | Kind::Blur(r) | Kind::Highlight(r) => r.right - r.left >= 4 && r.bottom - r.top >= 4,
                        _ => true,
                    };
                    if ok { o.shapes.push(sh); o.redo.clear(); }
                    release = true;
                }
            });
            if release {
                ReleaseCapture();
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_LBUTTONDBLCLK => {
            let (done, none) = OV.with(|c| c.borrow().as_ref().map_or((false, false), |o| (o.st == St::Done, o.tool.is_none())));
            if done && none { finish(h, Fin::Copy); }
            0
        }
        WM_RBUTTONDOWN => {
            let has = OV.with(|c| c.borrow().as_ref().is_some_and(|o| o.st != St::Idle));
            if has {
                OV.with(|c| { if let Some(o) = c.borrow_mut().as_mut() { (o.st, o.hot, o.tool, o.chosen, o.text) = (St::Idle, None, None, None, None); o.shapes.clear(); } });
                InvalidateRect(h, null(), 0);
            } else {
                finish(h, Fin::Close);
            }
            0
        }
        WM_CHAR => {
            let ch = wp as u32;
            let typing = OV.with(|c| {
                let mut c = c.borrow_mut();
                let Some((_, t)) = c.as_mut().and_then(|o| o.text.as_mut()) else { return false };
                match ch {
                    8 => { t.pop(); }
                    13 | 27 => return false,
                    c if c >= 32 => { if let Some(c) = char::from_u32(c) { t.push(c); } }
                    _ => {}
                }
                true
            });
            if typing { InvalidateRect(h, null(), 0); }
            0
        }
        WM_KEYDOWN => {
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let (done, typing, chosen) = OV.with(|c| c.borrow().as_ref().map_or((false, false, false), |o| (o.st == St::Done, o.text.is_some(), o.chosen.is_some())));
            match wp as u16 {
                VK_ESCAPE => {
                    if typing {
                        OV.with(|c| { if let Some(o) = c.borrow_mut().as_mut() { o.text = None; } });
                    } else if done {
                        OV.with(|c| { if let Some(o) = c.borrow_mut().as_mut() { (o.st, o.hot, o.tool, o.chosen) = (St::Idle, None, None, None); o.shapes.clear(); } });
                    } else {
                        finish(h, Fin::Close);
                    }
                    InvalidateRect(h, null(), 0);
                }
                VK_RETURN if typing => {
                    OV.with(|c| { if let Some(o) = c.borrow_mut().as_mut() { commit_text(o); } });
                    InvalidateRect(h, null(), 0);
                }
                VK_RETURN if done => finish(h, Fin::Copy),
                VK_DELETE if chosen => click_button(h, Id::Del),
                0x5A if ctrl && !typing => click_button(h, if GetKeyState(VK_SHIFT as i32) < 0 { Id::Redo } else { Id::Undo }), // Ctrl+Z, Ctrl+Maj+Z
                0x59 if ctrl && !typing => click_button(h, Id::Redo), // Ctrl+Y
                0x43 if ctrl && done && !typing => finish(h, Fin::Copy),
                0x53 if ctrl && done => finish(h, Fin::Save),
                _ => {}
            }
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}
