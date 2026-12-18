//! What the user can do with files and folders: open, paste, new, the right-click menus, the shell command boxes.
use super::*;

/// Windows' "single-click to open an item" folder option (#139): a click opens, a click on empty space goes up.
pub(crate) fn single_click() -> bool {
    let mut f: SHELLFLAGSTATE = unsafe { std::mem::zeroed() };
    unsafe { SHGetSettings(&mut f, SSF_DOUBLECLICKINWEBVIEW) };
    f._bitfield & 0x20 == 0 // fDoubleClickInWebView, the 6th flag
}

pub(crate) fn properties(path: &PathBuf) {
    let (f, v) = (w(&path.to_string_lossy()), w("properties"));
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.fMask = 0x0C; // SEE_MASK_INVOKEIDLIST
    sei.lpVerb = v.as_ptr(); sei.lpFile = f.as_ptr(); sei.nShow = SW_SHOW;
    unsafe { ShellExecuteExW(&mut sei) };
}

/// New folder / new empty file with a free name ("New folder", "New folder (2)", ...); returns the name it got.
pub(crate) fn new_entry(dir: &PathBuf, base: &str, folder: bool) -> Option<String> {
    let (stem, ext) = match base.rsplit_once('.') { Some((s, e)) if !folder => (s.to_string(), format!(".{e}")), _ => (base.to_string(), String::new()) };
    let path = (1..).map(|n| dir.join(if n == 1 { base.to_string() } else { format!("{stem} ({n}){ext}") })).find(|p| !p.exists());
    let p = path?;
    if folder { fs::create_dir(&p) } else { fs::File::create(&p).map(drop) }.ok()?;
    p.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// After the reload that shows it: selects the new entry `name` and opens the name box on it, as Explorer does.
pub(crate) fn rename_new(name: Option<String>) {
    let Some(name) = name else { return };
    select_row(&name);
    let (list, i) = ST.with_borrow(|st| (st.list, st.rows.iter().position(|r| r.name.eq_ignore_ascii_case(&name))));
    if let Some(i) = i { unsafe { SetFocus(list); } put(list, LVM_EDITLABELW, i, 0); }
}

/// Pastes what is on the system clipboard (files copied or cut here or in any other file manager).
/// Copies and moves to another drive run in our own copier (jobs.rs: parallel on SSDs, unbuffered for big files); moves on the
/// same drive (a rename), shell items, and folders that need elevation go through the shell.
pub(crate) fn paste(h: HWND, dir: &PathBuf) {
    // shortcut: "cut" on a phone pastes as a copy, the originals stay
    let Some((paths, cut)) = sh::clip_get() else { let _ = sh::paste_items(h, dir); return };
    let fast = jobs::can_fast_copy(&paths, dir) && !(cut && paths.iter().all(|p| jobs::same_volume(p, dir))) && jobs::writable(dir);
    if fast && !jobs::busy() {
        jobs::copy(h as isize, paths, dir.clone(), cut);
    } else {
        let _ = sh::fileop(h, if cut { sh::Op::Move } else { sh::Op::Copy }, &paths, dir);
    }
    if cut { sh::clip_clear(); }
}

pub(crate) const MENU_PIN: u32 = 0x9003;
pub(crate) const MENU_FAV: u32 = 0x900A;
pub(crate) const MENU_RENAME: u32 = 0x9004;
pub(crate) const MENU_CMD: u32 = 0x9005;
pub(crate) const MENU_CMD_ADMIN: u32 = 0x9008;

pub(crate) fn warn(h: HWND, text: &str) {
    oxyde_common::dialog::alert(h as _, "Oxyde Explorer", text);
}

pub(crate) unsafe fn activate(h: HWND, p: PathBuf, is_dir: bool) {
    quicklook::close(); // Enter / double click while the quick look is up: the file opens, the preview goes
    if is_bin(&p) { open_native_bin(); } // la Corbeille reste celle de Windows (restauration, vidage)
    else if is_dir { load(h, p) }
    else if sh::is_portable(&p) { let _ = sh::open_portable(h, &p); } // a file on a phone: the shell copies it out and opens it
    else if oxyde_common::imgview::is_image(&p) && oxyde_common::imgview::viewer_exe().is_some_and(|v| oxyde_common::exec::gui_command(v).arg(&p).spawn().is_ok()) {
        // an image opens in Oxyde Photos when that module is on (the viewer reads the rest of the folder for its arrows)
    }
    else {
        // like Explorer: the exe starts in its own folder (games look for files next to it)
        let dir = p.parent().map(|d| w(&d.to_string_lossy()));
        let before = sh::top_windows();
        unsafe { ShellExecuteW(h, ptr::null(), w(&p.to_string_lossy()).as_ptr(), ptr::null(), dir.as_ref().map_or(ptr::null(), |d| d.as_ptr()), SW_SHOWNORMAL) };
        // an unassociated file makes Windows show its "How do you want to open this file?" chooser, which lands partly off
        // screen without Explorer as the shell (#191): pull it back in, as the context menu's own dialogs already are
        sh::keep_on_screen(before);
    }
}

pub(crate) fn open_cmd(dir: &Path) {
    let comspec = env::var_os("COMSPEC").unwrap_or_else(|| "cmd.exe".into());
    let _ = oxyde_common::exec::gui_command(comspec).current_dir(dir).spawn();
}

/// A folder on disk a console can start in: not the Recycle Bin or a phone.
pub(crate) fn console_dir(dir: &Path) -> bool { dir.is_absolute() && dir.is_dir() && !sh::is_portable(&dir.to_path_buf()) }

/// cmd's arguments to start in `dir`. Inside quotes only `%` still means something to cmd (file names cannot hold `"`):
/// each one goes outside the quotes as `^%`, so a folder named `%x%` is not expanded; /V:OFF keeps `!` plain.
pub(crate) fn cmd_args(dir: &str) -> String { format!("/V:OFF /k pushd \"{}\"", dir.replace('%', "\"^%\"")) }

/// PowerShell's command to go to `dir`: a single-quoted literal path, PowerShell's four single-quote characters doubled.
pub(crate) fn ps_cd(dir: &str) -> String {
    let q: String = dir.chars().flat_map(|c| if matches!(c, '\'' | '\u{2018}' | '\u{2019}' | '\u{201A}' | '\u{201B}') { vec![c, c] } else { vec![c] }).collect();
    format!("Set-Location -LiteralPath '{q}'")
}

/// cmd or Windows PowerShell as administrator in `dir` (UAC asks), by full path from System32. An elevated System32
/// program starts in System32 whatever folder is asked for, so the folder goes in its arguments.
pub(crate) fn open_admin(h: HWND, dir: &Path, ps: bool) {
    let mut sys = [0u16; 260];
    let n = unsafe { windows_sys::Win32::System::SystemInformation::GetSystemDirectoryW(sys.as_mut_ptr(), 260) } as usize;
    if n == 0 || n >= sys.len() { return; }
    let sys = PathBuf::from(String::from_utf16_lossy(&sys[..n]));
    let d = dir.to_string_lossy();
    let (exe, args) = if ps { (sys.join(r"WindowsPowerShell\v1.0\powershell.exe"), format!("-NoExit -Command \"{}\"", ps_cd(&d))) } else { (sys.join("cmd.exe"), cmd_args(&d)) };
    let (f, a, v, cwd) = (w(&exe.to_string_lossy()), w(&args), w("runas"), w(&d));
    let mut sei: SHELLEXECUTEINFOW = unsafe { std::mem::zeroed() };
    sei.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    sei.hwnd = h;
    sei.lpVerb = v.as_ptr(); sei.lpFile = f.as_ptr(); sei.lpParameters = a.as_ptr(); sei.lpDirectory = cwd.as_ptr(); sei.nShow = SW_SHOWNORMAL;
    unsafe { ShellExecuteExW(&mut sei) }; // "No" in the prompt: nothing opens, nothing to report
}

pub(crate) fn cmd_admin_label() -> &'static str { "Ouvrir cmd en tant qu’administrateur" }

/// The icon of one of our own entries on top of the shell menu.
pub(crate) fn extra_glyph(id: u32) -> &'static str {
    use oxyde_common::design::icon as ic;
    match id {
        MENU_CMD | MENU_CMD_ADMIN => ic::TERMINAL,
        MENU_RENAME => ic::RENAME,
        MENU_FAV | MENU_PIN => ic::PIN,
        _ => "",
    }
}

/// The shell menu for the selection, with our own entries added and everything sorted by category.
pub(crate) fn item_menu(h: HWND, dir: &Path, paths: &[PathBuf]) {
    let mut extra = vec![(MENU_CMD, "Ouvrir cmd ici")];
    let here = match paths { [p] if p.is_dir() => p.as_path(), _ => dir };
    if console_dir(here) { extra.push((MENU_CMD_ADMIN, cmd_admin_label())); }
    // the shell menu has no Rename here (it needs the shell's own folder view to answer it): the same edit box as F2
    if paths.len() == 1 { extra.push((MENU_RENAME, "Renommer")); }
    if !paths.is_empty() && paths.iter().all(|p| !sh::is_portable(p)) {
        extra.push((MENU_FAV, if places::is_fav(&paths[0]) { "Retirer des favoris" } else { "Ajouter aux favoris" }));
        extra.push((MENU_PIN, if places::is_lib(&paths[0]) { "Détacher des Bibliothèques" } else { "Épingler aux Bibliothèques" }));
    }
    let picked = sh::show(h, paths, if jobs::busy() || paths.iter().any(sh::is_portable) { &[] } else { &extra }).ok().flatten();
    match picked {
        Some(MENU_CMD) => open_cmd(here),
        Some(MENU_CMD_ADMIN) => open_admin(h, here, false),
        Some(MENU_PIN) => { let on = !places::is_lib(&paths[0]); for p in paths { if places::is_lib(p) != on { ui::toggle_lib(p); } } }
        Some(MENU_FAV) => { let on = !places::is_fav(&paths[0]); for p in paths { if places::is_fav(p) != on { ui::toggle_fav(p); } } if is_favs(dir) { load(h, dir.to_path_buf()); } }
        Some(MENU_RENAME) => unsafe {
            let (list, ..) = selected();
            let i = put(list, LVM_GETNEXTITEM, usize::MAX, LVNI_SELECTED as isize);
            if i >= 0 {
                SetFocus(list);
                put(list, LVM_EDITLABELW, i as usize, 0);
            }
        },
        _ => reload(h),
    }
}

#[allow(unsafe_op_in_unsafe_fn)]
pub(crate) unsafe fn bg_menu(h: HWND) {
    if is_favs(&cur_dir()) { return; } // a virtual list: nothing to create or paste in it
    let m = CreatePopupMenu();
    // everything that creates something sits under "Nouveau"; paste is an icon, there only when the clipboard holds files
    let new = CreatePopupMenu();
    menu::item(new, 1, oxyde_common::design::icon::NEW_FOLDER, "Dossier", false);
    menu::item(new, 2, oxyde_common::design::icon::FILE, "Document texte", false);
    menu::submenu(m, oxyde_common::design::icon::ADD, "Nouveau", new);
    if windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable(15) != 0 { // CF_HDROP
        menu::item(m, 3, oxyde_common::design::icon::PASTE, "Coller", false);
    }
    if console_dir(&cur_dir()) {
        menu::item(m, 17, oxyde_common::design::icon::TERMINAL, "Ouvrir cmd ici", false);
        menu::item(m, 33, oxyde_common::design::icon::ADMIN, cmd_admin_label(), false);
    }
    menu::sep(m);
    menu::item(m, 4, oxyde_common::design::icon::REFRESH, "Actualiser", false);
    menu::item(m, 5, oxyde_common::design::icon::INFO, "Propriétés", false);
    oxyde_common::cmenu::organize_next();
    let id = menu::track(h, m);
    let dir = cur_dir();
    match id {
        17 => open_cmd(&dir),
        33 | 34 => return open_admin(h, &dir, id == 34),
        1 | 2 => {
            let made = if id == 1 { new_entry(&dir, "Nouveau dossier", true) }
                else { new_entry(&dir, "Nouveau document texte.txt", false) };
            reload(h);
            rename_new(made);
            return;
        }
        3 => paste(h, &dir),
        5 => properties(&dir),
        _ => {}
    }
    if id != 0 { reload(h); }
}


/// La Corbeille s'ouvre dans l'Explorateur de Windows (chemin complet : « explorer.exe » seul pourrait revenir ici).
fn open_native_bin() {
    let win = env::var_os("SystemRoot").map(PathBuf::from).unwrap_or_default();
    let _ = oxyde_common::exec::gui_command(win.join("explorer.exe")).arg("shell:RecycleBinFolder").spawn();
}
