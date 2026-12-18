//! `rust-explorer --repair` / `--guard`: a Windows update can reset the verbs (folders, drives, the File Explorer window itself) to Explorer's own. A task runs
//! this at every sign-in, and every normal start does it too: the verbs go back to this program, nothing else is touched.
use oxyde_common::reg;
use std::env;


/// True only for the installed copy (Program Files\rust-explorer): a copy run from a build folder never takes the verbs.
fn installed_copy() -> Option<String> {
    let exe = env::current_exe().ok()?;
    let dir = exe.parent()?.file_name()?.to_string_lossy().to_lowercase();
    (dir == "rust-explorer" && exe.file_name()?.to_string_lossy().eq_ignore_ascii_case(oxyde_common::contract::EXPLORER_EXE)).then(|| exe.to_string_lossy().into_owned())
}

pub fn run() {
    let Some(exe) = installed_copy() else { return };
    for k in oxyde_common::contract::EXPLORER_VERBS {
        let want = oxyde_common::contract::explorer_verb_command(&exe, k);
        let c = format!(r"{k}\command");
        // a verb that is not ours is another program's own choice only when it was not ours before: the module is on, so it is ours
        if reg::get_text(&c, "").as_deref() != Some(want.as_str()) {
            reg::set_text(&c, "", 1, &want);
        }
        // DelegateExecute set = Windows ignores the command and uses Explorer's built-in handler
        if reg::get_text(&c, "DelegateExecute").is_none_or(|v| !v.is_empty()) {
            reg::set_text(&c, "DelegateExecute", 1, "");
        }
    }
}

/// `rust-explorer --guard`: stays in memory (a few MB, no window). It puts the folder verbs back now and every ten minutes, and
/// sends Win+E to this file manager (kept besides the File Explorer window verb: a Windows update can reset that one between two checks).
pub fn guard() {
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Foundation::{ERROR_ALREADY_EXISTS, GetLastError},
        System::{LibraryLoader::GetModuleHandleW, Threading::CreateMutexW},
        UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
    };
    unsafe extern "system" fn hook(code: i32, wp: usize, lp: isize) -> isize {
        unsafe {
            if code == HC_ACTION as i32 {
                let k = &*(lp as *const KBDLLHOOKSTRUCT);
                let down = |vk: VIRTUAL_KEY| GetAsyncKeyState(vk as i32) as u16 & 0x8000 != 0;
                let win = down(VK_LWIN) || down(VK_RWIN);
                if k.vkCode == b'E' as u32 && win && !down(VK_CONTROL) && !down(VK_MENU) && !down(VK_SHIFT) && k.flags & LLKHF_INJECTED == 0 {
                    if wp as u32 == WM_KEYDOWN {
                        if let Some(exe) = installed_copy() {
                            let _ = oxyde_common::exec::gui_command(exe).spawn();
                        }
                        // the Windows key goes up with nothing typed in between: the Start menu would open. A neutral key in between.
                        let mut i: [INPUT; 2] = std::mem::zeroed();
                        for (n, up) in [false, true].into_iter().enumerate() {
                            i[n].r#type = INPUT_KEYBOARD;
                            i[n].Anonymous.ki = KEYBDINPUT { wVk: 0xFF, wScan: 0, dwFlags: if up { KEYEVENTF_KEYUP } else { 0 }, time: 0, dwExtraInfo: 0 };
                        }
                        SendInput(2, i.as_ptr(), size_of::<INPUT>() as i32);
                    }
                    return 1;
                }
            }
            CallNextHookEx(null_mut(), code, wp, lp)
        }
    }
    unsafe {
        let name: Vec<u16> = "Oxyde.Explorer.Guard".encode_utf16().chain([0]).collect();
        let m = CreateMutexW(null(), 0, name.as_ptr());
        if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS || installed_copy().is_none() {
            return;
        }
        run();
        SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook), GetModuleHandleW(null()) as _, 0);
        crate::takeover::install();
        let again = SetTimer(null_mut(), 0, 600_000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            // (le gardien a d'autres minuteries : seules les dix minutes relisent le registre)
            if msg.message == WM_TIMER && msg.wParam == again {
                run();
            }
            DispatchMessageW(&msg);
        }
    }
}
