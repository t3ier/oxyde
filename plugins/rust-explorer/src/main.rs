// rust-explorer [path]  — file manager window (Explorer replacement).
// shortcuts: std::fs listing (not FindFirstFileEx large fetch), icons are extension-based (exe/lnk/ico/url/scr
// per file) and synchronous (thumbnails: one background thread, 96px, no disk cache), internal copy/cut clipboard, silent rename errors,
// search blocks the UI while it waits for the service (no async), the service pipe is admin-only so run as admin,
// drops always land in the current folder (not on a folder row), tabs remember only the folder (no selection/scroll).
// upgrade: each of those one at a time; then register as the folder-open handler.
#![windows_subsystem = "windows"]
use oxyde_common::{design::gab::*, guard::ResultExt};
use std::{cell::RefCell, env, fs, os::windows::fs::MetadataExt, path::{Path, PathBuf}, ptr, sync::atomic::{AtomicBool, AtomicUsize, Ordering::Relaxed}};
use windows_sys::Win32::{Foundation::*, Graphics::Gdi::{GetStockObject, InvalidateRect, ScreenToClient}, System::LibraryLoader::GetModuleHandleW, UI::{Controls::*, Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, SetFocus, VK_CONTROL}, Shell::*, WindowsAndMessaging::*}};

mod jobs; // our own copier (background, progress in the status line)
mod shellwin; // registers the window as a shell window: "Show in folder" from other apps selects the file
mod menu; // the folder's own menu, painted in our colours

mod places; // left pane settings: favourites, pinned libraries, custom order
mod cloud; // OneDrive / Nextcloud / other sync roots and network locations for the left pane
mod ui; // the look: palette, painted tabs / toolbar / address pill / status line, dark theme
mod taskbar; // the taskbar identity: one button for the pinned shortcut and the window
mod precache; // --cache-thumbs: thumbnails of the user's pictures made ahead, on request
mod takeover; // the guard takes over Windows Explorer windows opened on a real folder (explorer.exe <folder>)
mod repair; // --repair: the folder verbs back after a Windows update
mod quicklook; // Space: a floating preview of the selected file (images, text, PDF / Office through the shell's preview handler)
mod watch; // refreshes the open folder when another program changes it
mod net; // a dead file server is told from a live one before Windows tries to open it
mod listcache; // the rows of the last visited folders: going back shows them at once
mod pending; // runs a slow job on a worker and hands its result back later (the listing of a big folder)
mod listing; mod search; mod tabs; mod actions; mod wndproc; // split out of this file: rows, search, tabs, file actions and menus, the window procedure
use {listing::*, search::*, tabs::*, actions::*, wndproc::*};

/// Un fichier de réglage de l'Explorateur dans `%APPDATA%\rust-explorer` (`None` si le profil est introuvable).
pub(crate) fn cfg_file(name: &str) -> Option<PathBuf> { oxyde_common::paths::appdata(Path::new("rust-explorer").join(name)) }
/// Un réglage « marqueur » : le fichier existe ou non.
pub(crate) fn cfg_on(name: &str) -> bool { cfg_file(name).is_some_and(|p| p.exists()) }
/// Where the file manager window was when it last closed: %APPDATA%\rust-explorer\window.txt, `max|normal left top right bottom`
/// (the restored rectangle, so un-maximizing goes back to the size it had).
fn place_file() -> Option<PathBuf> { cfg_file("window.txt") }
fn parse_place(s: &str) -> Option<(bool, RECT)> {
    let mut it = s.split_whitespace();
    let max = match it.next()? { "max" => true, "normal" => false, _ => return None };
    let n: Vec<i32> = it.map(str::parse).collect::<Result<_, _>>().ok()?;
    let [left, top, right, bottom] = n[..] else { return None };
    (right - left >= 200 && bottom - top >= 150).then_some((max, RECT { left, top, right, bottom })) // junk or a collapsed window: default size
}
fn save_place(h: HWND) {
    let mut wp: WINDOWPLACEMENT = unsafe { std::mem::zeroed() };
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    if unsafe { GetWindowPlacement(h, &mut wp) } == 0 { return; }
    let r = wp.rcNormalPosition;
    let Some(f) = place_file() else { return };
    oxyde_common::atomic::save(&f, format!("{} {} {} {} {}", if wp.showCmd == SW_SHOWMAXIMIZED as u32 { "max" } else { "normal" }, r.left, r.top, r.right, r.bottom)).log_err("rust-explorer", "position de la fenêtre");
}
/// Every folder opens sorted by name, A to Z. A folder whose order the user changed (Downloads, newest first) keeps it: one line
/// `column ascending<TAB>folder` each in %APPDATA%\rust-explorer\folder-sorts.txt (columns of sort_rows, 1 = ascending).
fn sorts_file() -> Option<PathBuf> { cfg_file("folder-sorts.txt") }
fn folder_sort(dir: &Path) -> (usize, bool) {
    let key = dir.to_string_lossy().to_lowercase();
    sorts_file().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| t.lines().find_map(|l| {
        let (o, d) = l.split_once('\t')?;
        (d.to_lowercase() == key).then(|| parse_sort(o)).flatten()
    })).unwrap_or((0, true))
}
fn remember_sort(dir: &Path, col: usize, asc: bool) {
    let key = dir.to_string_lossy().to_lowercase();
    let mut lines: Vec<String> = sorts_file().and_then(|f| fs::read_to_string(f).ok()).unwrap_or_default().lines().filter(|l| l.split_once('\t').is_some_and(|(_, d)| d.to_lowercase() != key)).map(String::from).collect();
    if (col, asc) != (0, true) { lines.push(format!("{} {}\t{}", col, asc as u8, dir.display())); }
    let Some(f) = sorts_file() else { return };
    oxyde_common::atomic::save(&f, lines.join("\n")).log_err("rust-explorer", "tri des dossiers");
}
fn parse_sort(s: &str) -> Option<(usize, bool)> {
    let (c, a) = s.trim().split_once(' ')?;
    let c: usize = c.parse().ok()?;
    (c <= 3).then_some((c, a == "1"))
}
/// The saved place, if it is still on a monitor (one may have been unplugged since).
fn saved_place() -> Option<(bool, RECT)> {
    use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONULL, MonitorFromRect};
    let (max, r) = parse_place(&fs::read_to_string(place_file()?).ok()?)?;
    (!unsafe { MonitorFromRect(&r, MONITOR_DEFAULTTONULL) }.is_null()).then_some((max, r))
}

const THUMB: i32 = 96;
const WM_DRIVES: u32 = WM_APP + 31; // drives worker -> UI: a label or a free space changed, rebuild the pane
const WM_ICON: u32 = WM_APP + 30; // icon worker -> UI: wp = Box<(era, row name, system icon index)>
const WM_THUMB: u32 = WM_APP + 2; // worker -> UI: wp = Box<(era, row, HBITMAP)>
static GEN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); // bumped on every new listing; stale thumbnails are dropped

const WM_GO: u32 = WM_APP + 1; // address bar: Enter (wp 13) / Esc (wp 27)
static EDIT_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);
/// The row whose name is being edited (-1: none): its name is not drawn under the edit box, and the box starts on the name.
static EDITING: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(-1);
static LABEL_OLD: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0); // the rename box (only one exists at a time)

/// The Recycle Bin's shell address: the name of its row in the left pane.
const BIN: &str = "::{645FF040-5081-101B-9F08-00AA002F954E}";
/// The Favoris view: a virtual folder whose rows are the favourites, named by their absolute path.
pub const FAVS: &str = "Favoris";
fn is_favs(p: &std::path::Path) -> bool { p.as_os_str() == FAVS }
fn is_bin(p: &std::path::Path) -> bool { p.file_name().is_some_and(|n| n == BIN) }

/// Back / forward trail of visited folders (one for the whole window, not per tab).
#[derive(Default)]
struct Hist { v: Vec<PathBuf>, pos: usize }
impl Hist {
    fn visit(&mut self, p: PathBuf) {
        if self.v.get(self.pos) == Some(&p) { return; }
        self.v.truncate(self.pos + usize::from(!self.v.is_empty())); // a new visit drops the forward trail
        self.v.push(p);
        self.pos = self.v.len() - 1;
    }
    fn back(&mut self) -> Option<PathBuf> { if self.pos > 0 { self.pos -= 1; Some(self.v[self.pos].clone()) } else { None } }
    fn forward(&mut self) -> Option<PathBuf> { if self.pos + 1 < self.v.len() { self.pos += 1; Some(self.v[self.pos].clone()) } else { None } }
}

struct State { list: HWND, tab: HWND, edit: HWND, dir: PathBuf, rows: Vec<Row>, thumbs: bool, himl: isize, tabs: Vec<PathBuf>, active: usize, hist: Hist }
thread_local! {
    static ST: RefCell<State> = const { RefCell::new(State { list: 0 as _, tab: 0 as _, edit: 0 as _, dir: PathBuf::new(), rows: vec![], thumbs: false, himl: 0, tabs: vec![], active: 0, hist: Hist { v: vec![], pos: 0 } }) };
}
static SORT_COL: AtomicUsize = AtomicUsize::new(0); // 0 name, 1 size, 2 modified
static SORT_ASC: AtomicBool = AtomicBool::new(true);
static SHOW_HIDDEN: AtomicBool = AtomicBool::new(false);
static HIDE_EXT: AtomicBool = AtomicBool::new(false); // the Fichiers page's « Masquer les extensions » (read at each listing)
static SHOW_SYSTEM: AtomicBool = AtomicBool::new(false); // … « Afficher les fichiers protégés du système »
static SHOW_HIDDEN_CFG: AtomicBool = AtomicBool::new(false); // … « Afficher les éléments masqués »
static NAV: AtomicBool = AtomicBool::new(false); // loading from the back / forward trail: do not record it again
const WM_NAV: u32 = WM_APP + 3; // wp: 1 back, 2 forward, 3 properties, 4 up (sent from the message loop for Alt+key)
const WM_DIRSIZE: u32 = WM_APP + 7; // folder-size worker -> UI: wp = Box<(era, folder name, bytes)> (#147)
const WM_SELECT: u32 = WM_APP + 8; // wp = Box<String>: the row to select once the window is up (started with /select)
const WM_PMENU: u32 = WM_APP + 20; // OXYDE_PREVIEW_MENU: opens a menu at start (captures)
const WM_TAB: u32 = WM_APP + 10; // wp = Box<String>: "folder\0file to select" from another rust-explorer that gave way to this window
const TAB_MAGIC: usize = 0x5258_5441; // WM_COPYDATA's dwData for it
const WM_JOB: u32 = WM_APP + 5; // jobs.rs worker finished: wp = Box<Option<String>> (the error, if any)

/// Runs `f` and survives its panic (a worker thread must not take the process down, nor die silently): the panic is
/// logged by the hook installed in `main` (%TEMP%\rx-crash.log), and the thread's name here. None = it panicked.
pub(crate) fn guard<R>(what: &str, f: impl FnOnce() -> R) -> Option<R> { oxyde_common::guard::guard("rx", what, f) }

thread_local! {
    /// The window-shown hook of `keep_on_screen`, its end-of-watch timer, and the windows that were there before the command.
    static STRAY: RefCell<(isize, usize, Vec<isize>)> = const { RefCell::new((0, 0, vec![])) };
}

/// Moves a shown, ordinary top-level window back inside its monitor when it sticks out.
unsafe fn fit_on_screen(h: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        if h.is_null() || IsWindowVisible(h) == 0 || IsIconic(h) != 0 || IsZoomed(h) != 0 || GetAncestor(h, GA_ROOT) != h || GetWindowRect(h, &mut r) == 0 || r.right <= r.left { return; }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return; }
        let a = mi.rcWork;
        if r.right - r.left > a.right - a.left || r.bottom - r.top > a.bottom - a.top { return; } // maximized-like: not a stray dialog
        let x = r.left.min(a.right - (r.right - r.left)).max(a.left);
        let y = r.top.min(a.bottom - (r.bottom - r.top)).max(a.top);
        if (x, y) != (r.left, r.top) { SetWindowPos(h, ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
    }
}

/// Dialogs the shell opens for a command ("Open with" > choose another app, Properties) can land partly off screen on some
/// setups. For a few seconds after the command, any new window that sticks out of its monitor is moved back inside.
/// A WinEvent hook on the UI thread (it has the message loop) plus one one-shot timer to take it down: no polling thread.
fn keep_on_screen(before: Vec<isize>) {
    use windows_sys::Win32::UI::Accessibility::{SetWinEventHook, UnhookWinEvent};
    unsafe extern "system" fn shown(_: *mut std::ffi::c_void, _: u32, h: HWND, id_object: i32, id_child: i32, _: u32, _: u32) {
        if id_object == OBJID_WINDOW && id_child == CHILDID_SELF as i32 && !STRAY.with_borrow(|s| s.2.contains(&(h as isize))) { unsafe { fit_on_screen(h) }; }
    }
    unsafe extern "system" fn stop(_: HWND, _: u32, id: usize, _: u32) {
        unsafe { KillTimer(ptr::null_mut(), id) };
        STRAY.with_borrow_mut(|s| {
            if s.0 != 0 { unsafe { UnhookWinEvent(s.0 as _) }; }
            *s = (0, 0, vec![]);
        });
    }
    // what the command showed already, then whatever it shows in the next 6 s
    for h in sh::top_windows().into_iter().filter(|h| !before.contains(h)) { unsafe { fit_on_screen(h as HWND) }; }
    STRAY.with_borrow_mut(|s| {
        if s.0 == 0 { s.0 = unsafe { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, ptr::null_mut(), Some(shown), 0, 0, WINEVENT_OUTOFCONTEXT) } as isize; }
        if s.1 != 0 { unsafe { KillTimer(ptr::null_mut(), s.1) }; }
        s.1 = unsafe { SetTimer(ptr::null_mut(), 0, 6000, Some(stop)) };
        s.2 = before;
    });
}

/// Command line -> (folder to open, file to select there). Understands `/select,"C:\a\b.txt"` (what browsers and other
/// apps pass for "show in folder"), a plain folder, or a plain file path (its folder, file selected).
fn start_target() -> (PathBuf, Option<String>) {
    let mut a = env::args().skip(1);
    let mut p = a.next().unwrap_or_default();
    if p.to_lowercase().starts_with("/select,") || p.to_lowercase().starts_with("--select") {
        p = p.get(8..).unwrap_or("").trim_start_matches(',').to_string();
        if p.is_empty() { p = a.next().unwrap_or_default(); }
    }
    let p = PathBuf::from(p.trim_matches('"'));
    if p.as_os_str().is_empty() { return (PathBuf::from("C:\\"), None); }
    match (p.is_file(), p.parent()) {
        (true, Some(d)) => (d.to_path_buf(), p.file_name().map(|n| n.to_string_lossy().into_owned())),
        _ => (p, None),
    }
}

fn parse_tab(s: &str) -> Option<(PathBuf, Option<String>)> {
    let (dir, name) = s.split_once('\0')?;
    (!dir.is_empty()).then(|| (dir.into(), (!name.is_empty()).then(|| name.to_string())))
}

/// Another app asked the shell to show `p` in a folder window (SHOpenFolderAndSelectItems): open its folder here, select it, come to front.
fn shell_select(h: isize, p: PathBuf) {
    let h = h as HWND;
    let (Some(dir), Some(name)) = (p.parent(), p.file_name()) else { return };
    if !cur_dir().as_os_str().eq_ignore_ascii_case(dir.as_os_str()) { load_now(h, dir.to_path_buf()); } // the file is selected right after
    select_row(&name.to_string_lossy());
    unsafe {
        if IsIconic(h) != 0 { ShowWindow(h, SW_RESTORE); }
        SetForegroundWindow(h);
    }
}

fn select_row(name: &str) {
    let (list, i) = ST.with_borrow(|st| (st.list, st.rows.iter().position(|r| r.name.eq_ignore_ascii_case(name))));
    let Some(i) = i else { return };
    unsafe {
        let mut it: LVITEMW = std::mem::zeroed();
        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize); // the shell selects it alone
        it.state = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
        put(list, LVM_ENSUREVISIBLE, i, 0);
    }
}

fn nav(h: HWND, back: bool) {
    let to = ST.with_borrow_mut(|st| if back { st.hist.back() } else { st.hist.forward() });
    if let Some(p) = to {
        NAV.store(true, Relaxed);
        load(h, p);
        NAV.store(false, Relaxed);
    }
}

use oxyde_common::wstr::wide as w;

fn put(h: HWND, msg: u32, wp: usize, lp: isize) -> isize { unsafe { SendMessageW(h, msg, wp, lp) } }

fn wstr(p: *const u16) -> String {
    let mut n = 0;
    while unsafe { *p.add(n) } != 0 { n += 1; }
    String::from_utf16_lossy(unsafe { std::slice::from_raw_parts(p, n) })
}

pub fn cur_dir() -> PathBuf { ST.with_borrow(|st| st.dir.clone()) }

/// UNC path or mapped network drive (the drive type is a local query: no network traffic).
fn is_remote(p: &Path) -> bool {
    let s = p.to_string_lossy();
    if s.starts_with(r"\\") && !s.starts_with(r"\\?\") { return true; }
    let b = s.as_bytes();
    if b.len() < 2 || b[1] != b':' { return false; }
    let root = w(&format!("{}:\\", b[0] as char));
    unsafe { windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(root.as_ptr()) == 4 } // DRIVE_REMOTE
}

/// System image-list index, from the extension alone (no disk access). A file that carries its own icon shows its extension's
/// icon first; `row` (its name in the list) is told by WM_ICON once a thread has read the real one.
fn icon_of(p: &PathBuf, dir: bool, row: &str) -> i32 {
    let ext = p.extension().map(|e| e.to_string_lossy().to_lowercase()).unwrap_or_default();
    let own = sh::is_own(&ext, dir);
    if own {
        if let Some(i) = sh::icon_done(p) { return i; }
        sh::request_icon(GEN.load(Relaxed), row.to_string(), p.clone());
    }
    if let Some(i) = ICON_BY_EXT.with_borrow(|m| m.get(&(ext.clone(), dir)).copied()) { return i; }
    let mut fi: SHFILEINFOW = unsafe { std::mem::zeroed() };
    let attr = if dir { 0x10 } else { 0x80 }; // DIRECTORY / NORMAL
    unsafe { SHGetFileInfoW(w(&p.to_string_lossy()).as_ptr(), attr, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_SYSICONINDEX | SHGFI_SMALLICON | SHGFI_USEFILEATTRIBUTES) };
    ICON_BY_EXT.with_borrow_mut(|m| { m.insert((ext, dir), fi.iIcon); });
    fi.iIcon
}

thread_local! {
    // l'index d'icône d'une extension ne dépend pas du fichier (SHGFI_USEFILEATTRIBUTES) : un seul appel du shell par extension
    static ICON_BY_EXT: std::cell::RefCell<std::collections::HashMap<(String, bool), i32>> = std::cell::RefCell::default();
}

/// The tabs are painted by the chrome window from State.tabs: "setting a tab's text" is just a repaint.
fn tab_text(tab: HWND, _i: usize, _text: &str, _insert: bool) {
    if !tab.is_null() { unsafe { InvalidateRect(tab, ptr::null(), 0) }; }
}

/// The text of a Favoris row. Favourites carry absolute paths: only the file name is shown, and shortcuts lose their ".lnk" /
/// ".url" like in Explorer. Other views show the row as it is.
fn shown_name(name: &str, favs: bool) -> String {
    if !favs { return name.to_string(); }
    let file = std::path::Path::new(name).file_name().map_or_else(|| name.to_string(), |n| n.to_string_lossy().into_owned());
    let lower = file.to_lowercase();
    if lower.ends_with(".lnk") || lower.ends_with(".url") { file[..file.len() - 4].to_string() } else { file }
}

/// Type-ahead of the virtual list (LVN_ODFINDITEM): the first row at or after `start` whose name begins with `typed`, wrapping
/// round to the top. Case is ignored; `name_at(i)` is None for the date-group heading rows, which are never a match. A list
/// with LVS_OWNERDATA asks us because it has no items of its own to search: unanswered, it always lands on the first row.
fn find_row(len: usize, start: usize, typed: &str, name_at: impl Fn(usize) -> Option<String>) -> Option<usize> {
    let typed = typed.to_lowercase();
    if typed.is_empty() || len == 0 { return None; }
    (0..len).map(|k| (start.min(len) + k) % len).find(|&i| name_at(i).is_some_and(|n| n.to_lowercase().starts_with(&typed)))
}

fn label(dir: &PathBuf) -> String {
    dir.file_name().map_or_else(|| ui::drive_name(dir.to_string_lossy().trim_end_matches('\\')), |n| n.to_string_lossy().into_owned())
}
/// A listing that took longer than this to come back is finished later, from the message loop: the window keeps answering meanwhile.
const LISTING_WAIT: std::time::Duration = std::time::Duration::from_millis(40);
const WM_LISTED: u32 = WM_APP + 22; // listing worker -> UI: wp = Box<Listed>
const WM_FOUND: u32 = WM_APP + 23; // search worker -> UI: wp = Box<search::Found>

/// What a slow listing posts back.
struct Listed { era: u32, dir: PathBuf, rows: Option<Vec<Row>>, quiet: bool, nav: bool }
static LOAD_ERA: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); // bumped by every load: an older listing that arrives late is dropped

/// Loads `dir` into the virtual list and the active tab. Unreadable dir (access denied, gone) leaves the view unchanged.
/// A folder that lists within `LISTING_WAIT` is shown at once, as always; a slower one (100 000 files, a sleeping disk, a network share)
/// is read by a worker and shown when it arrives, the old folder staying usable until then.
/// Never call with ST borrowed: the list sends GETDISPINFO back into the window proc.
fn load(h: HWND, dir: PathBuf) { load_with(h, dir, false, LISTING_WAIT); }

/// Same, but always finished before returning: for callers that act on the rows right after (select a file, startup).
fn load_now(h: HWND, dir: PathBuf) { load_with(h, dir, false, std::time::Duration::MAX); }

/// `quiet`: a refresh the user did not ask for (the folder watch). Nothing changed on screen = nothing done (no flicker, thumbnails kept);
/// otherwise the folder sizes already known are kept instead of walking every subfolder again.
fn load_with(h: HWND, dir: PathBuf, quiet: bool, wait: std::time::Duration) {
    let era = LOAD_ERA.fetch_add(1, Relaxed) + 1;
    if !is_favs(&dir) {
        let (c, a) = folder_sort(&dir);
        SORT_COL.store(c, Relaxed);
        SORT_ASC.store(a, Relaxed);
    }
    let nav = NAV.load(Relaxed);
    if !listing::is_plain(&dir) { // favourites, phones: listed through objects that live on this thread
        let rows = rows_of(&dir);
        return finish_load(h, dir, rows, quiet, nav);
    }
    if !quiet && wait == LISTING_WAIT {
        let leaving = ST.with_borrow(|st| {
            if st.dir == dir { return false; }
            if listing::is_plain(&st.dir) { listcache::keep(&st.dir, &st.rows); }
            true
        });
        // un dossier déjà visité : sa liste gardée tout de suite, puis le disque la confirme en arrière-plan
        if leaving && let Some(rows) = listcache::rows_of(&dir) {
            finish_load(h, dir.clone(), Some(rows), false, nav);
            return load_with(h, dir, true, std::time::Duration::ZERO);
        }
    }
    let hw = h as usize;
    let d = dir.clone();
    let late = move |rows: Option<Vec<Row>>| { // the worker's side, when the window gave up waiting
        oxyde_common::ui_post::post(hw as HWND, WM_LISTED, Listed { era, dir: d, rows, quiet, nav });
    };
    let d = dir.clone();
    match pending::run(move || guard("listing", || rows_of(&d)).flatten(), late, wait) {
        Some(rows) => finish_load(h, dir, rows, quiet, nav),
        None if !quiet => unsafe { // still reading: an empty list and a moving bar rather than the old folder fading into the new one
            if skip_sizes(&dir) {
                WAITING.set(Some((era, dir.clone(), nav)));
                SetTimer(h, T_GIVE_UP, LISTING_GIVE_UP_MS, None);
            }
            let edit = ST.with_borrow(|st| st.edit);
            SetWindowTextW(edit, w(&dir.to_string_lossy()).as_ptr());
            reset_thumbs();
            let list = ST.with_borrow_mut(|st| { st.rows.clear(); st.list });
            put(list, LVM_DELETEALLITEMS, 0, 0);
            ui::set_load_error(0);
            ui::set_loading(h, true);
            ui::status_dirty(h);
        },
        None => {}
    }
}

/// Un dossier réseau ou synchronisé qui n'a toujours rien rendu après ce délai est dit injoignable : la fenêtre ne reste pas
/// sur une barre d'attente sans fin (le thread de lecture finit seul, son résultat est ignoré). Un dossier local, lui, peut
/// légitimement être long (un million de fichiers) : il n'est jamais abandonné.
const LISTING_GIVE_UP_MS: u32 = 10_000;
const T_GIVE_UP: usize = 81;
thread_local! {
    /// Le listing lent en attente : (époque, dossier, navigation par l'historique).
    static WAITING: RefCell<Option<(u32, PathBuf, bool)>> = const { RefCell::new(None) };
}

/// `T_GIVE_UP` a sonné : le listing attendu est abandonné s'il est toujours celui en cours.
fn give_up(h: HWND) {
    unsafe { KillTimer(h, T_GIVE_UP) };
    let Some((era, dir, nav)) = WAITING.take() else { return };
    if era != LOAD_ERA.load(Relaxed) { return; }
    LOAD_ERA.fetch_add(1, Relaxed);
    finish_load(h, dir, None, false, nav);
}

/// Ce que la liste affiche pour un dossier illisible : 1 introuvable, 2 accès refusé, 3 ne répond pas. Un dossier distant
/// n'est jamais sondé ici (`exists` attendrait le réseau sur le thread d'interface).
fn load_error(remote: bool, exists: impl FnOnce() -> bool) -> u8 {
    if remote { 3 } else if exists() { 2 } else { 1 }
}

/// Un changement signalé par la surveillance : seuls les fichiers `names` sont relus (sur un thread), le reste de la liste est gardé.
fn refresh_some(h: HWND, dir: PathBuf, names: Vec<String>) {
    // un nom court (8.3) peut désigner un fichier déjà listé sous son nom long : tout relire
    if names.iter().any(|n| n.contains('~')) { return load_with(h, dir, true, LISTING_WAIT); }
    let era = LOAD_ERA.fetch_add(1, Relaxed) + 1;
    let nav = NAV.load(Relaxed);
    let old: Vec<Row> = ST.with_borrow(|st| st.rows.iter().filter(|r| !r.hdr).cloned().collect());
    let (hw, d) = (h as usize, dir.clone());
    let late = move |rows: Option<Vec<Row>>| { oxyde_common::ui_post::post(hw as HWND, WM_LISTED, Listed { era, dir: d, rows, quiet: true, nav }); };
    let d = dir.clone();
    if let Some(rows) = pending::run(move || guard("listing", || patched(&d, old, &names)), late, LISTING_WAIT) { finish_load(h, dir, rows, true, nav); }
}

/// Après un rafraîchissement du même dossier : les lignes à resélectionner (`keep`, noms en minuscules) et celle qui reprend
/// le repère du clavier, d'où partent les flèches (`focus`, sinon la première sélectionnée). Sans ce repère, ↑ ↓ repartaient
/// du haut de la liste, aperçu rapide ouvert ou non. Quand tout ce qui était sélectionné a disparu (supprimé, déplacé), la
/// ligne qui a pris la place du repère (`was`, son ancien rang) est sélectionnée, sinon la précédente : l'aperçu passe au
/// fichier suivant au lieu de rester sur celui qui n'existe plus.
pub(crate) fn restored<'a>(rows: impl Iterator<Item = (&'a str, bool)>, keep: &std::collections::HashSet<String>, focus: Option<&str>, was: Option<usize>) -> (Vec<usize>, Option<usize>) {
    let (mut sel, mut at, mut files) = (Vec::new(), None, Vec::new());
    for (i, (name, hdr)) in rows.enumerate() {
        let name = name.to_lowercase();
        if hdr { continue; }
        files.push(i);
        if keep.contains(&name) { sel.push(i); }
        if focus == Some(name.as_str()) { at = Some(i); }
    }
    if sel.is_empty() && !keep.is_empty() && let Some(was) = was {
        let next = files.iter().copied().find(|&i| i >= was).or(files.last().copied());
        return (next.into_iter().collect(), next);
    }
    let at = at.or(sel.first().copied());
    (sel, at)
}

/// A slow listing came back (WM_LISTED): shown unless another load was started since.
fn listed(h: HWND, b: Listed) {
    if b.era == LOAD_ERA.load(Relaxed) { finish_load(h, b.dir, b.rows, b.quiet, b.nav); }
}

/// Puts the rows of `dir` on screen. None = `dir` could not be listed (shown as such, not as a silently empty folder).
fn finish_load(h: HWND, dir: PathBuf, rows: Option<Vec<Row>>, quiet: bool, nav: bool) {
    unsafe { ui::set_loading(h, false) };
    if WAITING.take().is_some() { unsafe { KillTimer(h, T_GIVE_UP) }; }
    let mut rows = match rows {
        Some(r) => { ui::set_load_error(0); r }
        None => { ui::set_load_error(load_error(skip_sizes(&dir), || dir.exists())); vec![] }
    };
    let same = ST.with_borrow(|st| st.dir == dir); // a reload keeps the scroll (#281)
    if quiet && same {
        let unchanged = ST.with_borrow_mut(|st| {
            if same_listing(&st.rows, &rows) { return true; }
            let known: std::collections::HashMap<&str, u64> = st.rows.iter().filter(|r| r.dir && r.size > 0).map(|r| (r.name.as_str(), r.size)).collect();
            for r in rows.iter_mut().filter(|r| r.dir) { if let Some(&s) = known.get(r.name.as_str()) { r.size = s; } }
            false
        });
        if unchanged { return; }
    }
    unsafe { SetWindowTextW(h, w(&dir.to_string_lossy()).as_ptr()) };
    // the selection (and the quick look that follows it) is given back by name: a refresh by the folder watch or F5 must not drop it.
    // Read here: once the rows are replaced the list indices would name other files.
    let keep: std::collections::HashSet<String> = if same { selected().2.iter().filter_map(|p| p.file_name().map(|f| f.to_string_lossy().to_lowercase())).collect() } else { Default::default() };
    let was = same.then(|| usize::try_from(put(ST.with_borrow(|st| st.list), LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as isize)).ok()).flatten();
    let focus: Option<String> = was.and_then(|i| ST.with_borrow(|st| st.rows.get(i).map(|r| r.name.to_lowercase())));
    ui::set_cloud(cloud::in_sync_root(&dir));
    reset_thumbs(); // before the rows change: a paint in between must not ask thumbnails for the new rows under the old era
    let (list, tab, edit, active, n) = ST.with_borrow_mut(|st| {
        if let Some(t) = st.tabs.get_mut(st.active) { *t = dir.clone(); }
        st.dir = dir.clone(); st.rows = rows;
        if !nav { st.hist.visit(dir.clone()); }
        (st.list, st.tab, st.edit, st.active, st.rows.len())
    });
    unsafe { SetWindowTextW(edit, w(&dir.to_string_lossy()).as_ptr()) };
    shellwin::navigated(&dir);
    ui::set_search(None); // a folder again: the pill shows its path
    tab_text(tab, active, &label(&dir), false);
    ui::nav_dirty(); // the pane highlights where we are
    // One repaint for the whole change: no flicker between "emptied" and "refilled", no rows of the old folder below the new list.
    put(list, WM_SETREDRAW, 0, 0);
    if same {
        let mut none: LVITEMW = unsafe { std::mem::zeroed() };
        none.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        put(list, LVM_SETITEMSTATE, usize::MAX, &none as *const _ as isize); // rows moved: selection would hit others
        put(list, LVM_SETITEMCOUNT, n, 2); // LVSICF_NOSCROLL
        let (sel, at) = ST.with_borrow(|st| restored(st.rows.iter().map(|r| (r.name.as_str(), r.hdr)), &keep, focus.as_deref(), was));
        let mut it: LVITEMW = unsafe { std::mem::zeroed() };
        (it.stateMask, it.state) = (LVIS_SELECTED, LVIS_SELECTED);
        for i in sel { put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize); }
        if let Some(i) = at {
            (it.stateMask, it.state) = (LVIS_FOCUSED, LVIS_FOCUSED);
            put(list, LVM_SETITEMSTATE, i, &it as *const _ as isize);
            put(list, LVM_ENSUREVISIBLE, i, 0);
        }
    } else {
        put(list, LVM_DELETEALLITEMS, 0, 0);
        put(list, LVM_SETITEMCOUNT, n, 0);
    }
    put(list, WM_SETREDRAW, 1, 0);
    unsafe { windows_sys::Win32::Graphics::Gdi::RedrawWindow(list, ptr::null(), ptr::null_mut(), 0x0001 | 0x0004 | 0x0400 | 0x0080); } // INVALIDATE | ERASE | FRAME | ALLCHILDREN: the header too
    if !same { watch::start(h, &dir); }
    folder_sizes(h, dir, ST.with_borrow(|st| st.rows.iter().filter(|r| r.dir && !r.hdr && !(quiet && r.size > 0)).map(|r| r.name.clone()).collect()));
}


/// The calling thread works in the background: low CPU, memory and I/O priority, so it never competes with what the user is doing.
fn background_thread() {
    use windows_sys::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_MODE_BACKGROUND_BEGIN};
    unsafe { SetThreadPriority(GetCurrentThread(), THREAD_MODE_BACKGROUND_BEGIN) };
}

/// Drops all thumbnails and invalidates in-flight ones; call whenever the rows are replaced.
fn reset_thumbs() {
    GEN.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
    let himl = ST.with_borrow(|st| st.himl);
    if himl != 0 { unsafe { ImageList_Remove(himl as _, -1) }; }
}

/// Limites d'un calcul de taille : un dossier géant ne doit ni durer ni occuper le disque ; au-delà, la taille reste vide.
const SIZE_MAX_ENTRIES: u32 = 300_000;
const SIZE_MAX_TIME: std::time::Duration = std::time::Duration::from_secs(3);

/// Octets sous `p`, sans suivre jonctions ni liens (ils pointent ailleurs, souvent vers le haut de l'arbre) ; None si `stale`
/// ou si le budget (`entries` restantes, `until`) est dépassé : une taille partielle serait fausse.
fn tree_size(p: &std::path::Path, stale: &dyn Fn() -> bool, entries: &mut u32, until: std::time::Instant) -> Option<u64> {
    const REPARSE: u32 = 0x400; // FILE_ATTRIBUTE_REPARSE_POINT
    let Ok(rd) = fs::read_dir(p) else { return Some(0) };
    let mut n = 0;
    for e in rd.flatten() {
        if stale() || *entries == 0 || std::time::Instant::now() > until { return None; }
        *entries -= 1;
        let Ok(m) = e.metadata() else { continue };
        if m.file_attributes() & REPARSE != 0 { continue; }
        n += if m.is_dir() { tree_size(&e.path(), stale, entries, until)? } else { m.len() };
    }
    Some(n)
}

/// Un partage réseau ou un dossier synchronisé : le parcourir coûte du trafic ou des téléchargements, pas de taille.
fn skip_sizes(dir: &Path) -> bool { is_remote(dir) || oxyde_common::cloudpath::is_cloud(&dir.to_string_lossy()) }

/// Remplit la colonne Taille des dossiers de `dir` en arrière-plan, un dossier à la fois dans l'ordre d'affichage (le haut
/// de la liste, seul visible, d'abord) ; un nouveau listing l'arrête.
/// shortcut: parcours par read_dir (ni MFT ni cache) ; la racine d'un lecteur est ignorée (ce serait tout le disque).
fn folder_sizes(h: HWND, dir: PathBuf, names: Vec<String>) {
    if dir.parent().is_none() || names.is_empty() || skip_sizes(&dir) { return; }
    let (era, hw) = (GEN.load(Relaxed), h as usize);
    let _ = oxyde_common::guard::spawn("rx", "main#1", move || {
        background_thread();
        guard("folder sizes", || {
            let stale = || GEN.load(Relaxed) != era;
            for name in names {
                let mut entries = SIZE_MAX_ENTRIES;
                let until = std::time::Instant::now() + SIZE_MAX_TIME;
                let Some(n) = tree_size(&dir.join(&name), &stale, &mut entries, until) else {
                    if stale() { return; }
                    continue;
                };
                oxyde_common::ui_post::post(hw as HWND, WM_DIRSIZE, (era, name, n));
            }
        });
    });
}

fn reload(h: HWND) { load(h, cur_dir()); }

/// (list, current dir, full paths of the selected rows)
fn selected() -> (HWND, PathBuf, Vec<PathBuf>) {
    ST.with_borrow(|st| {
        let (mut sel, mut i) = (vec![], -1isize);
        loop {
            i = put(st.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
            let Some(r) = usize::try_from(i).ok().and_then(|i| st.rows.get(i)) else { break };
            if !r.hdr && r.name != BIN { sel.push(st.dir.join(&r.name)); } // the bin is no file: not deleted, copied or dragged
        }
        (st.list, st.dir.clone(), sel)
    })
}

fn col(list: HWND, i: i32, text: &str, width: i32, right: bool) {
    let mut t = w(text);
    let mut c: LVCOLUMNW = unsafe { std::mem::zeroed() };
    c.mask = LVCF_TEXT | LVCF_WIDTH | LVCF_FMT; c.pszText = t.as_mut_ptr(); c.cx = width;
    c.fmt = if right { LVCFMT_RIGHT } else { LVCFMT_LEFT };
    put(list, LVM_INSERTCOLUMNW, i as usize, &c as *const _ as isize);
}


fn toggle_view(h: HWND) {
    let (list, on) = ST.with_borrow_mut(|st| { st.thumbs = !st.thumbs; (st.list, st.thumbs) });
    THUMBS.store(on, Relaxed);
    ui::row_height(list, !on);
    reload(h); // first: the rows the new view asks thumbnails for are the reloaded ones (a request made for the old rows is dropped as stale)
    put(list, LVM_SETVIEW, if on { LV_VIEW_ICON } else { LV_VIEW_DETAILS } as usize, 0);
}


mod sh; // shell integration through COM (windows crate): file operations, context menu, drag and drop, clipboard, portable devices


/// Control Panel, Recycle Bin, "This PC" arrive as shell addresses (`::{GUID}`, `shell:...`), not folders: not ours to show (#85, #80, #70).
fn namespace_target() -> Option<String> {
    env::args().skip(1).find_map(|a| {
        let t = a.trim_matches('"').rsplit(',').next().unwrap_or("").to_string(); // `/e,::{...}`
        let l = t.to_lowercase();
        (l.starts_with("::{") || l.starts_with("shell:")).then_some(t)
    })
}

fn main() {
    // every panic, whichever thread, leaves its place in %TEMP%\rx-crash.log (with panic = "unwind" the worker threads survive it, see `guard`)
    oxyde_common::guard::install_panic_hook("rx");
    repair::run();
    match env::args().nth(1).as_deref() {
        Some("--repair") => return,
        Some("--guard") => return repair::guard(),
        Some(oxyde_common::contract::EXPLORER_CACHE_THUMBS) => return precache::run(),
        _ => {}
    }
    if let Some(t) = namespace_target() {
        // control.exe opens its own window; explorer.exe given a namespace address opens it directly (no folder verb involved)
        // Only the "open" verb of folders is ours: control.exe and explorer.exe <address> both come back here through it
        // (an endless control.exe <-> rust-explorer loop, flickering cursor). The "explore" verb still has Explorer's own
        // handler, so it shows the panel / Recycle Bin in a real Explorer window. The hop mark stops any loop that remains.
        if env::var_os("RX_NS_HOP").is_none() {
            let addr = if t.starts_with("::") { format!("shell:{t}") } else { t };
            unsafe { env::set_var("RX_NS_HOP", "1") }; // inherited by whatever the shell starts from here
            let (f, v) = (w(&addr), w("explore"));
            let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
            sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
            sei.fMask = 0x0000_0100 | 0x0000_0400; // SEE_MASK_NOASYNC (we exit right after) | SEE_MASK_FLAG_NO_UI
            sei.lpVerb = v.as_ptr();
            sei.lpFile = f.as_ptr();
            sei.nShow = SW_SHOWNORMAL;
            unsafe { ShellExecuteExW(&mut sei) };
        }
        return;
    }
    sh::init();
    unsafe {
        taskbar::set_process_id(); // our own identity: see taskbar.rs
        SetProcessDPIAware(); // sharp text at any scaling; every size below goes through ui::sc
        ui::init_scale();
        ui::gdiplus_start();
        ui::dark_mode();
        InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("RustExplorer");
        let bg = windows_sys::Win32::Graphics::Gdi::CreateSolidBrush(ui::pal().bg);
        use oxyde_common::win::Class;
        Class::new("RxChrome", Some(ui::proc)).register();
        Class::new("RxNav", Some(ui::nav_proc)).register();
        Class::new("RustExplorer", Some(proc)).icon(LoadIconW(inst, 1 as _)).background(bg).register();
        // where it was last closed, maximized again if it was (#71); a first start gets the default size
        let win = CreateWindowExW(0, cls.as_ptr(), ptr::null(), (WS_OVERLAPPEDWINDOW & !WS_CAPTION) | WS_CLIPCHILDREN, CW_USEDEFAULT, CW_USEDEFAULT, ui::sc(G1000), ui::sc(G660), 0 as _, 0 as _, inst, ptr::null());
        match saved_place() {
            // the same API that saved it: rcNormalPosition is in work-area coordinates, which CreateWindow does not use
            Some((max, r)) => {
                let mut wp: WINDOWPLACEMENT = std::mem::zeroed();
                wp.length = size_of::<WINDOWPLACEMENT>() as u32;
                wp.showCmd = if max { SW_SHOWMAXIMIZED } else { SW_SHOWNORMAL } as u32;
                wp.rcNormalPosition = r;
                SetWindowPlacement(win, &wp);
            }
            None => { ShowWindow(win, SW_SHOWNORMAL); }
        }
        taskbar::set_window_props(win as isize);
        let _ = oxyde_common::guard::spawn("rx", "taskbar#1", taskbar::migrate_pins);
        if places::preview() && (env::var_os("OXYDE_PREVIEW_MENU").is_some() || env::var_os("OXYDE_PREVIEW_STATE").is_some()) { SetTimer(win, 77, 900, None); } // captures only
        let mut msg = std::mem::zeroed();
        while GetMessageW(&mut msg, 0 as _, 0, 0) > 0 {
            // Alt+Left / Right / Up / Enter arrive as WM_SYSKEYDOWN at the list, which never reports them: handle them here
            if msg.message == WM_SYSKEYDOWN {
                let act = match msg.wParam { 0x25 => 1, 0x27 => 2, 0x0D => 3, 0x26 => 4, _ => 0 };
                if act != 0 { PostMessageW(GetAncestor(msg.hwnd, GA_ROOT), WM_NAV, act, 0); continue; }
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

#[cfg(test)]
mod tests;
#[cfg(test)]
mod search_tests;
