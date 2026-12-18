//! Nom et place libre des disques du volet de gauche. Les lire réveille le disque (clé USB, lecteur qui s'endort) : le
//! volet affiche la dernière valeur connue, un thread relit, et la fenêtre reconstruit le volet si quelque chose a changé.
use super::*;
use oxyde_common::guard::LockExt;
use std::sync::{Mutex, atomic::{AtomicBool, Ordering::SeqCst}};

#[derive(Clone, PartialEq, Debug)]
pub(crate) struct Info { pub(crate) label: String, pub(crate) cap: Option<(u64, u64)> }

static CACHE: Mutex<Option<HashMap<char, Info>>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

pub(crate) fn cached(letter: char) -> Info {
    CACHE.lock_safe().as_ref().and_then(|m| m.get(&letter).cloned()).unwrap_or(Info { label: String::new(), cap: None })
}

/// Vrai si `new` mérite de refaire le volet : un autre nom, ou une place libre qui a bougé de plus de 1 % de la capacité
/// (sans ce seuil, chaque relecture trouverait quelques octets de différence et le volet se reconstruirait sans fin).
fn changed(old: &Info, new: &Info) -> bool {
    if old.label != new.label { return true; }
    match (old.cap, new.cap) {
        (Some((f0, t0)), Some((f1, t1))) => t0 != t1 || f0.abs_diff(f1) > t1 / 100,
        (a, b) => a != b,
    }
}

fn read(letter: char) -> Info {
    use windows_sys::Win32::Storage::FileSystem::{GetDiskFreeSpaceExW, GetVolumeInformationW};
    let root = w(&format!("{letter}:\\"));
    let mut label = [0u16; 64];
    let ok = unsafe { GetVolumeInformationW(root.as_ptr(), label.as_mut_ptr(), 64, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), 0) };
    let (mut free, mut total) = (0u64, 0u64);
    let cap = unsafe { GetDiskFreeSpaceExW(root.as_ptr(), &mut free, &mut total, ptr::null_mut()) } != 0 && total > 0;
    Info { label: if ok != 0 { wstr(label.as_ptr()) } else { String::new() }, cap: cap.then_some((free, total)) }
}

/// Relit les disques `letters` en arrière-plan ; `main` reçoit WM_DRIVES si une valeur affichée a changé.
pub(crate) fn refresh(main: HWND, letters: Vec<char>) {
    if letters.is_empty() || RUNNING.swap(true, SeqCst) { return; }
    let hw = main as isize;
    let started = oxyde_common::guard::spawn("rx", "drives#1", move || {
        crate::background_thread();
        crate::guard("drives", || {
            let mut any = false;
            for l in letters {
                let new = read(l);
                let mut c = CACHE.lock_safe();
                let m = c.get_or_insert_with(Default::default);
                if m.get(&l).is_none_or(|old| changed(old, &new)) { m.insert(l, new); any = true; }
            }
            if any { unsafe { windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hw as HWND, crate::WM_DRIVES, 0, 0) }; }
        });
        RUNNING.store(false, SeqCst);
    });
    if started.is_err() { RUNNING.store(false, SeqCst); }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn i(l: &str, cap: Option<(u64, u64)>) -> Info { Info { label: l.into(), cap } }

    #[test]
    fn small_free_space_drift_does_not_rebuild() {
        assert!(!changed(&i("Data", Some((500, 1000))), &i("Data", Some((495, 1000)))));
        assert!(changed(&i("Data", Some((500, 1000))), &i("Data", Some((400, 1000)))));
        assert!(changed(&i("", None), &i("Data", None)));
        assert!(changed(&i("Data", None), &i("Data", Some((1, 2)))));
    }
}
