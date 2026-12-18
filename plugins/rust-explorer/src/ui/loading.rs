//! A folder that takes time to list: the list is emptied and the status line shows a discreet moving bar until the rows arrive.
use super::*;

thread_local! {
    static SINCE: Cell<Option<u64>> = const { Cell::new(None) }; // GetTickCount64 at the start of the wait
}
const TIMER: usize = 79;

/// Wait begins (`on`) or ends: starts / stops the timer that moves the bar.
pub unsafe fn set_loading(h: HWND, on: bool) {
    if on {
        if SINCE.get().is_none() { SetTimer(h, TIMER, 50, None); }
        SINCE.set(Some(GetTickCount64()));
    } else if SINCE.take().is_some() {
        KillTimer(h, TIMER);
        status_dirty(h);
    }
}

pub fn is_loading() -> bool { SINCE.get().is_some() }

/// Where the moving segment is, from 0 to 1 along the track: back and forth, one trip per 1.4 s.
pub fn marquee() -> Option<(f32, f32)> {
    let t0 = SINCE.get()?;
    let ph = ((unsafe { GetTickCount64() } - t0) % 1400) as f32 / 1400.0;
    let pos = if ph < 0.5 { ph * 2.0 } else { 2.0 - ph * 2.0 };
    Some((pos * 0.7, 0.3)) // start, length (shares of the track)
}

pub fn on_timer(h: HWND, wp: usize) -> bool {
    if wp != TIMER { return false; }
    unsafe { status_dirty(h) };
    true
}
