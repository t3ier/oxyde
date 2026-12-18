//! Garde le dossier ouvert à jour : un fichier créé, renommé, supprimé ou modifié par un autre programme apparaît sans F5.
//! Un seul thread permanent lit les changements du dossier ouvert (`ReadDirectoryChangesW` : Windows donne les noms touchés,
//! la fenêtre ne relit que ceux-là au lieu de tout le dossier) ; une rafale (un téléchargement) donne un seul
//! rafraîchissement, au plus un par seconde. Naviguer ne fait que lui confier un nouveau dossier : aucun thread par dossier.

use oxyde_common::guard::LockExt;
use std::{path::Path, sync::{Mutex, Once, atomic::{AtomicU32, Ordering::Relaxed}}};
use windows_sys::Win32::{Foundation::{CloseHandle, HANDLE, HWND, INVALID_HANDLE_VALUE, WAIT_OBJECT_0}, Storage::FileSystem::{CreateFileW, ReadDirectoryChangesW}, System::{IO::{CancelIoEx, GetOverlappedResult, OVERLAPPED}, Threading::{CreateEventW, INFINITE, SetEvent, WaitForMultipleObjects}}, UI::WindowsAndMessaging::PostMessageW};

/// Fenêtre : « le dossier a changé » (wp = époque de la surveillance qui l'a vu) ; les noms touchés sont dans `take()`.
pub const WM_WATCH: u32 = windows_sys::Win32::UI::WindowsAndMessaging::WM_APP + 21;
static ERA: AtomicU32 = AtomicU32::new(0);

/// FILE_NOTIFY_CHANGE_FILE_NAME | DIR_NAME | ATTRIBUTES | SIZE | LAST_WRITE
const FILTER: u32 = 0x1 | 0x2 | 0x4 | 0x8 | 0x10;
const MERGE_MS: u32 = 400; // laisse la rafale se calmer
const MIN_GAP_MS: u32 = 1000; // cadence maximale
/// Au-delà, relire tout le dossier coûte moins que relire les fichiers un par un.
const MAX_NAMES: usize = 256;
const BUF_BYTES: usize = 16 * 1024;

/// Prochaine consigne du thread : (époque, fenêtre, dossier en UTF-16 ; None = rien à surveiller).
type Order = (u32, usize, Option<Vec<u16>>);
static ORDER: Mutex<Option<Order>> = Mutex::new(None);
static WAKE: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
static THREAD: Once = Once::new();

/// Ce qui a changé depuis le dernier `take` : (tout relire, noms touchés).
static CHANGED: Mutex<(bool, Vec<String>)> = Mutex::new((false, Vec::new()));

/// Ajoute des changements à ceux que la fenêtre n'a pas encore pris ; trop de noms = tout relire.
fn note(all: bool, names: Vec<String>) {
    let mut c = CHANGED.lock_safe();
    c.0 |= all;
    for n in names { if !c.1.contains(&n) { c.1.push(n); } }
    if c.1.len() > MAX_NAMES { c.0 = true; }
    if c.0 { c.1.clear(); }
}

/// Les noms à relire (vide : déjà pris) ; None = relire tout le dossier.
pub fn take() -> Option<Vec<String>> {
    let (all, names) = std::mem::take(&mut *CHANGED.lock_safe());
    (!all).then_some(names)
}

/// Surveille `dir` (remplace la surveillance précédente). Les lieux virtuels (favoris, corbeille, téléphones) ne sont pas des dossiers.
pub fn start(h: HWND, dir: &Path) {
    let era = ERA.fetch_add(1, Relaxed) + 1;
    // l'existence du dossier n'est pas vérifiée ici : sur un partage éteint elle figerait la fenêtre (l'ouverture échouera sur le thread)
    let wide = dir.is_absolute().then(|| dir.to_string_lossy().encode_utf16().chain([0]).collect::<Vec<u16>>());
    *ORDER.lock_safe() = Some((era, h as usize, wide));
    THREAD.call_once(|| {
        // SAFETY: événements anonymes gardés toute la vie du processus (réveil : réarmement automatique ; lecture : manuel, exigé par OVERLAPPED).
        let (ev, io) = unsafe { (CreateEventW(std::ptr::null(), 0, 0, std::ptr::null()), CreateEventW(std::ptr::null(), 1, 0, std::ptr::null())) };
        WAKE.store(ev as isize, Relaxed);
        let (evi, ioi) = (ev as isize, io as isize);
        let _ = oxyde_common::guard::spawn("rx", "watch#1", move || {
            crate::background_thread();
            crate::guard("folder watch", || unsafe { run(evi as HANDLE, ioi as HANDLE) });
        });
    });
    // SAFETY: l'événement vit autant que le processus.
    unsafe { SetEvent(WAKE.load(Relaxed) as HANDLE) };
}

/// Les noms d'un tampon de `FILE_NOTIFY_INFORMATION` (décalage du suivant, action, longueur du nom en octets, nom UTF-16).
/// None = tampon incohérent : tout relire.
fn names_in(buf: &[u8]) -> Option<Vec<String>> {
    let u32_at = |o: usize| buf.get(o..o + 4).map(|b| u32::from_le_bytes([b[0], b[1], b[2], b[3]]) as usize);
    let (mut at, mut out) = (0, Vec::new());
    loop {
        let (next, len) = (u32_at(at)?, u32_at(at + 8)?);
        let name: Vec<u16> = buf.get(at + 12..at + 12 + len)?.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect();
        out.push(String::from_utf16_lossy(&name));
        if next == 0 { return Some(out); }
        at += next;
    }
}

/// Le dossier surveillé : sa poignée, sa lecture en attente et le tampon que Windows remplit.
struct Dir { h: HANDLE, ov: Box<OVERLAPPED>, buf: Box<[u32; BUF_BYTES / 4]>, armed: bool }

impl Dir {
    /// None = dossier non surveillable (droits, lecteur parti) : l'affichage reste manuel.
    unsafe fn open(wide: &[u16], io: HANDLE) -> Option<Dir> {
        // FILE_LIST_DIRECTORY ; partage complet (personne n'est gêné) ; FILE_FLAG_BACKUP_SEMANTICS | FILE_FLAG_OVERLAPPED
        let h = unsafe { CreateFileW(wide.as_ptr(), 0x1, 0x7, std::ptr::null(), 3, 0x0200_0000 | 0x4000_0000, std::ptr::null_mut()) };
        if h.is_null() || h == INVALID_HANDLE_VALUE { return None; }
        // SAFETY: OVERLAPPED est une structure C sans invariant ; tout à zéro est son état initial.
        let mut ov: Box<OVERLAPPED> = Box::new(unsafe { std::mem::zeroed() });
        ov.hEvent = io;
        let mut d = Dir { h, ov, buf: Box::new([0; BUF_BYTES / 4]), armed: false };
        if unsafe { d.arm() } { Some(d) } else { unsafe { d.close() }; None }
    }

    /// Lance la lecture suivante ; faux = le dossier n'est plus lisible (supprimé, lecteur retiré).
    unsafe fn arm(&mut self) -> bool {
        // SAFETY: tampon et OVERLAPPED vivent dans des Box jusqu'à `close`, qui attend la fin de la lecture.
        self.armed = unsafe { ReadDirectoryChangesW(self.h, self.buf.as_mut_ptr().cast(), BUF_BYTES as u32, 0, FILTER, std::ptr::null_mut(), &mut *self.ov, None) } != 0;
        self.armed
    }

    /// La lecture terminée : ses noms dans `names`, ou `all` quand Windows n'a pas pu les garder (tampon débordé).
    unsafe fn collect(&mut self, all: &mut bool, names: &mut Vec<String>) {
        let mut n = 0u32;
        let ok = unsafe { GetOverlappedResult(self.h, &*self.ov, &mut n, 0) } != 0;
        self.armed = false;
        // SAFETY: Windows a écrit `n` octets (≤ BUF_BYTES) dans le tampon.
        let bytes = unsafe { std::slice::from_raw_parts(self.buf.as_ptr().cast::<u8>(), (n as usize).min(BUF_BYTES)) };
        match names_in(bytes).filter(|_| ok && n > 0) {
            Some(v) => names.extend(v),
            None => *all = true,
        }
    }

    unsafe fn close(mut self) {
        if self.armed {
            let mut n = 0u32;
            // SAFETY: la lecture annulée doit être finie avant de libérer le tampon et l'OVERLAPPED qu'elle utilise.
            unsafe { CancelIoEx(self.h, &*self.ov); GetOverlappedResult(self.h, &*self.ov, &mut n, 1); }
            self.armed = false;
        }
        unsafe { CloseHandle(self.h) };
    }
}

/// Le thread : prend la dernière consigne, puis attend un changement du dossier ou une nouvelle consigne.
unsafe fn run(ev: HANDLE, io: HANDLE) {
    let (mut cur, mut era, mut hw): (Option<Dir>, u32, usize) = (None, 0, 0);
    loop {
        if let Some((e, h, wide)) = ORDER.lock_safe().take() {
            if let Some(d) = cur.take() { unsafe { d.close() }; }
            (era, hw) = (e, h);
            *CHANGED.lock_safe() = Default::default();
            cur = wide.and_then(|w| unsafe { Dir::open(&w, io) });
        }
        let Some(d) = cur.as_mut() else {
            unsafe { WaitForMultipleObjects(1, &ev, 0, INFINITE) };
            continue;
        };
        if unsafe { WaitForMultipleObjects(2, [io, ev].as_ptr(), 0, INFINITE) } != WAIT_OBJECT_0 { continue; } // nouvelle consigne
        // absorbe les changements de la rafale, puis prévient la fenêtre une seule fois
        let (mut all, mut names, mut ordered, mut gone) = (false, Vec::new(), false, false);
        for _ in 0..8 { // (une écriture sans fin ne doit pas repousser indéfiniment le rafraîchissement)
            unsafe { d.collect(&mut all, &mut names) };
            if !unsafe { d.arm() } { gone = true; break; }
            match unsafe { WaitForMultipleObjects(2, [io, ev].as_ptr(), 0, MERGE_MS) } {
                r if r == WAIT_OBJECT_0 => {}
                r if r == WAIT_OBJECT_0 + 1 => { ordered = true; break; }
                _ => break,
            }
        }
        if gone {
            all = true;
            if let Some(d) = cur.take() { unsafe { d.close() }; }
        }
        if ordered || ERA.load(Relaxed) != era { continue; }
        note(all, names);
        unsafe { PostMessageW(hw as HWND, WM_WATCH, era as usize, 0) };
        // pause qui limite la cadence ; une nouvelle consigne l'interrompt
        unsafe { WaitForMultipleObjects(1, &ev, 0, MIN_GAP_MS) };
    }
}

/// Vrai si ra est la surveillance en cours (un message tardif d'un dossier quitté est ignoré).
pub fn current(era: usize) -> bool { ERA.load(Relaxed) as usize == era }

/// Il n'y a qu'une surveillance par processus : les tests qui la déplacent passent un par un.
#[cfg(test)]
pub(crate) static TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_watch_makes_the_previous_one_stale() {
        let _one = oxyde_common::guard::LockExt::lock_safe(&TEST_LOCK);
        let before = ERA.load(Relaxed) as usize;
        start(std::ptr::null_mut(), Path::new(r"Z:\does\not\exist"));
        assert!(!current(before) && current(before + 1));
    }

    fn entry(next: u32, name: &str) -> Vec<u8> {
        let wide: Vec<u8> = name.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let mut b = [next.to_le_bytes(), 1u32.to_le_bytes(), (wide.len() as u32).to_le_bytes()].concat();
        b.extend(wide);
        b.resize(b.len().next_multiple_of(4), 0);
        b
    }

    #[test]
    fn changed_names_are_read_from_the_notification_buffer() {
        let first = entry(0, "a.txt");
        let mut buf = entry(first.len() as u32, "a.txt");
        buf.extend(entry(0, "été.png"));
        assert_eq!(names_in(&buf), Some(vec!["a.txt".to_string(), "été.png".to_string()]));
        assert_eq!(names_in(&buf[..10]), None, "tampon tronqué : tout relire");
        assert_eq!(names_in(&[]), None);
    }
}
