//! Code shared by the Oxyde programs: registry, services, journal, style, processes. The interface is French only.
// HWND/HDC/HMENU are opaque handles that Windows validates itself, never dereferenced here: making every window helper `unsafe` would add
// hundreds of call-site blocks without any safety gain.
#![allow(clippy::not_unsafe_ptr_arg_deref)]
use std::path::PathBuf;

pub mod atomic;
pub mod cloudpath;
pub mod cmenu;
pub mod contract;
pub mod design;
pub mod dpi;
pub mod dialog;
pub mod exec;
pub mod fg;
pub mod fmt;
pub mod guard;
pub mod frame;
pub mod imgview;
pub mod journal;
pub mod launch;
pub mod modcfg;
pub mod paths;
pub mod popup;
pub mod proc;
pub mod reg;
pub mod search;
pub mod settings;
pub mod style;
pub mod ui_post;
pub mod svc;
pub mod thumbstore;
pub mod win;
pub mod wstr;

/// Console programs print French, and Rust writes UTF-8: a console decodes those bytes with its output code page,
/// which is 936 on a Chinese Windows, so every non-ASCII line would come out as noise. Switch this window's output code
/// page to UTF-8. A pipe or a file is left alone: another program reads those bytes as UTF-8 anyway (a pipe reader decodes UTF-8).
pub fn utf8_console() {
    use windows_sys::Win32::System::Console::{GetConsoleMode, GetStdHandle, SetConsoleOutputCP, STD_OUTPUT_HANDLE};
    unsafe {
        let h = GetStdHandle(STD_OUTPUT_HANDLE);
        let mut mode = 0u32;
        if !h.is_null() && h != windows_sys::Win32::Foundation::INVALID_HANDLE_VALUE && GetConsoleMode(h, &mut mode) != 0 {
            SetConsoleOutputCP(65001);
        }
    }
}

/// The installed rust-explorer.
pub fn file_manager() -> Option<PathBuf> {
    std::env::var_os("ProgramFiles").map(|pf| PathBuf::from(pf).join(r"rust-explorer\rust-explorer.exe")).filter(|p| p.is_file())
}

/// "Show in folder": opens `path`'s folder with the file selected in the installed rust-explorer, else in Windows Explorer.
pub fn reveal(path: &str) {
    use std::os::windows::process::CommandExt;
    let _ = match file_manager() {
        Some(rx) => exec::gui_command(rx).raw_arg(format!("/select,\"{path}\"")).spawn(),
        None => exec::gui_command("explorer.exe").raw_arg(format!("/select,\"{path}\"")).spawn(),
    };
}
