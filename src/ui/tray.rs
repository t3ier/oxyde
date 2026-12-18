//! Oxyde reste dans la zone de notification : la croix cache la fenêtre, l'icône la rouvre, « Quitter » arrête le programme.
//! Un second lancement rouvre la fenêtre de celui qui tourne ; une mise à jour le fait quitter avant de démarrer la nouvelle copie.
use super::*;
use std::sync::OnceLock;
use windows_sys::Win32::UI::Shell::{NIF_ICON, NIF_MESSAGE, NIF_TIP, NIM_ADD, NIM_DELETE, NOTIFYICONDATAW, Shell_NotifyIconW};

const WM_TRAY: u32 = WM_APP + 4;
const CLASS: &str = "Oxyde";

/// Vrai dans l'application installée (ni l'écran d'installation ni l'aperçu ne restent en veille).
static RESIDENT: AtomicBool = AtomicBool::new(false);

/// Ce que fait la croix de la fenêtre.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Close {
    Ignore,
    Hide,
    Quit,
}

pub(crate) fn on_close(resident: bool, busy: bool) -> Close {
    match (busy, resident) {
        (true, _) => Close::Ignore, // fermer au milieu d'une installation laisserait le système à moitié modifié
        (false, true) => Close::Hide,
        (false, false) => Close::Quit,
    }
}

/// La page demandée par un second lancement, dans le wparam du message « afficher » : 0 = la page en cours.
pub(crate) fn page_code(p: Option<StartPage>) -> usize {
    match p {
        None => 0,
        Some(StartPage::Home) => 1,
        Some(StartPage::Settings) => 2,
        Some(StartPage::Module(slug)) => PLUGINS.iter().position(|x| x.slug == slug).map_or(1, |i| 3 + i),
    }
}

pub(crate) fn page_of(code: usize) -> Option<Page> {
    match code {
        0 => None,
        1 => Some(Page::Home),
        2 => Some(Page::Settings),
        n => Some(if n - 3 < PLUGINS.len() { Page::Module(n - 3) } else { Page::Home }),
    }
}

/// Messages enregistrés : afficher la fenêtre, quitter, et celui que le shell diffuse quand la barre des tâches renaît.
fn msgs() -> [u32; 3] {
    static M: OnceLock<[u32; 3]> = OnceLock::new();
    *M.get_or_init(|| ["OxydeAfficher", "OxydeQuitter", "TaskbarCreated"].map(|n| unsafe { RegisterWindowMessageW(wide(n).as_ptr()) }))
}

unsafe fn icon_data(hwnd: HWND) -> NOTIFYICONDATAW {
    let mut d: NOTIFYICONDATAW = zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = hwnd;
    d.uID = 1;
    d
}

unsafe fn add(hwnd: HWND) {
    let mut d = icon_data(hwnd);
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = oxyde_common::win::tray_icon();
    for (i, c) in wide("Oxyde").iter().enumerate() {
        d.szTip[i] = *c;
    }
    Shell_NotifyIconW(NIM_ADD, &d);
}

/// À appeler une fois la fenêtre de l'application créée.
pub(crate) unsafe fn install(hwnd: HWND) {
    RESIDENT.store(true, Relaxed);
    add(hwnd);
}

unsafe fn reveal(hwnd: HWND, page: Option<Page>) {
    if let Some(p) = page
        && !BUSY.load(Relaxed)
        && DIALOG.with_borrow(|d| d.is_none())
    {
        go(p);
    }
    ShowWindow(hwnd, if IsIconic(hwnd) != 0 { SW_RESTORE } else { SW_SHOW });
    SetForegroundWindow(hwnd);
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn menu(hwnd: HWND) -> i32 {
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, wide("Ouvrir Oxyde").as_ptr());
    AppendMenuW(m, if BUSY.load(Relaxed) { MF_STRING | MF_GRAYED } else { MF_STRING }, 2, wide("Quitter").as_ptr());
    oxyde_common::cmenu::glyphs(&[(1, icon::HOME), (2, icon::CLOSE)]);
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(hwnd); // sans cela le menu ne se ferme pas au clic ailleurs
    let id = oxyde_common::cmenu::track(hwnd, m, pt, &|_, _, _| {});
    DestroyMenu(m);
    id
}

/// Les messages de la veille ; None : la procédure de la fenêtre traite le message comme avant.
pub(crate) unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if !RESIDENT.load(Relaxed) {
        return None;
    }
    let [show, quit, taskbar] = msgs();
    let busy = BUSY.load(Relaxed);
    match msg {
        m if m == show => reveal(hwnd, page_of(wp)),
        m if m == quit || (m == WM_TRAY && lp as u32 == WM_RBUTTONUP) => {
            let choice = if m == quit { 2 } else { menu(hwnd) };
            match choice {
                1 => reveal(hwnd, None),
                2 if !busy => {
                    DestroyWindow(hwnd);
                }
                _ => {}
            }
        }
        m if m == taskbar => add(hwnd),
        WM_TRAY if matches!(lp as u32, WM_LBUTTONUP | WM_LBUTTONDBLCLK) => reveal(hwnd, None),
        WM_TRAY => {}
        WM_CLOSE if on_close(true, busy) == Close::Hide => {
            ShowWindow(hwnd, SW_HIDE);
        }
        WM_DESTROY => {
            Shell_NotifyIconW(NIM_DELETE, &icon_data(hwnd));
            return None;
        }
        _ => return None,
    }
    Some(1)
}

/// Les fenêtres d'Oxyde des autres processus.
unsafe fn others() -> Vec<(HWND, u32)> {
    let (class, mut out, mut h) = (wide(CLASS), Vec::new(), null_mut());
    loop {
        h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
        if h.is_null() {
            return out;
        }
        let mut pid = 0;
        GetWindowThreadProcessId(h, &mut pid);
        if pid != std::process::id() {
            out.push((h, pid));
        }
    }
}

unsafe fn ask(h: HWND, msg: u32, wp: WPARAM) -> bool {
    let mut answer = 0usize;
    SendMessageTimeoutW(h, msg, wp, 0, SMTO_ABORTIFHUNG, 2000, &mut answer) != 0 && answer == 1
}

/// Un Oxyde tourne déjà (peut-être caché) : sa fenêtre revient, sur `page` si elle est donnée. Vrai : ce lancement n'a plus rien à faire.
pub(crate) fn hand_over(page: Option<StartPage>) -> bool {
    unsafe {
        others().into_iter().any(|(h, pid)| {
            AllowSetForegroundWindow(pid); // c'est ce lancement que l'utilisateur vient de faire : lui seul peut céder le premier plan
            ask(h, msgs()[0], page_code(page))
        })
    }
}

/// Avant de démarrer la copie mise à jour : l'ancienne, restée en veille, quitte (3 s au plus), sinon elle répondrait à sa place.
pub(crate) fn quit_others() {
    let asked: Vec<u32> = unsafe { others().into_iter().filter(|&(h, _)| ask(h, msgs()[1], 0)).map(|(_, pid)| pid).collect() };
    for _ in 0..30 {
        if asked.iter().all(|&pid| oxyde_common::proc::image_path(pid).is_none()) {
            return;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_close_button_hides_the_installed_app_and_never_interrupts_an_installation() {
        assert_eq!(on_close(true, false), Close::Hide);
        assert_eq!(on_close(false, false), Close::Quit, "écran d'installation et aperçu se ferment vraiment");
        assert_eq!(on_close(true, true), Close::Ignore);
        assert_eq!(on_close(false, true), Close::Ignore);
    }

    #[test]
    fn a_second_launch_carries_its_page_to_the_running_window() {
        assert_eq!(page_of(page_code(None)), None);
        assert_eq!(page_of(page_code(Some(StartPage::Home))), Some(Page::Home));
        assert_eq!(page_of(page_code(Some(StartPage::Settings))), Some(Page::Settings));
        for (i, p) in PLUGINS.iter().enumerate().filter(|(_, p)| page_named(p.slug).is_some()) {
            assert_eq!(page_of(page_code(page_named(p.slug))), Some(Page::Module(i)), "{}", p.slug);
        }
        assert_eq!(page_of(3 + PLUGINS.len()), Some(Page::Home), "un code inconnu ne sort pas de la liste");
    }
}
