//! Souris et clavier. Le clavier est lu dans la boucle de messages : il vaut aussi quand un champ de saisie l'a.
use crate::{actions, app::{self, App, View}, scene::Act, system};
use oxyde_common::design::gab::*;
use windows_sys::Win32::{
    Foundation::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

/// L'élément cliquable sous le point ; le dernier posé l'emporte.
fn hit(a: &App, x: i32, y: i32) -> Option<usize> {
    let header = a.header();
    a.scene.items.iter().enumerate().rev().find(|(_, i)| {
        let r = a.on_screen(i);
        i.act.is_some() && x >= r.left && x < r.right && y >= r.top && y < r.bottom && (!i.scroll || y >= header)
    }).map(|(n, _)| n)
}

fn act_of(a: &App, n: usize) -> Option<Act> {
    a.scene.items.get(n)?.act.clone()
}

/// La souris quitte la page (ou passe sur un champ) : plus de survol ni d'infobulle.
pub fn mouse_leave() {
    app::with(|a| {
        if a.hover.take().is_some() {
            a.repaint();
        }
    });
}

pub fn mouse_move(x: i32, y: i32) {
    app::with(|a| {
        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: a.hwnd, dwHoverTime: 0 };
        // SAFETY: structure complète, fenêtre du fil.
        unsafe { TrackMouseEvent(&mut track) };
        a.drag_y = y;
        if let Some((n, px, py)) = a.press
            && act_of(a, n).is_some_and(|x| matches!(x, Act::OpenLink(_) | Act::ToggleCheck(_)) || matches!(x, Act::ToggleTask(id) if a.is_active(id)))
            && (a.dragging || (x - px).abs().max((y - py).abs()) > a.sc(G6))
        {
            a.dragging = true;
            // SAFETY: curseur système.
            unsafe { SetCursor(LoadCursorW(std::ptr::null_mut(), IDC_SIZEALL)) };
        }
        let h = hit(a, x, y);
        if h != a.hover || a.dragging {
            a.hover = h;
            a.repaint();
        }
    });
}

pub fn mouse_down(x: i32, y: i32) {
    app::with(|a| {
        a.press = hit(a, x, y).map(|n| (n, x, y));
        a.dragging = false;
        // SAFETY: capture rendue au relâchement.
        unsafe {
            SetCapture(a.hwnd);
            SetFocus(a.hwnd);
        }
    });
}

/// Le second de deux clics rapprochés ne compte que sur les boutons qu'on répète : ailleurs, la page vient de changer sous la souris.
pub fn double_click(x: i32, y: i32) {
    if matches!(app::with(|a| hit(a, x, y).and_then(|n| act_of(a, n))).flatten(), Some(Act::Month(_) | Act::Format(_))) {
        mouse_down(x, y);
    }
}

pub fn mouse_up(x: i32, y: i32) {
    let clicked = app::with(|a| {
        // SAFETY: capture prise à l'enfoncement.
        unsafe { ReleaseCapture() };
        let (n, ..) = a.press.take()?;
        if a.dragging {
            a.drag_y = y;
            let target = a.press_drop(n);
            a.dragging = false;
            if let Some(Act::OpenLink(id)) = act_of(a, n) {
                let index = a.scene.items.iter().filter(|i| matches!(i.act, Some(Act::OpenLink(_)))).filter(|i| {
                    let r = a.on_screen(i);
                    r.bottom <= y || (r.top <= y && (r.left + r.right) / 2 < x)
                }).count();
                actions::move_link(a, id, index);
            } else if let Some(act) = act_of(a, n) {
                actions::move_row(a, act, target);
            }
            return None;
        }
        (hit(a, x, y) == Some(n)).then(|| act_of(a, n)).flatten()
    })
    .flatten();
    app::with(|a| {
        a.drop_empty_field();
        a.leave_date();
    });
    if let Some(act) = clicked {
        actions::run(act);
    }
}

pub fn right_click(x: i32, y: i32) {
    if let Some(act) = app::with(|a| hit(a, x, y).and_then(|n| act_of(a, n))).flatten() {
        actions::context(act);
    }
}

pub fn wheel(delta: i32) {
    app::with(|a| {
        if a.menu {
            return;
        }
        let max = (a.scene.height - a.client().bottom).max(0);
        let new = (a.scroll - delta * a.sc(G60) / 120).clamp(0, max);
        if new != a.scroll {
            a.scroll = new;
            a.hover = None;
            a.relayout();
        }
    });
}

/// La molette au-dessus d'une note qui n'a rien à faire défiler fait défiler la page.
fn wheel_past_note(msg: &MSG) -> bool {
    let Some(Some(editor)) = app::with(|a| a.editor.as_ref().map(|e| e.hwnd)) else { return false };
    // SAFETY: `info` est rempli par l'appel ; fenêtre enfant vivante.
    let scrolls = unsafe {
        let mut info: SCROLLINFO = std::mem::zeroed();
        info.cbSize = size_of::<SCROLLINFO>() as u32;
        info.fMask = SIF_RANGE | SIF_PAGE;
        GetScrollInfo(msg.hwnd, SB_VERT, &mut info) != 0 && info.nMax >= info.nPage as i32
    };
    if msg.hwnd != editor || scrolls {
        return false;
    }
    wheel((msg.wParam >> 16) as i16 as i32);
    true
}

fn down(vk: VIRTUAL_KEY) -> bool {
    // SAFETY: simple lecture de l'état du clavier.
    unsafe { GetKeyState(vk as i32) < 0 }
}

/// Déplace le focus clavier (contour orange) sur l'élément cliquable suivant.
fn step_focus(a: &mut App, forward: bool) {
    // menu ouvert : le clavier reste dans le panneau
    let from = if a.menu { a.scene.items.iter().position(|i| i.act == Some(Act::CloseMenu)).map_or(0, |n| n + 1) } else { 0 };
    let list: Vec<usize> = (from..a.scene.items.len()).filter(|&n| a.scene.items[n].act.as_ref().is_some_and(|x| !matches!(x, Act::Inert | Act::Row))).collect();
    if list.is_empty() {
        return;
    }
    let at = a.focus.and_then(|f| list.iter().position(|&n| n == f));
    let next = match at {
        None => if forward { 0 } else { list.len() - 1 },
        Some(i) => (i + if forward { 1 } else { list.len() - 1 }) % list.len(),
    };
    a.focus = Some(list[next]);
    let i = &a.scene.items[list[next]];
    if i.scroll {
        let (top, bottom, header, h) = (i.r.top, i.r.bottom, a.header(), a.client().bottom);
        if top - a.scroll < header {
            a.scroll = (top - header).max(0);
        } else if bottom - a.scroll > h {
            a.scroll = bottom - h;
        }
        a.relayout();
    }
    // SAFETY: le clavier quitte le champ éventuel.
    unsafe { SetFocus(a.hwnd) };
    a.repaint();
}

/// `true` : la touche est traitée ici et ne va pas plus loin.
pub fn key(main: HWND, msg: &MSG) -> bool {
    if msg.message == WM_MOUSEWHEEL && wheel_past_note(msg) {
        return true;
    }
    // SAFETY: simple test de filiation.
    if msg.message != WM_KEYDOWN || (msg.hwnd != main && unsafe { IsChild(main, msg.hwnd) } == 0) {
        return false;
    }
    let vk = msg.wParam as VIRTUAL_KEY;
    let ctrl = down(VK_CONTROL) && !down(VK_MENU);
    let Some((in_editor, field)) = app::with(|a| {
        let in_editor = a.editor.as_ref().is_some_and(|e| e.hwnd == msg.hwnd);
        (in_editor, a.fields.iter().find(|(_, h)| **h == msg.hwnd).map(|(k, _)| *k))
    }) else {
        return false;
    };
    if ctrl && vk == b'V' as u16 {
        return paste(in_editor);
    }
    if in_editor && ctrl {
        use crate::scene::Format;
        let f = match vk as u8 {
            b'B' | b'G' => Some(Format::Bold),
            b'I' => Some(Format::Italic),
            b'U' => Some(Format::Underline),
            _ => None,
        };
        if let Some(f) = f {
            actions::run(Act::Format(f));
            return true;
        }
    }
    match vk {
        VK_ESCAPE => {
            app::with(|a| {
                if a.menu {
                    a.menu = false;
                    a.relayout();
                } else if a.form.is_some() {
                    a.open_form(None, None);
                } else if a.view != View::Home {
                    actions::back(a);
                } else {
                    crate::hide(a);
                }
            });
            true
        }
        _ if in_editor => false,
        VK_TAB => {
            app::with(|a| {
                let forward = !down(VK_SHIFT);
                match field {
                    // d'un champ au suivant ; après le dernier, les boutons
                    Some(key) => {
                        let keys: Vec<_> = a.scene.fields.iter().map(|f| f.key).collect();
                        let i = keys.iter().position(|k| *k == key).unwrap_or(0) as i32 + if forward { 1 } else { -1 };
                        match keys.get(i as usize).and_then(|k| a.fields.get(k).copied()) {
                            // SAFETY: champ enfant vivant.
                            Some(h) => unsafe { _ = SetFocus(h) },
                            None => step_focus(a, forward),
                        }
                    }
                    None => step_focus(a, forward),
                }
            });
            true
        }
        VK_RETURN | VK_SPACE if field.is_none() => {
            if let Some(act) = app::with(|a| a.focus.and_then(|n| act_of(a, n))).flatten() {
                actions::run(act);
            }
            true
        }
        VK_RETURN => {
            let error = app::with(|a| actions::submit(a, field.unwrap_or(""))).flatten();
            if let Some(e) = error {
                actions::alert(&e);
            }
            true
        }
        VK_APPS => {
            if let Some(act) = app::with(|a| a.focus.and_then(|n| act_of(a, n))).flatten() {
                actions::context(act);
            }
            true
        }
        _ => false,
    }
}

/// Ctrl+V : fichiers et images deviennent des pièces jointes ; un texte suit le collage ordinaire (brut dans une note).
fn paste(in_editor: bool) -> bool {
    let Some((h, project)) = app::with(|a| (a.hwnd, match a.view {
        View::Project(p) => Some(p),
        _ => None,
    })) else {
        return false;
    };
    let Some(project) = project else { return false };
    let (day, time) = system::now();
    match system::pasted(h, &format!("{} {}", day.iso(), time.replace(':', "h"))) {
        system::Pasted::Files(f) => _ = app::with(|a| a.attach(project, f, false)),
        system::Pasted::Image(f) => _ = app::with(|a| a.attach(project, vec![f], true)),
        system::Pasted::Other if in_editor => {
            app::with(|a| {
                // l'état est emprunté pendant le collage : son EN_CHANGE est ignoré
                if let Some(e) = &a.editor {
                    e.paste_plain();
                    a.note_changed();
                }
            });
        }
        system::Pasted::Other => return false,
    }
    true
}
