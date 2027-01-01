//! Le comportement de la fenêtre : chargement (fil à part), zoom et déplacement, dessin, barre d'outils, suppression, copie.
use oxyde_common::design::gab::*;
use super::*;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Cmd {
    Prev,
    Next,
    ZoomOut,
    ZoomLabel,
    ZoomIn,
    Rotate,
    Fullscreen,
    Folder,
    Delete,
    /// Le bouton de la fenêtre vide.
    Open,
}

fn sc(a: &App, v: i32) -> i32 {
    (v as f32 * a.scale).round() as i32
}

fn rect(h: HWND) -> RECT {
    let mut r: RECT = unsafe { zeroed() };
    unsafe { GetClientRect(h, &mut r) };
    r
}

fn mkfont(a: &App, t: design::Type) -> HFONT {
    unsafe { CreateFontW(-sc(a, t.px), 0, 0, 0, t.weight, 0, 0, 0, 1, 0, 0, 5, 0, w(t.face()).as_ptr()) }
}

pub(crate) fn rescale(h: HWND) {
    with(|a| {
        a.scale = oxyde_common::dpi::window_scale(h);
        if let Some(f) = a.fonts.take() {
            unsafe { [f.body, f.strong, f.caption, f.icon, f.big].iter().for_each(|&x| { DeleteObject(x as _); }) };
        }
        let icon = unsafe { CreateFontW(-sc(a, design::ICON_S), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w(style::icon_face()).as_ptr()) };
        let big = unsafe { CreateFontW(-sc(a, G40), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, w(style::icon_face()).as_ptr()) };
        a.fonts = Some(Fonts { body: mkfont(a, design::BODY), strong: mkfont(a, design::BODY_STRONG), caption: mkfont(a, design::CAPTION), icon, big });
    });
}

/// Le chemin complet de `p` tel que son dossier le nomme, les images de ce dossier et sa place parmi elles.
pub(crate) fn locate(p: PathBuf) -> (PathBuf, Vec<PathBuf>, usize) {
    let p = std::path::absolute(&p).unwrap_or(p);
    let (list, at) = imgview::siblings(&p);
    (list.get(at).cloned().unwrap_or(p), list, at)
}

/// Au-delà de 260 caractères, seule la forme `\\?\` d'un chemin s'ouvre.
pub(crate) fn verbatim(p: &std::path::Path) -> PathBuf {
    let s = p.to_string_lossy();
    if s.len() < 250 || s.starts_with(r"\\?\") {
        return p.to_path_buf();
    }
    match s.strip_prefix(r"\\") {
        Some(share) => format!(r"\\?\UNC\{share}").into(),
        None => format!(r"\\?\{s}").into(),
    }
}

/// Un fichier abîmé au point d'interrompre le décodage est une erreur affichée, pas un chargement sans fin.
pub(crate) fn decode(p: &std::path::Path, max_side: u32, animate: bool) -> Result<imgview::Image, String> {
    oxyde_common::guard::guard("photos", "decode", || imgview::decode(&verbatim(p), max_side, animate)).unwrap_or_else(|| Err("Ce fichier est illisible ou abîmé.".into()))
}

pub(crate) fn open(p: PathBuf) {
    with(|a| (a.path, a.list, a.at) = locate(p));
    load(first_side());
}

fn mtime(p: &std::path::Path) -> Option<std::time::SystemTime> {
    std::fs::metadata(p).and_then(|m| m.modified()).ok()
}

/// Au-delà, l'image quittée n'est pas gardée : le gain de temps ne vaut pas la mémoire.
const BACK_MAX_BYTES: usize = 24 << 20;

/// La demande de chargement la plus récente : un fil de décodage dont le numéro est dépassé s'arrête avant de commencer.
static LATEST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

/// Décode `path` dans un fil à part : la fenêtre répond tout de suite, même pour une photo de 100 mégapixels.
fn load(max_side: u32) {
    let Some((hwnd, path, gen_)) = with(|a| {
        a.gen_ += 1;
        a.loading = true;
        if max_side == first_side() {
            a.full_pending = false; // la pleine taille demandée pour l'image précédente ne concerne pas celle-ci
        }
        (a.hwnd as isize, a.path.clone(), a.gen_)
    }) else {
        return;
    };
    LATEST.store(gen_, std::sync::atomic::Ordering::Relaxed);
    // l'image qu'on vient de quitter est encore là (et le fichier n'a pas changé) : on la rend sans redécoder
    if max_side == first_side() {
        let hit = with(|a| match a.back.take() {
            Some((p, t, img)) if p == path && t == mtime(&p) => Some(img),
            other => {
                a.back = other;
                None
            }
        })
        .flatten();
        if let Some(img) = hit {
            oxyde_common::ui_post::post_lp(hwnd as HWND, WM_LOADED, (gen_, path, Ok::<_, String>(img)));
            return;
        }
    }
    unsafe { SetTimer(hwnd as HWND, 3, 150, None) }; // le « chargement » ne s'affiche qu'après un instant : pas de clignotement
    let _ = oxyde_common::guard::spawn("photos", "view#1", move || {
        // appui long sur ←/→ : les demandes déjà dépassées ne décodent pas (jusqu'à 64 Mo chacune, en parallèle sinon)
        if LATEST.load(std::sync::atomic::Ordering::Relaxed) != gen_ {
            return;
        }
        let r = decode(&path, max_side, max_side == first_side());
        oxyde_common::ui_post::post_lp(hwnd as HWND, WM_LOADED, (gen_, path, r));
    });
}

pub(crate) fn loaded((gen_, path, r): (u32, PathBuf, Result<imgview::Image, String>)) {
    let hwnd = with(|a| {
        if gen_ != a.gen_ {
            return None; // une image plus récente a été demandée
        }
        a.loading = false;
        let same = a.img.is_some() && a.path == path && a.full_pending;
        match r {
            Ok(img) => {
                let first = !same;
                a.full = img.src_w as i32 <= img.w || a.full_pending;
                if same {
                    // même image en pleine taille : le zoom (en pixels d'origine) ne change pas
                } else {
                    a.zoom = 1.0;
                    a.fit = true;
                    a.pan = (0.0, 0.0);
                    a.rot = 0;
                }
                a.alpha = img.frames[0].px.as_chunks::<4>().0.iter().any(|p| p[3] < 255);
                a.frame = 0;
                let meta = [format!("{} × {} px", img.src_w, img.src_h), std::fs::metadata(&path).map(|m| oxyde_common::fmt::size_fr(m.len())).unwrap_or_default(), imgview::modified_text(&path).unwrap_or_default()];
                a.info = meta.iter().filter(|s| !s.is_empty()).cloned().collect::<Vec<_>>().join("  ·  ");
                if !same {
                    // l'image quittée (réduite, petite, fixe) reste disponible pour un retour en arrière
                    let left = a.img.take().filter(|i| i.frames.len() == 1 && i.w as usize * i.h as usize * 4 <= BACK_MAX_BYTES && !a.shown.as_os_str().is_empty());
                    a.back = left.map(|i| (a.shown.clone(), mtime(&a.shown), i));
                }
                a.shown = path.clone();
                a.img = Some(img);
                a.err = None;
                if first {
                    a.shown_at = now();
                }
            }
            // la pleine taille ne se lit pas (fichier parti, disque retiré) : l'image réduite reste à l'écran
            Err(_) if same => a.full = true,
            Err(e) => {
                a.img = None;
                a.err = Some(e);
                a.info.clear();
            }
        }
        a.full_pending = false;
        let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        unsafe { SetWindowTextW(a.hwnd, w(&format!("{name} - Oxyde Pixel")).as_ptr()) };
        Some(a.hwnd)
    })
    .flatten();
    let Some(h) = hwnd else { return };
    unsafe {
        KillTimer(h, 3);
        let delay = with(|a| a.img.as_ref().filter(|i| i.frames.len() > 1).map(|i| i.frames[0].delay_ms));
        KillTimer(h, 1);
        if let Some(Some(d)) = delay {
            SetTimer(h, 1, d, None);
        }
        InvalidateRect(h, null(), 0);
    }
    if with(|a| a.preview).unwrap_or(false) {
        preview_state();
    }
}

/// Captures seulement (OXYDE_PREVIEW_STATE=zoom=200,rotate,confirm,toast) : met la fenêtre dans un état à regarder.
pub(crate) fn preview_state() {
    static DONE: AtomicBool = AtomicBool::new(false);
    if with(|a| a.img.is_none() && a.err.is_none() && !a.path.as_os_str().is_empty()).unwrap_or(true) || DONE.swap(true, Relaxed) {
        return;
    }
    for tok in std::env::var("OXYDE_PREVIEW_STATE").unwrap_or_default().split(',') {
        match tok.split_once('=').unwrap_or((tok, "")) {
            ("zoom", n) => with(|a| {
                a.zoom = n.parse::<f32>().unwrap_or(100.0) / 100.0;
                a.fit = false;
            }).map_or((), |_| ()),
            ("rotate", _) => with(|a| a.rot += 1).map_or((), |_| ()),
            ("confirm", _) => with(|a| a.confirm = true).map_or((), |_| ()),
            ("toast", _) => with(|a| a.toast = Some(("Image copiée".into(), now() + 3_600_000))).map_or((), |_| ()),
            _ => {}
        }
    }
    if let Some(h) = with(|a| a.hwnd) {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn src_dims(a: &App) -> (f32, f32) {
    let Some(i) = &a.img else { return (1.0, 1.0) };
    let (w, h) = (i.src_w as f32, i.src_h as f32);
    if a.rot.rem_euclid(2) == 1 { (h, w) } else { (w, h) }
}

fn unit(a: &App) -> f32 {
    a.img.as_ref().map_or(1.0, |i| i.src_w as f32 / i.w.max(1) as f32)
}

/// Le zoom en pixels d'origine (1,0 = 100 %).
fn zoom_now(a: &App, r: &RECT) -> f32 {
    if a.fit {
        // marges : sur les côtés 24, en haut et en bas 84 (informations et barre d'outils ne recouvrent pas l'image ajustée)
        let (mx, my) = (sc(a, G24) as f32 * 2.0, sc(a, G84) as f32 * 2.0);
        let (iw, ih) = src_dims(a);
        imgview::fit_zoom(iw, ih, (r.right - r.left) as f32 - mx, (r.bottom - r.top) as f32 - my)
    } else {
        a.zoom
    }
}

fn clamp_pan(a: &mut App, r: &RECT) {
    let z = zoom_now(a, r);
    let (iw, ih) = src_dims(a);
    let lim = |img: f32, win: f32| if img * z <= win { 0.0 } else { (img * z - win) / 2.0 };
    let (lx, ly) = (lim(iw, (r.right - r.left) as f32), lim(ih, (r.bottom - r.top) as f32));
    a.pan = (a.pan.0.clamp(-lx, lx), a.pan.1.clamp(-ly, ly));
}

pub(crate) fn resized() {
    with(|a| {
        let r = rect(a.hwnd);
        clamp_pan(a, &r);
    });
}

pub(crate) fn zoom_by(k: f32, at: Option<(i32, i32)>) {
    let Some(h) = with(|a| {
        a.img.as_ref()?;
        let r = rect(a.hwnd);
        let z = zoom_now(a, &r);
        let nz = (z * k).clamp(0.02, 40.0);
        let (cw, ch) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
        let d = at.map_or((0.0, 0.0), |(x, y)| (x as f32 - cw / 2.0, y as f32 - ch / 2.0));
        let kk = nz / z;
        a.pan = (d.0 - (d.0 - a.pan.0) * kk, d.1 - (d.1 - a.pan.1) * kk);
        a.zoom = nz;
        a.fit = false;
        clamp_pan(a, &r);
        Some(a.hwnd)
    })
    .flatten() else {
        return;
    };
    want_full();
    unsafe { InvalidateRect(h, null(), 0) };
}

/// Au-delà de 100 % du pixel décodé, une image réduite à l'ouverture est redécodée en entier.
fn want_full() {
    let ask = with(|a| {
        if a.img.is_none() { return false };
        let r = rect(a.hwnd);
        let z = zoom_now(a, &r) * unit(a);
        let go = z > 1.0 && !a.full && !a.full_pending && !a.loading;
        a.full_pending |= go;
        go
    })
    .unwrap_or(false);
    if ask {
        load(FULL_SIDE);
    }
}

fn set_100(at: Option<(i32, i32)>) {
    let cur = with(|a| zoom_now(a, &rect(a.hwnd)));
    if let Some(c) = cur {
        zoom_by(1.0 / c, at);
    }
}

fn fit() {
    if let Some(h) = with(|a| {
        a.fit = true;
        a.pan = (0.0, 0.0);
        a.hwnd
    }) {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn bar_layout(a: &App, r: &RECT) -> (RECT, Vec<(Cmd, RECT)>) {
    let groups: [&[Cmd]; 4] = [&[Cmd::Prev, Cmd::Next], &[Cmd::ZoomOut, Cmd::ZoomLabel, Cmd::ZoomIn], &[Cmd::Rotate, Cmd::Fullscreen], &[Cmd::Folder, Cmd::Delete]];
    let (bw, lw, gap, pad, sep) = (sc(a, G36), sc(a, G64), sc(a, G2), sc(a, G8), sc(a, G12));
    let width = |c: Cmd| if c == Cmd::ZoomLabel { lw } else { bw };
    let total: i32 = groups.iter().map(|g| g.iter().map(|&c| width(c)).sum::<i32>() + gap * (g.len() as i32 - 1)).sum::<i32>() + sep * 3 + pad * 2;
    let bh = sc(a, G44);
    let x0 = ((r.left + r.right) - total) / 2;
    let y0 = r.bottom - bh - sc(a, G20);
    let mut x = x0 + pad;
    let mut v = vec![];
    for (gi, g) in groups.iter().enumerate() {
        for &c in g.iter() {
            v.push((c, RECT { left: x, top: y0 + (bh - sc(a, G36)) / 2, right: x + width(c), bottom: y0 + (bh + sc(a, G36)) / 2 }));
            x += width(c) + gap;
        }
        x += sep - gap;
        let _ = gi;
    }
    (RECT { left: x0, top: y0, right: x0 + total, bottom: y0 + bh }, v)
}

fn enabled(a: &App, c: Cmd) -> bool {
    match c {
        Cmd::Prev | Cmd::Next => a.list.len() > 1,
        Cmd::ZoomOut | Cmd::ZoomLabel | Cmd::ZoomIn | Cmd::Rotate => a.img.is_some(),
        Cmd::Folder => !a.path.as_os_str().is_empty(),
        Cmd::Delete => a.path.is_file() && !a.preview,
        Cmd::Fullscreen | Cmd::Open => true,
    }
}

/// Le bouton « Ouvrir une image », tant que la fenêtre est vide.
fn open_rect(a: &App, r: &RECT) -> Option<RECT> {
    let (w, x, y) = (sc(a, G150), (r.left + r.right) / 2, (r.top + r.bottom) / 2 + sc(a, G30));
    a.path.as_os_str().is_empty().then(|| RECT { left: x - w / 2, top: y, right: x + w / 2, bottom: y + sc(a, design::H_CONTROL) })
}

fn inside(r: &RECT, x: i32, y: i32) -> bool {
    x >= r.left && x < r.right && y >= r.top && y < r.bottom
}

fn confirm_rects(a: &App, r: &RECT) -> (RECT, RECT, RECT) {
    let (cw, ch) = (sc(a, G380), sc(a, G150));
    let card = RECT { left: (r.left + r.right - cw) / 2, top: (r.top + r.bottom - ch) / 2, right: (r.left + r.right + cw) / 2, bottom: (r.top + r.bottom + ch) / 2 };
    let (bw, bh) = (sc(a, G110), sc(a, design::H_CONTROL));
    let y = card.bottom - bh - sc(a, G18);
    let ok = RECT { left: card.right - sc(a, G18) - bw, top: y, right: card.right - sc(a, G18), bottom: y + bh };
    let no = RECT { left: ok.left - sc(a, G10) - bw, top: y, right: ok.left - sc(a, G10), bottom: y + bh };
    (card, ok, no)
}

pub(crate) fn press(x: i32, y: i32) {
    let act = with(|a| {
        let r = rect(a.hwnd);
        if a.confirm {
            let (_, ok, no) = confirm_rects(a, &r);
            if inside(&ok, x, y) {
                return Some(Err(true));
            }
            if inside(&no, x, y) {
                return Some(Err(false));
            }
            return None;
        }
        let (bar, btns) = bar_layout(a, &r);
        if a.bar_shown && inside(&bar, x, y) {
            return btns.iter().find(|(c, b)| inside(b, x, y) && enabled(a, *c)).map(|(c, _)| Ok(*c));
        }
        if open_rect(a, &r).is_some_and(|b| inside(&b, x, y)) {
            return Some(Ok(Cmd::Open));
        }
        if a.img.is_some() {
            a.drag = Some((x, y, a.pan));
            unsafe { SetCapture(a.hwnd) };
        }
        None
    })
    .flatten();
    match act {
        Some(Ok(c)) => run(c),
        Some(Err(yes)) => {
            with(|a| a.confirm = false);
            if yes {
                delete();
            }
            redraw();
        }
        None => {}
    }
}

pub(crate) fn release(_x: i32, _y: i32) {
    with(|a| {
        if a.drag.take().is_some() {
            unsafe { ReleaseCapture() };
        }
    });
}

pub(crate) fn double_click(x: i32, y: i32) {
    let on_bar = with(|a| {
        let r = rect(a.hwnd);
        inside(&bar_layout(a, &r).0, x, y) || a.confirm
    })
    .unwrap_or(true);
    if on_bar {
        return press(x, y); // deux clics rapprochés sur un bouton comptent pour deux
    }
    let is_fit = with(|a| a.fit).unwrap_or(true);
    if is_fit { set_100(Some((x, y))) } else { fit() }
}

pub(crate) fn moved(h: HWND, x: i32, y: i32) {
    let changed = with(|a| {
        a.shown_at = now();
        let was_hidden = !a.bar_shown;
        a.bar_shown = true;
        if !a.tracking {
            a.tracking = true;
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: a.hwnd, dwHoverTime: 0 };
            unsafe { TrackMouseEvent(&mut t) };
        }
        if let Some((sx, sy, p0)) = a.drag {
            a.pan = (p0.0 + (x - sx) as f32, p0.1 + (y - sy) as f32);
            let r = rect(a.hwnd);
            clamp_pan(a, &r);
            return true;
        }
        let r = rect(a.hwnd);
        let (_, btns) = bar_layout(a, &r);
        let hv = btns.iter().position(|(c, b)| inside(b, x, y) && enabled(a, *c)).or_else(|| open_rect(a, &r).filter(|b| inside(b, x, y)).map(|_| btns.len())).map_or(-1, |i| i as i32);
        let hv = if a.confirm { -1 } else { hv };
        let ch = hv != a.hover;
        a.hover = hv;
        ch || was_hidden
    })
    .unwrap_or(false);
    if changed {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

pub(crate) fn left() {
    if let Some(h) = with(|a| {
        a.tracking = false;
        a.hover = -1;
        a.hwnd
    }) {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn redraw() {
    if let Some(h) = with(|a| a.hwnd) {
        unsafe { InvalidateRect(h, null(), 0) };
    }
}

fn run(c: Cmd) {
    match c {
        Cmd::Prev => step(-1),
        Cmd::Next => step(1),
        Cmd::ZoomOut => zoom_by(1.0 / 1.25, None),
        Cmd::ZoomIn => zoom_by(1.25, None),
        Cmd::ZoomLabel => {
            if with(|a| a.fit).unwrap_or(true) { set_100(None) } else { fit() }
        }
        Cmd::Rotate => rotate(1),
        Cmd::Fullscreen => toggle_fullscreen(),
        Cmd::Open => open_dialog(),
        Cmd::Folder => {
            if let Some(p) = with(|a| a.path.clone()) {
                oxyde_common::reveal(&p.to_string_lossy());
            }
        }
        Cmd::Delete => {
            with(|a| a.confirm = enabled(a, Cmd::Delete));
            redraw();
        }
    }
}

fn step(d: i32) {
    let go = with(|a| {
        if a.list.len() < 2 {
            return false;
        }
        a.at = (a.at as i32 + d).rem_euclid(a.list.len() as i32) as usize;
        a.path = a.list[a.at].clone();
        true
    })
    .unwrap_or(false);
    if go {
        load(first_side());
    }
}

fn jump(last: bool) {
    let go = with(|a| {
        let Some(n) = a.list.len().checked_sub(1) else { return false };
        let i = if last { n } else { 0 };
        let same = i == a.at;
        a.at = i;
        a.path = a.list[i].clone();
        !same
    })
    .unwrap_or(false);
    if go {
        load(first_side());
    }
}

fn rotate(d: i32) {
    with(|a| {
        a.rot += d;
        a.pan = (0.0, 0.0);
    });
    resized();
    redraw();
}

fn toggle_fullscreen() {
    with(|a| unsafe {
        let h = a.hwnd;
        match a.fullscreen.take() {
            Some((style, pl)) => {
                SetWindowLongPtrW(h, GWL_STYLE, style);
                SetWindowPlacement(h, &pl);
                SetWindowPos(h, null_mut(), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_FRAMECHANGED);
            }
            None => {
                let mut pl: WINDOWPLACEMENT = zeroed();
                pl.length = size_of::<WINDOWPLACEMENT>() as u32;
                GetWindowPlacement(h, &mut pl);
                let style = GetWindowLongPtrW(h, GWL_STYLE);
                let mut mi: MONITORINFO = zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi);
                a.fullscreen = Some((style, pl));
                SetWindowLongPtrW(h, GWL_STYLE, (style & !(WS_OVERLAPPEDWINDOW as isize)) | WS_POPUP as isize);
                let r = mi.rcMonitor;
                SetWindowPos(h, HWND_TOP, r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_FRAMECHANGED);
            }
        }
    });
    resized();
    redraw();
}

fn delete() {
    let Some((path, hwnd)) = with(|a| (a.path.clone(), a.hwnd)) else { return };
    if with(|a| a.preview).unwrap_or(true) {
        return; // captures : rien n'est supprimé
    }
    let mut from: Vec<u16> = path.as_os_str().to_string_lossy().encode_utf16().collect();
    from.extend([0, 0]);
    let mut op: SHFILEOPSTRUCTW = unsafe { zeroed() };
    op.hwnd = hwnd;
    op.wFunc = FO_DELETE;
    op.pFrom = from.as_ptr();
    // WANTNUKEWARNING : sans corbeille (clé USB, réseau), Windows demande avant d'effacer pour de bon
    op.fFlags = (FOF_ALLOWUNDO | FOF_NOCONFIRMATION | FOF_SILENT | FOF_NOERRORUI | FOF_WANTNUKEWARNING) as u16;
    if unsafe { SHFileOperationW(&mut op) } != 0 || op.fAnyOperationsAborted != 0 {
        toast("Suppression impossible");
        return;
    }
    let empty = with(|a| {
        a.list.retain(|p| *p != path);
        if a.list.is_empty() {
            return true;
        }
        a.at = a.at.min(a.list.len() - 1);
        a.path = a.list[a.at].clone();
        false
    })
    .unwrap_or(true);
    if empty {
        unsafe { DestroyWindow(hwnd) };
    } else {
        load(first_side());
    }
}

fn toast(s: &str) {
    with(|a| a.toast = Some((s.to_string(), now() + 2200)));
    redraw();
}

/// Ctrl+C : l'image entière (redécodée en pleine taille), dans le sens où on la voit, avec sa transparence (CF_DIBV5).
fn copy() {
    use windows_sys::Win32::System::{DataExchange::*, Memory::*};
    let Some((path, rot, hwnd)) = with(|a| (a.path.clone(), a.rot, a.hwnd)) else { return };
    let Ok(img) = decode(&path, FULL_SIDE, false) else { return toast("Copie impossible") };
    // sans rotation, on lit les pixels décodés tels quels : pas de seconde copie de 200 Mo au plus
    let turned;
    let (px, w, h): (&[u8], usize, usize) = if rot.rem_euclid(4) == 0 {
        (&img.frames[0].px, img.w as usize, img.h as usize)
    } else {
        turned = imgview::rotate_quarters(&img.frames[0].px, img.w as usize, img.h as usize, rot);
        (&turned.0, turned.1, turned.2)
    };
    let mut hdr: BITMAPV5HEADER = unsafe { zeroed() };
    hdr.bV5Size = size_of::<BITMAPV5HEADER>() as u32;
    (hdr.bV5Width, hdr.bV5Height, hdr.bV5Planes, hdr.bV5BitCount, hdr.bV5Compression) = (w as i32, h as i32, 1, 32, BI_BITFIELDS);
    hdr.bV5SizeImage = (w * h * 4) as u32;
    (hdr.bV5RedMask, hdr.bV5GreenMask, hdr.bV5BlueMask, hdr.bV5AlphaMask, hdr.bV5CSType) = (0x00FF_0000, 0x0000_FF00, 0x0000_00FF, 0xFF00_0000, 0x7352_4742);
    let hs = size_of::<BITMAPV5HEADER>();
    unsafe {
        let mem = GlobalAlloc(GMEM_MOVEABLE, hs + px.len());
        if mem.is_null() {
            return toast("Copie impossible");
        }
        let p = GlobalLock(mem) as *mut u8;
        if p.is_null() {
            GlobalFree(mem);
            return toast("Copie impossible");
        }
        std::ptr::copy_nonoverlapping(&hdr as *const _ as *const u8, p, hs);
        for y in 0..h {
            // de bas en haut, et sans la prémultiplication
            let row = &px[(h - 1 - y) * w * 4..(h - y) * w * 4];
            let dst = std::slice::from_raw_parts_mut(p.add(hs + y * w * 4), w * 4);
            for (d, s) in dst.as_chunks_mut::<4>().0.iter_mut().zip(row.as_chunks::<4>().0) {
                let a = s[3] as u32;
                for k in 0..3 {
                    d[k] = if a == 0 || a == 255 { s[k] } else { ((s[k] as u32 * 255 + a / 2) / a).min(255) as u8 };
                }
                d[3] = s[3];
            }
        }
        GlobalUnlock(mem);
        // le presse-papiers est souvent tenu un instant par un autre programme : quelques essais avant d'abandonner
        let opened = (0..20).any(|i| {
            if i > 0 {
                std::thread::sleep(std::time::Duration::from_millis(25));
            }
            OpenClipboard(hwnd) != 0
        });
        if opened {
            EmptyClipboard();
            if SetClipboardData(17, mem).is_null() {
                GlobalFree(mem);
            }
            CloseClipboard();
            toast("Image copiée");
        } else {
            GlobalFree(mem);
            toast("Copie impossible");
        }
    }
}

/// Ctrl+P : le verbe « print » du shell, soit l'assistant d'impression de photos de Windows (choix de l'imprimante, du papier,
/// de la mise en page), inscrit pour toutes les images quelle que soit l'application par défaut.
fn print() {
    let Some((path, hwnd)) = with(|a| (a.path.clone(), a.hwnd)) else { return };
    if !path.is_file() || with(|a| a.preview).unwrap_or(true) {
        return;
    }
    let r = unsafe { ShellExecuteW(hwnd, w("print").as_ptr(), w(&path.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL) };
    if r as usize <= 32 {
        toast("Impression impossible");
    }
}

fn open_dialog() {
    use windows_sys::Win32::UI::Controls::Dialogs::*;
    let Some(hwnd) = with(|a| a.hwnd) else { return };
    let exts: Vec<String> = imgview::IMAGE_EXTS.iter().map(|e| format!("*.{e}")).collect();
    let filter: Vec<u16> = format!("Images\0{}\0Tous les fichiers\0*.*\0\0", exts.join(";")).encode_utf16().collect();
    let mut buf = [0u16; 2048];
    let mut o: OPENFILENAMEW = unsafe { zeroed() };
    o.lStructSize = size_of::<OPENFILENAMEW>() as u32;
    (o.hwndOwner, o.lpstrFilter, o.lpstrFile, o.nMaxFile, o.Flags) = (hwnd, filter.as_ptr(), buf.as_mut_ptr(), buf.len() as u32, OFN_FILEMUSTEXIST | OFN_PATHMUSTEXIST | OFN_EXPLORER);
    if unsafe { GetOpenFileNameW(&mut o) } != 0 {
        let n = buf.iter().position(|&c| c == 0).unwrap_or(0);
        open(PathBuf::from(String::from_utf16_lossy(&buf[..n])));
    }
}

/// « Définir comme application par défaut » : Windows 11 interdit à un programme de choisir l'application par défaut (le choix de
/// l'utilisateur est protégé) ; on ouvre donc la page des applications par défaut, sur la fiche de Pixel.
pub(crate) fn open_default_apps() {
    let uri = w(&format!("ms-settings:defaultapps?registeredAppUser={}", imgview::REGISTERED_NAME));
    unsafe { ShellExecuteW(null_mut(), w("open").as_ptr(), uri.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub(crate) fn key(vk: u32) -> bool {
    if with(|a| !std::mem::replace(&mut a.bar_shown, true)).unwrap_or(false) {
        redraw(); // une touche fait revenir la barre d'outils
    }
    with(|a| a.shown_at = now());
    let ctrl = unsafe { GetKeyState(VK_CONTROL as i32) } < 0;
    let shift = unsafe { GetKeyState(VK_SHIFT as i32) } < 0;
    let confirming = with(|a| a.confirm).unwrap_or(false);
    if confirming {
        match vk {
            0x0D => {
                with(|a| a.confirm = false);
                delete();
            }
            0x1B => {
                with(|a| a.confirm = false);
            }
            _ => {}
        }
        redraw();
        return true;
    }
    match vk {
        0x25 | 0x21 | 0x08 => step(-1),
        0x27 | 0x22 | 0x20 => step(1),
        0x24 => jump(false),
        0x23 => jump(true),
        0x26 => zoom_by(1.25, None),
        0x28 => zoom_by(1.0 / 1.25, None),
        0x6B | 0xBB => zoom_by(1.25, None),
        0x6D | 0xBD => zoom_by(1.0 / 1.25, None),
        0x30 | 0x60 => fit(),
        0x31 | 0x61 => set_100(None),
        0x52 => rotate(if shift { -1 } else { 1 }),
        0x7A | 0x46 => toggle_fullscreen(),
        0x2E => run(Cmd::Delete),
        0x43 if ctrl => copy(),
        0x4F if ctrl => open_dialog(),
        0x50 if ctrl => print(),
        0x1B => {
            if with(|a| a.fullscreen.is_some()).unwrap_or(false) {
                toggle_fullscreen();
            } else if let Some(h) = with(|a| a.hwnd) {
                unsafe { DestroyWindow(h) };
            }
        }
        _ => return false,
    }
    true
}

pub(crate) fn tick(id: usize) {
    match id {
        1 => {
            let Some((h, next)) = with(|a| {
                let n = a.img.as_ref().map_or(1, |i| i.frames.len());
                a.frame = (a.frame + 1) % n.max(1);
                (a.hwnd, a.img.as_ref().map_or(100, |i| i.frames[a.frame].delay_ms))
            }) else {
                return;
            };
            unsafe {
                SetTimer(h, 1, next.max(20), None);
                InvalidateRect(h, null(), 0);
            }
        }
        2 => {
            // la barre d'outils se retire après 2,5 s sans mouvement ; un message de courte durée s'efface
            let Some((h, redo)) = with(|a| {
                let t = now();
                let gone = a.toast.as_ref().is_some_and(|(_, until)| *until < t);
                if gone {
                    a.toast = None;
                }
                let hide = !a.preview && a.bar_shown && !a.confirm && a.hover < 0 && a.drag.is_none() && t.saturating_sub(a.shown_at) > 2500;
                if hide {
                    a.bar_shown = false;
                }
                (a.hwnd, gone || hide)
            }) else {
                return;
            };
            if redo {
                unsafe { InvalidateRect(h, null(), 0) };
            }
        }
        3 => redraw(), // l'image tarde : « Chargement… » apparaît
        _ => {}
    }
}

mod paint;
pub(crate) use paint::paint;
