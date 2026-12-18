//! Souris, clavier, fenêtre (procédure de la fenêtre).
use super::*;

pub(super) fn slider_value(h: &Hit, x: f32) -> Option<f32> {
    let (x0, x1, min, max, step, _) = h.slider?;
    Some(snap(min + (x - x0) / (x1 - x0) * (max - min), min, max, step))
}

pub(super) fn activate(i: usize) {
    let act = HITS.with_borrow(|h| h.get(i).map(|x| x.act.clone()));
    let nav = HITS.with_borrow(|h| h.get(i).is_some_and(|x| x.nav));
    if PREVIEW.load(Relaxed) && !nav {
        return; // l'aperçu se regarde : seule la navigation (et les confirmations, qui n'agissent pas) répond
    }
    if let Some(a) = act {
        a(0.0);
    }
    HOVER.set(None);
    invalidate();
}

/// Tab, Maj+Tab : la zone suivante ou précédente que le clavier peut atteindre (dans la boîte ouverte, s'il y en a une).
pub(super) fn move_focus(back: bool) {
    let from = MODAL.get().unwrap_or(0);
    let ok: Vec<usize> = HITS.with_borrow(|h| (from..h.len()).filter(|&i| h[i].hand && h[i].r[2] > h[i].r[0]).collect());
    if ok.is_empty() {
        return;
    }
    let cur = FOCUS.get().and_then(|f| ok.iter().position(|&i| i == f));
    let next = match (cur, back) {
        (None, false) => 0,
        (None, true) => ok.len() - 1,
        (Some(c), false) => (c + 1) % ok.len(),
        (Some(c), true) => (c + ok.len() - 1) % ok.len(),
    };
    FOCUS.set(Some(ok[next]));
    // garde la zone visible : le contenu défile jusqu'à elle
    if MODAL.get().is_none() {
        let r = HITS.with_borrow(|h| h[ok[next]].r);
        let (top, bottom) = (BAR_H + 8.0, CLIENT_H.get() - 8.0);
        let mut sc = SCROLL.get();
        if r[1] < top {
            sc -= top - r[1];
        } else if r[3] > bottom {
            sc += r[3] - bottom;
        }
        SCROLL.set(sc.clamp(0.0, SMAX.get()));
    }
}

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let msg = oxyde_common::style::fold_system_change(msg, lp); // Windows a basculé clair / sombre ou l'accent
    if let Some(r) = tray::handle(hwnd, msg, wp, lp) {
        return r;
    }
    match msg {
        m if m == oxyde_common::style::msg() => {
            oxyde_common::style::reload();
            theme_window(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_NCCALCSIZE => return oxyde_common::frame::nc_calc(hwnd, wp, lp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)),
        WM_NCHITTEST => return oxyde_common::frame::nc_hit(hwnd, wp, lp, true, &|_, _| false).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)), // sans « _ => 0 » : un None donnerait HTNOWHERE et plus aucun clic
        WM_NCMOUSEMOVE | WM_NCMOUSELEAVE => { oxyde_common::frame::on_mouse(hwnd, msg, lp); return DefWindowProcW(hwnd, msg, wp, lp) }
        WM_NCLBUTTONDOWN | WM_NCLBUTTONUP => return oxyde_common::frame::nc_click(hwnd, msg, wp).unwrap_or_else(|| DefWindowProcW(hwnd, msg, wp, lp)), // la barre du haut (HTCAPTION) : Windows déplace la fenêtre
        WM_PAINT => paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_SIZE => {
            InvalidateRect(hwnd, null(), 0);
        }
        WM_GETMINMAXINFO => {
            // pas plus petite que la taille d'origine réduite : les pages ont besoin de cette largeur
            let mmi = &mut *(lp as *mut MINMAXINFO);
            let s = SCALE.get();
            let mut r = RECT { left: 0, top: 0, right: (MIN_W * s) as i32, bottom: (MIN_H * s) as i32 };
            AdjustWindowRect(&mut r, WS_OVERLAPPEDWINDOW, 0);
            mmi.ptMinTrackSize = POINT { x: r.right - r.left, y: r.bottom - r.top };
            return 0;
        }
        WM_MOUSEMOVE => {
            KEYS.set(false);
            let (x, y) = mouse_xy(lp);
            MOUSE.set((x, y));
            if SBDRAG.get() {
                sb_set(hwnd, y);
                return 0;
            }
            if let Some(i) = DRAG.get() {
                let hit = HITS.with_borrow(|h| h.get(i).map(|hh| (slider_value(hh, x), hh.slider.map(|s| s.5), hh.act.clone())));
                if let Some((Some(v), Some(old), act)) = hit
                    && v != old && !PREVIEW.load(Relaxed) {
                        act(v);
                        // le curseur suit la souris tout de suite : la valeur est relue au prochain dessin
                    }
                InvalidateRect(hwnd, null(), 0);
                return 0;
            }
            let h = hit_at(x, y);
            let before = HOVER.get();
            if h != before {
                HOVER.set(h);
            }
            // on ne redessine que si la zone survolée change (ou si le dessin suit le pointeur) : sinon chaque pixel parcouru repeignait toute la fenêtre
            if h != before || MOUSE_DEPENDENT.load(Relaxed) {
                InvalidateRect(hwnd, null(), 0);
            }
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            let hand = HOVER.get().is_some_and(|i| HITS.with_borrow(|h| h.get(i).is_some_and(|x| x.hand)));
            SetCursor(LoadCursorW(null_mut(), if hand { IDC_HAND } else { IDC_ARROW }));
            return 1;
        }
        WM_MOUSELEAVE if !SCRIPTED.load(Relaxed) => {
            // (un scénario d'aperçu pose une souris qui n'est pas vraiment dans la fenêtre : le système la dirait sortie)
            HOVER.set(None);
            MOUSE.set((-1.0, -1.0));
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONDOWN => {
            KEYS.set(false);
            let (x, y) = mouse_xy(lp);
            if on_scrollbar(hwnd, x, y) {
                SBDRAG.set(true);
                SetCapture(hwnd);
                sb_set(hwnd, y);
                return 0;
            }
            let h = hit_at(x, y);
            DOWN.set(h);
            if let Some(i) = h {
                let slider = HITS.with_borrow(|hs| hs.get(i).map(|hh| (slider_value(hh, x), hh.act.clone())));
                if let Some((Some(v), act)) = slider {
                    DRAG.set(Some(i));
                    SetCapture(hwnd);
                    if !PREVIEW.load(Relaxed) {
                        act(v);
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
            }
        }
        WM_LBUTTONUP => {
            if SBDRAG.replace(false) {
                ReleaseCapture();
                return 0;
            }
            if DRAG.take().is_some() {
                ReleaseCapture();
                DOWN.set(None);
                InvalidateRect(hwnd, null(), 0);
            } else {
                let (x, y) = mouse_xy(lp);
                let h = hit_at(x, y);
                if let Some(i) = h && h == DOWN.take() {
                    activate(i);
                }
            }
        }
        WM_KEYDOWN => {
            KEYS.set(true);
            let vk = wp as u16;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let dialog = DIALOG.with_borrow(|d| d.is_some());
            let confirmable = DIALOG.with_borrow(|d| d.as_ref().is_some_and(|d| !d.danger));
            match key_action(vk, shift, dialog, confirmable, FOCUS.get()) {
                Key::CloseDialog(ok) => close_dialog(hwnd, ok),
                Key::MoveFocus(back) => move_focus(back),
                Key::Activate(i) => activate(i),
                Key::Nudge(i, back) => {
                    let sl = HITS.with_borrow(|h| h.get(i).and_then(|x| x.slider.map(|s| (s, x.act.clone()))));
                    if let Some(((_, _, min, max, step, val), act)) = sl {
                        let v = snap(val + if back { -step } else { step }, min, max, step);
                        if !PREVIEW.load(Relaxed) {
                            act(v);
                        }
                    } else {
                        move_focus(back);
                    }
                }
                Key::Scroll(step) => {
                    if dialog {
                        DSCROLL.set((DSCROLL.get() + step).clamp(0.0, DMAX.get()));
                    } else if matches!(PAGE.get(), Page::Working | Page::Done) {
                        JSCROLL.set((JSCROLL.get() + step).clamp(0.0, JMAX.get()));
                    } else {
                        SCROLL.set((SCROLL.get() + step).clamp(0.0, SMAX.get()));
                    }
                }
                Key::Ignore => {}
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as i16 as f32 / 120.0 * 48.0; // 48 px logiques par cran
            if DIALOG.with_borrow(|d| d.is_some()) {
                DSCROLL.set((DSCROLL.get() - delta).clamp(0.0, DMAX.get()));
            } else if matches!(PAGE.get(), Page::Working | Page::Done) {
                JSCROLL.set((JSCROLL.get() - delta).clamp(0.0, JMAX.get()));
            } else {
                SCROLL.set((SCROLL.get() - delta).clamp(0.0, SMAX.get()));
            }
            HOVER.set(None);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_ACTIVATE if (wp & 0xFFFF) != 0 && !BUSY.load(Relaxed) && !PREVIEW.load(Relaxed) => {
            // retour d'un autre programme : ce qui a été activé ou désactivé ailleurs (la ligne de commande) doit se voir
            let h = hwnd as isize;
            let _ = oxyde_common::guard::spawn("oxyde", "ui#6", move || {
                refresh();
                unsafe { PostMessageW(h as HWND, WM_DB, 0, 0) };
            });
        }
        WM_DONE => finished(hwnd),
        WM_UPDATE => update_ui::prompt(hwnd),
        WM_SETUP => {
            if wp == 1 {
                DestroyWindow(hwnd); // la copie installée démarre : cette fenêtre n'a plus rien à faire
            } else {
                KillTimer(hwnd, 1);
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_DB => {
            if !SCANNING.load(Relaxed) && !BUSY.load(Relaxed) {
                KillTimer(hwnd, 1);
            }
            SNAP.take();
            InvalidateRect(hwnd, null(), 0);
        }
        WM_TIMER if wp == 2 => script_step(hwnd),
        WM_TIMER if wp == 1 => {
            InvalidateRect(hwnd, null(), 0); // l'animation de la page de progression
        }
        WM_CLOSE if BUSY.load(Relaxed) => {} // fermer au milieu d'une installation laisserait le système à moitié modifié
        WM_DESTROY => PostQuitMessage(0),
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
