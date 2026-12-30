//! Les pastilles rondes des états et des tâches, dessinées en lissé (GDI+) : la progression se lit du pointillé au disque plein.
use crate::model::State;
use oxyde_common::design::{self, Teinte};
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::RECT,
    Graphics::{Gdi::*, GdiPlus::*},
};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Mark {
    State(State),
    /// La case ronde d'une tâche.
    Task(bool),
    /// Celle d'un rappel de l'accueil.
    Reminder(bool),
    /// Le titre des tâches : une liste.
    Tasks,
    /// Le titre des rappels : une cloche.
    Reminders,
}

/// `PixelFormat32bppPARGB` : alpha prémultiplié, ce qu'attend le menu.
const PARGB: i32 = 0x000E_200B;

fn argb(c: u32) -> u32 {
    0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255)
}

/// Dessine la pastille dans le carré (`x`, `y`, `s`).
///
/// # Safety
/// `g` doit être un contexte GDI+ vivant.
unsafe fn paint(g: *mut GpGraphics, mark: Mark, x: f32, y: f32, s: f32) {
    let color = argb(match mark {
        Mark::State(state) => state.color(),
        Mark::Task(true) | Mark::Reminder(true) => design::principal(),
        Mark::Task(false) | Mark::Reminder(false) => design::discret(),
        Mark::Tasks => design::teinte(Teinte::Turquoise),
        Mark::Reminders => design::teinte(Teinte::Jaune),
    });
    let stroke = s * 0.11;
    let (rx, ry, d) = (x + stroke, y + stroke, s - 2.0 * stroke);
    let at = |fx: f32, fy: f32| (x + fx * s, y + fy * s);
    // SAFETY: `g` est vivant ; la plume et le pinceau sont détruits avant de sortir.
    unsafe {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(color, stroke, UnitPixel, &mut pen);
        GdipSetPenLineCap197819(pen, LineCapRound, LineCapRound, DashCapRound);
        let mut brush: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(color, &mut brush);
        let fill = brush as *mut GpBrush;
        let ring = || GdipDrawEllipse(g, pen, rx, ry, d, d);
        let pie = |sweep: f32| GdipFillPie(g, fill, x + s * 0.3, y + s * 0.3, s * 0.4, s * 0.4, -90.0, sweep);
        let tick = |c: u32| {
            let mut white: *mut GpPen = null_mut();
            GdipCreatePen1(argb(c), stroke * 1.15, UnitPixel, &mut white);
            GdipSetPenLineCap197819(white, LineCapRound, LineCapRound, DashCapRound);
            let (a, b, e) = (at(0.30, 0.52), at(0.44, 0.66), at(0.71, 0.37));
            GdipDrawLine(g, white, a.0, a.1, b.0, b.1);
            GdipDrawLine(g, white, b.0, b.1, e.0, e.1);
            GdipDeletePen(white);
        };
        match mark {
            Mark::State(State::PasCommence) => {
                for k in 0..8 {
                    GdipDrawArc(g, pen, rx, ry, d, d, k as f32 * 45.0 + 9.0, 22.0);
                }
            }
            Mark::State(State::Planifie) => {
                ring();
                pie(90.0);
            }
            Mark::State(State::EnCours) => {
                ring();
                pie(180.0);
            }
            Mark::State(State::EnAttente) => {
                ring();
                for fx in [0.41, 0.59] {
                    let (a, b) = (at(fx, 0.36), at(fx, 0.64));
                    GdipDrawLine(g, pen, a.0, a.1, b.0, b.1);
                }
            }
            Mark::State(State::Termine) | Mark::Task(true) | Mark::Reminder(true) => {
                GdipFillEllipse(g, fill, x + stroke / 2.0, y + stroke / 2.0, s - stroke, s - stroke);
                tick(if mark == Mark::State(State::Termine) { design::fond() } else { design::sur_principal() });
            }
            Mark::Task(false) | Mark::Reminder(false) => _ = ring(),
            Mark::Tasks => {
                ring();
                for fy in [0.39, 0.61] {
                    let (dot, a, b) = (at(0.31, fy), at(0.48, fy), at(0.68, fy));
                    GdipFillEllipse(g, fill, dot.0 - stroke * 0.55, dot.1 - stroke * 0.55, stroke * 1.1, stroke * 1.1);
                    GdipDrawLine(g, pen, a.0, a.1, b.0, b.1);
                }
            }
            Mark::Reminders => {
                ring();
                let (dome, body, rim, clapper) = (at(0.36, 0.27), at(0.36, 0.41), at(0.30, 0.56), at(0.44, 0.63));
                GdipFillPie(g, fill, dome.0, dome.1, s * 0.28, s * 0.28, 180.0, 180.0);
                GdipFillRectangle(g, fill, body.0, body.1 - 0.5, s * 0.28, s * 0.16 + 0.5);
                GdipFillRectangle(g, fill, rim.0, rim.1, s * 0.40, s * 0.07);
                GdipFillPie(g, fill, clapper.0, clapper.1 - s * 0.03, s * 0.12, s * 0.12, 0.0, 180.0);
            }
        }
        GdipDeleteBrush(fill);
        GdipDeletePen(pen);
    }
}

/// La pastille au centre du rectangle `r`, de côté `s`, dans le contexte de dessin.
pub fn draw(dc: HDC, mark: Mark, r: RECT, s: i32) {
    let mut g: *mut GpGraphics = null_mut();
    // SAFETY: `dc` est le tampon de dessin courant ; le contexte GDI+ est détruit après usage.
    unsafe {
        if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
            paint(g, mark, (r.left + (r.right - r.left - s) / 2) as f32, (r.top + (r.bottom - r.top - s) / 2) as f32, s as f32);
            GdipDeleteGraphics(g);
        }
    }
}

/// La pastille en image à fond transparent, pour un élément de menu ; à détruire par l'appelant (`DeleteObject`).
pub fn bitmap(mark: Mark) -> HBITMAP {
    const S: i32 = 64;
    // SAFETY: la section DIB fournit `S * S` pixels, lus par GDI+ le temps du dessin seulement.
    unsafe {
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: S, biHeight: -S, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits: *mut std::ffi::c_void = null_mut();
        let bmp = CreateDIBSection(null_mut(), &info, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if bmp.is_null() || bits.is_null() {
            return bmp;
        }
        std::ptr::write_bytes(bits as *mut u8, 0, (S * S * 4) as usize);
        let (mut image, mut g): (*mut GpBitmap, *mut GpGraphics) = (null_mut(), null_mut());
        if GdipCreateBitmapFromScan0(S, S, S * 4, PARGB, bits as *const u8, &mut image) == 0 {
            if GdipGetImageGraphicsContext(image as *mut GpImage, &mut g) == 0 {
                paint(g, mark, 0.0, 0.0, S as f32);
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(image as *mut GpImage);
        }
        bmp
    }
}
