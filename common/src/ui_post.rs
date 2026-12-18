//! Résultat d'un fil de travail vers le fil d'interface : la valeur voyage dans un `Box` dont le pointeur est le
//! `wParam` (ou le `lParam`) d'un message. L'envoi et la réception sont ici, au même endroit, avec une seule règle de
//! propriété : le récepteur reprend le `Box` avec `take`, une fois ; si l'envoi échoue (fenêtre détruite), la valeur est libérée ici.
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::PostMessageW};

/// Poste `msg` avec `v` dans le `wParam`. `false` si la fenêtre n'existe plus (la valeur est alors libérée).
pub fn post<T: Send + 'static>(hwnd: HWND, msg: u32, v: T) -> bool {
    let raw = Box::into_raw(Box::new(v)) as usize;
    // SAFETY: Windows valide le handle ; `raw` est un pointeur de Box valide.
    let ok = unsafe { PostMessageW(hwnd, msg, raw, 0) } != 0;
    if !ok {
        // SAFETY: le message n'est pas parti, personne d'autre ne détient `raw`.
        drop(unsafe { Box::from_raw(raw as *mut T) });
    }
    ok
}

/// Comme `post`, la valeur dans le `lParam`.
pub fn post_lp<T: Send + 'static>(hwnd: HWND, msg: u32, v: T) -> bool {
    let raw = Box::into_raw(Box::new(v)) as isize;
    // SAFETY: idem `post`.
    let ok = unsafe { PostMessageW(hwnd, msg, 0, raw) } != 0;
    if !ok {
        // SAFETY: idem `post`.
        drop(unsafe { Box::from_raw(raw as *mut T) });
    }
    ok
}

/// Reprend la valeur d'un message posté par `post` / `post_lp` avec le même type `T`.
///
/// # Safety
/// `raw` est le `wParam` (ou le `lParam`) d'un message envoyé par `post` / `post_lp::<T>`, et n'a pas déjà été repris.
pub unsafe fn take<T>(raw: usize) -> T {
    // SAFETY: garanti par l'appelant.
    *unsafe { Box::from_raw(raw as *mut T) }
}

#[cfg(test)]
mod tests {
    use std::sync::{Arc, atomic::{AtomicUsize, Ordering::SeqCst}};

    struct Counted(Arc<AtomicUsize>);
    impl Drop for Counted {
        fn drop(&mut self) { self.0.fetch_add(1, SeqCst); }
    }

    #[test]
    fn a_post_to_a_dead_window_frees_the_value_here() {
        let drops = Arc::new(AtomicUsize::new(0));
        assert!(!super::post(1usize as _, 0x8001, Counted(drops.clone())));
        assert!(!super::post_lp(1usize as _, 0x8001, Counted(drops.clone())));
        assert_eq!(drops.load(SeqCst), 2);
    }

    #[test]
    fn take_gives_back_what_was_boxed() {
        let raw = Box::into_raw(Box::new(String::from("ok"))) as usize;
        assert_eq!(unsafe { super::take::<String>(raw) }, "ok");
    }
}
