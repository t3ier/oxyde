//! Le bandeau « Annuler » du bas de la fenêtre : il suit une tâche terminée ou supprimée, ou un rappel terminé, et disparaît seul.
use crate::{app::{App, View, T_TOAST}, canvas::LEFT, scene::*};
use oxyde_common::design::{self, gab::*};
use std::time::{Duration, Instant};
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::InvalidateRect, UI::WindowsAndMessaging::{KillTimer, SetTimer}};

const DELAY: Duration = Duration::from_secs(5);
const FRAME_MS: u32 = 30;
const HEIGHT: i32 = G52;
/// La place prise en bas de la page, marges comprises.
pub const SPACE: i32 = HEIGHT + G12;

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Undo {
    Done(u64),
    ReminderDone(u64),
    /// `entry` : son numéro dans la corbeille ; `before` : la tâche qui la suivait, pour la remettre à sa place.
    Deleted { entry: u64, task: u64, before: Option<u64> },
}

pub struct Toast {
    pub undo: Undo,
    since: Instant,
}

/// La part du délai écoulée, de 0 à 1.
pub fn elapsed(since: Instant) -> f64 {
    (since.elapsed().as_secs_f64() / DELAY.as_secs_f64()).min(1.0)
}

impl App {
    /// Remplace le bandeau précédent ; l'appelant refait la mise en page.
    pub fn show_toast(&mut self, undo: Undo) {
        // sur une fiche, l'éditeur de note passerait par-dessus
        if matches!(self.view, View::Project(_)) {
            return;
        }
        self.toast = Some(Toast { undo, since: Instant::now() });
        // SAFETY: minuterie de la fenêtre.
        unsafe { SetTimer(self.hwnd, T_TOAST, FRAME_MS, None) };
    }

    pub fn toast_rect(&self) -> Option<RECT> {
        self.toast.as_ref()?;
        let (c, m) = (self.client(), self.sc(G12));
        Some(RECT { left: m, right: c.right - m, top: c.bottom - self.sc(SPACE), bottom: c.bottom - m })
    }

    /// Fait avancer la barre ; au bout du délai, retire le bandeau. Seule sa zone est redessinée : une mise en page à chaque
    /// image effacerait le survol.
    pub fn toast_tick(&mut self) {
        if self.toast.as_ref().is_some_and(|t| t.since.elapsed() < DELAY)
            && let Some(r) = self.toast_rect()
        {
            // SAFETY: fenêtre du fil ; `r` vit pendant l'appel.
            unsafe { InvalidateRect(self.hwnd, &r, 0) };
            return;
        }
        // SAFETY: minuterie de la fenêtre.
        unsafe { KillTimer(self.hwnd, T_TOAST) };
        if self.toast.take().is_some() {
            self.relayout();
        }
    }
}

pub fn build(b: &mut Builder, app: &App) {
    let (Some(t), Some(r)) = (&app.toast, app.toast_rect()) else { return };
    let text = match t.undo {
        Undo::Done(_) => "Tâche terminée",
        Undo::ReminderDone(_) => "Rappel terminé",
        Undo::Deleted { .. } => "Tâche supprimée",
    };
    let card = oxyde_common::style::card();
    b.scroll = false;
    // le fond arrête les clics destinés à la page
    b.hit(r, Act::Inert, Some(card), Some(design::discret()), card);
    let (pad, row, w, h) = (b.sc(G12), b.sc(G40), b.sc(G80), b.sc(design::H_CONTROL_S));
    let button = rect(r.right - b.sc(G6) - w, r.top + (row - h) / 2, w, h);
    b.text(rect(r.left + pad, r.top, button.left - r.left - 2 * pad, row), text, design::BODY, design::texte(), LEFT);
    b.button(button, None, "Annuler", Kind::Secondary, Act::Undo);
    b.push(rect(r.left + pad, r.top + row, r.right - r.left - 2 * pad, b.sc(G6)), Draw::Countdown(t.since));
}
