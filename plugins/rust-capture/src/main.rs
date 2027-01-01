//! Capture d'écran Oxyde : un petit programme résident (icône dans la zone de notification) qui remplace l'outil de capture de
//! Windows. Clic gauche sur l'icône, Impression écran ou Win+Maj+S : l'écran se fige, on trace une zone, puis Copier ou
//! Enregistrer. Rien n'est jamais envoyé en ligne : l'image va dans le presse-papiers ou dans Images\Captures d'écran.
//!
//!   capture.exe               sélection de zone (démarre le programme résident au besoin) : le raccourci du menu Démarrer
//!   capture.exe --background  programme résident seul, sans rien montrer (ouverture de session, installation)
//!   capture.exe --now         comme sans argument, mais sans attendre que le menu Démarrer se referme
//!   capture.exe --screen      capture l'écran entier ; --window : la fenêtre active
#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
mod edit;
mod overlay;
mod shot;

use oxyde_common::{design::icon as ic, guard::ResultExt};
use std::ptr::{null, null_mut};
use windows_sys::Win32::{
    Foundation::*,
    System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
    UI::{
        Input::KeyboardAndMouse::*,
        Shell::*,
        WindowsAndMessaging::*,
    },
};

pub(crate) const HOST_CLASS: &str = oxyde_common::contract::CAPTURE_HOST_CLASS;
pub(crate) const WM_TRAY: u32 = WM_APP + 1;
/// wp: 0 zone, 1 écran entier, 2 fenêtre active, 3 ouvrir le dossier des captures. Envoyé par le clavier, l'icône, l'application.
pub(crate) const WM_TRIGGER: u32 = oxyde_common::contract::WM_CAPTURE_TRIGGER;
/// Le fil d'enregistrement a fini : lparam = Box<String>, le texte de la bulle.
pub(crate) const WM_SAVED: u32 = WM_APP + 3;

pub(crate) use oxyde_common::wstr::wide as w;

/// La dernière capture enregistrée : un clic sur la bulle l'ouvre dans Pixel.
pub(crate) static LAST: std::sync::Mutex<Option<std::path::PathBuf>> = std::sync::Mutex::new(None);

const NIN_BALLOONUSERCLICK: u32 = WM_USER + 5;
/// Minuterie : reposer l'icône que la zone de notification n'a pas prise.
const T_TRAY: usize = 1;

/// Ouvre la dernière capture avec Pixel (sinon le programme d'images par défaut).
unsafe fn open_last() {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let Some(p) = LAST.lock().ok().and_then(|l| l.clone()) else { return };
    let pf = std::env::var_os("ProgramFiles").map(std::path::PathBuf::from).unwrap_or_default();
    let photos = pf.join(r"oxyde-photos\oxyde-photos.exe");
    let q = format!("\"{}\"", p.display());
    if photos.is_file() {
        ShellExecuteW(null_mut(), w("open").as_ptr(), w(&photos.to_string_lossy()).as_ptr(), w(&q).as_ptr(), null(), SW_SHOWNORMAL);
    } else {
        ShellExecuteW(null_mut(), w("open").as_ptr(), w(&p.to_string_lossy()).as_ptr(), null(), null(), SW_SHOWNORMAL);
    }
}

pub(crate) unsafe fn balloon(host: HWND, text: &str) {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = host;
    d.uID = 1;
    d.uFlags = NIF_INFO;
    for (i, c) in w("Oxyde Snap").iter().take(63).enumerate() { d.szInfoTitle[i] = *c; }
    for (i, c) in w(text).iter().take(255).enumerate() { d.szInfo[i] = *c; }
    Shell_NotifyIconW(NIM_MODIFY, &d);
}

/// Pose l'icône ; à l'ouverture de session, l'Explorateur est parfois trop occupé pour la prendre : on réessaie.
unsafe fn tray_add(h: HWND) {
    let mut d: NOTIFYICONDATAW = std::mem::zeroed();
    d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
    d.hWnd = h;
    d.uID = 1;
    d.uFlags = NIF_ICON | NIF_MESSAGE | NIF_TIP;
    d.uCallbackMessage = WM_TRAY;
    d.hIcon = oxyde_common::win::tray_icon();
    for (i, c) in w("Oxyde Snap (Impr. écran)").iter().enumerate() { d.szTip[i] = *c; }
    // l'ajout échoue aussi quand l'icône est déjà là (« TaskbarCreated » suit également un changement d'échelle)
    if Shell_NotifyIconW(NIM_ADD, &d) != 0 || Shell_NotifyIconW(NIM_MODIFY, &d) != 0 {
        KillTimer(h, T_TRAY);
    } else {
        SetTimer(h, T_TRAY, 5000, None);
    }
}

unsafe fn tray_menu(h: HWND) -> i32 {
    let m = CreatePopupMenu();
    for (id, label) in [(1, "Capturer une zone"), (2, "Capturer l'écran entier"), (3, "Capturer la fenêtre active"), (4, "Ouvrir le dossier des captures"), (5, "Quitter")] {
        AppendMenuW(m, MF_STRING, id, w(label).as_ptr());
    }
    oxyde_common::cmenu::glyphs(&[(1, ic::CAMERA), (2, ic::FULLSCREEN), (3, ic::APPS), (4, ic::FOLDER_OPEN), (5, ic::CLOSE)]);
    let mut pt = POINT { x: 0, y: 0 };
    GetCursorPos(&mut pt);
    SetForegroundWindow(h);
    let id = oxyde_common::cmenu::track(h, m, pt, &|_, _, _| {});
    DestroyMenu(m);
    id
}

unsafe fn trigger(h: HWND, mode: usize) {
    if overlay::active() {
        return;
    }
    match mode {
        0 => overlay::start(h, None),
        1 => overlay::start(h, Some(shot::Target::Screen)),
        2 => overlay::start(h, Some(shot::Target::Window(GetForegroundWindow()))),
        3 => shot::open_folder(),
        _ => {}
    }
}

unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == oxyde_common::style::msg() {
        oxyde_common::style::reload();
        return 0;
    }
    static CREATED: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
    if m != 0 && m == CREATED.load(std::sync::atomic::Ordering::Relaxed) {
        tray_add(h); // l'Explorateur a redémarré : l'icône a disparu
        return 0;
    }
    match m {
        WM_CREATE => {
            CREATED.store(RegisterWindowMessageW(w("TaskbarCreated").as_ptr()), std::sync::atomic::Ordering::Relaxed);
            tray_add(h);
            0
        }
        WM_TIMER if wp == T_TRAY => {
            tray_add(h);
            0
        }
        WM_TRAY => {
            match lp as u32 {
                NIN_BALLOONUSERCLICK => open_last(),
                WM_LBUTTONUP => trigger(h, 0),
                WM_RBUTTONUP => match tray_menu(h) {
                    1 => trigger(h, 0),
                    2 => trigger(h, 1),
                    3 => {
                        // le menu vient de se fermer : la fenêtre « active » est celle d'avant, pas la nôtre
                        trigger(h, 2)
                    }
                    4 => trigger(h, 3),
                    5 => {
                        DestroyWindow(h);
                    }
                    _ => {}
                },
                _ => {}
            }
            0
        }
        WM_TRIGGER => {
            trigger(h, wp);
            0
        }
        WM_SAVED => {
            // SAFETY: lparam vient de `post_lp::<String>` dans le fil d'enregistrement, reçu une seule fois
            let text = unsafe { oxyde_common::ui_post::take::<String>(lp as usize) };
            balloon(h, &text);
            0
        }
        WM_DESTROY => {
            let mut d: NOTIFYICONDATAW = std::mem::zeroed();
            d.cbSize = size_of::<NOTIFYICONDATAW>() as u32;
            d.hWnd = h;
            d.uID = 1;
            Shell_NotifyIconW(NIM_DELETE, &d);
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Le crochet clavier : Impr. écran (zone), Ctrl+Impr. écran (écran entier), Alt+Impr. écran (fenêtre), Win+Maj+S (zone).
mod keys {
    use super::*;
    use std::sync::atomic::{AtomicIsize, Ordering::Relaxed};

    static HOST: AtomicIsize = AtomicIsize::new(0);

    pub fn install(host: HWND) {
        HOST.store(host as isize, Relaxed);
        // sur son propre fil : Windows retire, sans prévenir, un crochet dont le fil tarde à répondre (copie d'un grand écran,
        // presse-papiers occupé), et Impr. écran resterait muette jusqu'au redémarrage du programme
        oxyde_common::guard::spawn("rust-capture", "clavier", || unsafe {
            if SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()) as _, 0).is_null() {
                oxyde_common::guard::crash_log("rust-capture", "crochet clavier refusé : Impr. écran ne répondra pas");
            }
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {}
        })
        .log_err("rust-capture", "fil du clavier");
    }

    unsafe extern "system" fn hook(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code == HC_ACTION as i32 {
            let k = &*(lp as *const KBDLLHOOKSTRUCT);
            if k.flags & LLKHF_INJECTED == 0 {
                let down = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0;
                let (win, shift, ctrl, alt) = (down(VK_LWIN) || down(VK_RWIN), down(VK_SHIFT), down(VK_CONTROL), down(VK_MENU));
                let mode = if k.vkCode == VK_SNAPSHOT as u32 && !win && !shift {
                    Some(if alt { 2 } else if ctrl { 1 } else { 0 })
                } else if k.vkCode == b'S' as u32 && win && shift && !ctrl && !alt {
                    Some(0)
                } else {
                    None
                };
                if let Some(mode) = mode {
                    if matches!(wp as u32, WM_KEYDOWN | WM_SYSKEYDOWN) {
                        PostMessageW(HOST.load(Relaxed) as HWND, WM_TRIGGER, mode, 0);
                        if win {
                            // la touche Windows se relève sans autre touche entre-temps : le menu Démarrer s'ouvrirait
                            let mut i: [INPUT; 2] = std::mem::zeroed();
                            for (n, up) in [false, true].into_iter().enumerate() {
                                i[n].r#type = INPUT_KEYBOARD;
                                i[n].Anonymous.ki = KEYBDINPUT { wVk: 0xFF, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
                            }
                            SendInput(2, i.as_ptr(), size_of::<INPUT>() as i32);
                        }
                    }
                    return 1;
                }
            }
        }
        CallNextHookEx(null_mut(), code, wp, lp)
    }
}

/// La capture que demande la ligne de commande (les valeurs de `WM_TRIGGER`) ; `None` : rester en arrière-plan.
fn asked(args: &[String]) -> Option<usize> {
    if args.iter().any(|a| a == oxyde_common::contract::BACKGROUND) {
        return None;
    }
    let named = args.iter().find_map(|a| match a.as_str() {
        "--screen" => Some(1),
        "--window" => Some(2),
        _ => None,
    });
    Some(named.unwrap_or(0))
}

/// Transmet la demande au programme déjà lancé ; `false` s'il n'a pas de fenêtre ou la refuse.
unsafe fn tell_running(want: Option<usize>) -> bool {
    let h = FindWindowW(w(HOST_CLASS).as_ptr(), null());
    if h.is_null() {
        return false;
    }
    let Some(mode) = want else { return true };
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    AllowSetForegroundWindow(pid);
    PostMessageW(h, WM_TRIGGER, mode, 0) != 0
}

/// `true` : ce processus devient le programme résident ; `false` : il y en a un, à qui la demande est passée.
unsafe fn become_resident(want: Option<usize>) -> bool {
    let name = w("Oxyde.Capture.Instance");
    // l'autre peut être en train de démarrer (pas encore de fenêtre) ou de se fermer : on insiste trois secondes
    for _ in 0..30 {
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if !matches!(GetLastError(), ERROR_ALREADY_EXISTS | ERROR_ACCESS_DENIED) {
            return true; // le mutex reste ouvert jusqu'à la fin du processus
        }
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
        if tell_running(want) {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    if want.is_some() {
        oxyde_common::dialog::alert(null_mut(), "Oxyde Snap", "Snap est déjà ouvert mais ne répond pas.");
    }
    false
}

fn main() {
    oxyde_common::guard::install_panic_hook("capture");
    unsafe {
        let args: Vec<String> = std::env::args().skip(1).collect();
        let want = asked(&args);
        if std::env::var_os("OXYDE_PREVIEW").is_some() {
            // aperçu : un faux écran et une zone choisie d'avance, ni crochet clavier ni icône
            let inst = GetModuleHandleW(null());
            overlay::start(null_mut(), None);
            let _ = inst;
            let mut msg: MSG = std::mem::zeroed();
            while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
            return;
        }
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(-4isize as _); // en plus du manifeste
        if args.is_empty() {
            // lancé du menu Démarrer ou de la recherche : le temps qu'ils se referment, sinon ils seraient sur l'image
            std::thread::sleep(std::time::Duration::from_millis(400));
        }
        if !become_resident(want) {
            return;
        }
        let inst = oxyde_common::win::Class::new(HOST_CLASS, Some(host_proc)).register();
        let class = w(HOST_CLASS);
        let host = CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), w("Oxyde Snap").as_ptr(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), inst, null());
        keys::install(host);
        if let Some(m) = want {
            PostMessageW(host, WM_TRIGGER, m, 0);
        }
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn started_by_hand_it_captures_and_at_logon_it_stays_quiet() {
        let asked = |a: &[&str]| super::asked(&a.iter().map(|x| x.to_string()).collect::<Vec<_>>());
        assert_eq!(asked(&[]), Some(0));
        assert_eq!(asked(&["--region"]), Some(0));
        assert_eq!(asked(&["--screen"]), Some(1));
        assert_eq!(asked(&["--window"]), Some(2));
        assert_eq!(asked(&["--background"]), None);
    }
}
