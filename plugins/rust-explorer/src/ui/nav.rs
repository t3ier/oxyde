//! The navigation pane on the left: quick access, libraries, drives (with how full they are), cloud and network places.
use super::*;


pub const NAV_W: i32 = dz::W_SIDEBAR;
const NAV_MIN: i32 = 140;
const NAV_MAX: i32 = 520;
static NAVW: std::sync::atomic::AtomicI32 = std::sync::atomic::AtomicI32::new(0); // 0: not read yet
static SPLIT: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

fn navw_file() -> Option<PathBuf> { crate::cfg_file("navwidth.txt") }

/// The side pane's width in logical px: the one the user dragged it to (remembered), else the charter's.
pub(crate) fn nav_width() -> i32 {
    let v = NAVW.load(std::sync::atomic::Ordering::Relaxed);
    if v != 0 { return v; }
    let v = navw_file().and_then(|f| fs::read_to_string(f).ok()).and_then(|t| t.trim().parse::<i32>().ok()).map_or(NAV_W, |w| w.clamp(NAV_MIN, NAV_MAX));
    NAVW.store(v, std::sync::atomic::Ordering::Relaxed);
    v
}

/// The grip between the side pane and the list (the gap the list's inset leaves), in the main window's client coordinates.
pub(crate) unsafe fn split_zone(h: HWND, x: i32, y: i32) -> bool {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let nw = nav_w(cr.right);
    nw > 0 && y > sc(TOP_H) && y < cr.bottom - sc(STATUS_H) && x >= nw - sc(dz::ESP_2) && x <= nw + sc(dz::SP_2) + sc(dz::ESP_2)
}

pub(crate) fn split_active() -> bool { SPLIT.load(std::sync::atomic::Ordering::Relaxed) }

pub(crate) unsafe fn split_begin(h: HWND) {
    SPLIT.store(true, std::sync::atomic::Ordering::Relaxed);
    SetCapture(h);
}

/// Drag: the pane follows the pointer.
pub(crate) unsafe fn split_move(h: HWND, x: i32) {
    let w = ((x - sc(dz::SP_2) / 2) * dz::ESP_16 / sc(dz::ESP_16).max(1)).clamp(NAV_MIN, NAV_MAX);
    if w == nav_width() { return; }
    NAVW.store(w, std::sync::atomic::Ordering::Relaxed);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    layout_children(cr.right, cr.bottom);
    InvalidateRect(h, ptr::null(), 0);
    let nav = NAVWND.get() as HWND;
    if !nav.is_null() { InvalidateRect(nav, ptr::null(), 1); }
}

pub(crate) unsafe fn split_end() {
    if SPLIT.swap(false, std::sync::atomic::Ordering::Relaxed) {
        ReleaseCapture();
        if let Some(f) = navw_file() { oxyde_common::atomic::save(&f, nav_width().to_string()).log_err("rust-explorer", "largeur du volet"); }
    }
}
pub(crate) const NAV_ROW: i32 = dz::H_CONTROL;
pub(crate) const NAV_HEAD: i32 = 17; // a section break: one hairline (Explorer's pane has no section titles)

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Role { Head, Hint, FavHome, LibDefault, LibPinned, Web, Drive, NetDrive, NetPlace, Other }

/// empty path = section heading or hint; cap = (free, total) bytes of a drive
pub(crate) struct NavItem { title: String, path: PathBuf, glyph: &'static str, cap: Option<(u64, u64)>, cat: Cat, role: Role }

impl NavItem {
    fn new(cat: Cat, role: Role, title: String, path: PathBuf, glyph: &'static str) -> NavItem { NavItem { title, path, glyph, cap: None, cat, role } }
    fn key(&self) -> String { places::key(&self.path) }
}

pub(crate) const NAV_DRIVE: i32 = 64; // a drive row also shows how full it is

pub(crate) fn nav_h(it: &NavItem) -> i32 {
    sc(match it.role { Role::Head => NAV_HEAD, _ if it.cap.is_some() => NAV_DRIVE, _ => NAV_ROW })
}

thread_local! {
    pub(crate) static NAV: RefCell<Vec<NavItem>> = const { RefCell::new(Vec::new()) };
    pub(crate) static NAVWND: Cell<isize> = const { Cell::new(0) };
    pub(crate) static NAVHOT: Cell<i32> = const { Cell::new(-1) };
    pub(crate) static NAVSCROLL: Cell<i32> = const { Cell::new(0) }; // px the pane is scrolled down (many drives, #326)
    /// the item a press started on (-1: none), where it started, whether it became a drag, and the insertion slot (position in its category)
    pub(crate) static NAVDRAG: Cell<(i32, i32, bool, usize)> = const { Cell::new((-1, 0, false, 0)) };
}

pub(crate) fn rebuild() {
    let h = NAVWND.get() as HWND;
    if !h.is_null() { nav_init(h); nav_dirty(); }
}

/// Adds `p` to the favourites, or removes it when already there.
pub fn toggle_fav(p: &Path) { places::toggle_fav(p); rebuild(); }

/// Pins `p` (file or folder) to Bibliothèques, or detaches it.
pub fn toggle_lib(p: &Path) { places::toggle_lib(p); rebuild(); }

/// Reads the drives again: one was plugged in or removed (#186).
pub fn nav_refresh() {
    let h = NAVWND.get() as HWND;
    if !h.is_null() { nav_init(h); nav_dirty(); }
}

pub fn nav_window() -> isize { NAVWND.get() }

/// The pane's item at height `y` and the folder it opens (for a drop onto it).
pub fn nav_at(y: i32) -> Option<(usize, PathBuf)> { nav_hit(y).and_then(|i| nav_path(i).filter(|p| !p.is_file()).map(|p| (i, p))) }

/// Lights the item a drag is over (-1: none).
pub fn nav_hot(i: i32) {
    if NAVHOT.replace(i) != i { nav_dirty(); }
}

/// The installed Linux distributions, from the registry: asking the \\wsl.localhost share would start them.
pub(crate) fn wsl_distros() -> Vec<String> {
    use windows_sys::Win32::System::Registry::*;
    const LXSS: &str = r"Software\Microsoft\Windows\CurrentVersion\Lxss";
    let (mut out, mut k) = (vec![], ptr::null_mut());
    unsafe {
        if RegOpenKeyExW(HKEY_CURRENT_USER, w(LXSS).as_ptr(), 0, KEY_READ, &mut k) != 0 { return out; }
        for i in 0.. {
            let (mut name, mut n) = ([0u16; 64], 64u32);
            if RegEnumKeyExW(k, i, name.as_mut_ptr(), &mut n, ptr::null(), ptr::null_mut(), ptr::null_mut(), ptr::null_mut()) != 0 { break; }
            let key = format!(r"HKCU\{LXSS}\{}", String::from_utf16_lossy(&name[..n as usize]));
            out.extend(oxyde_common::reg::get_text(&key, "DistributionName").filter(|d| !d.starts_with("docker-desktop")));
        }
        RegCloseKey(k);
    }
    out
}

pub fn nav_init(h: HWND) {
    NAVWND.set(h as isize);
    let st = places::load();
    let order = |c: Cat| st.order_of(c).to_vec();
    let mut secs: Vec<(Cat, Vec<NavItem>)> = Cat::ALL.iter().map(|&c| (c, vec![])).collect();
    let mut add = |it: NavItem| secs.iter_mut().find(|(c, _)| *c == it.cat).unwrap().1.push(it);
    let name_of = |p: &Path| p.file_name().map_or_else(|| p.to_string_lossy().into_owned(), |n| n.to_string_lossy().into_owned());
    let glyph_of = |p: &Path| if p.is_dir() { ic::FOLDER } else { ic::FILE };
    // Favoris: one entry of the pane, a view of its own (the files and folders the user added are listed in it, not under it)
    add(NavItem::new(Cat::Fav, Role::FavHome, "Favoris".into(), PathBuf::from(crate::FAVS), ic::FAVORITE));
    // Bibliothèques: the known folders and the Recycle Bin, minus the detached ones, plus what the user pinned
    use windows::Win32::UI::Shell::{FOLDERID_Desktop, FOLDERID_Documents, FOLDERID_Downloads, FOLDERID_Music, FOLDERID_Pictures, FOLDERID_Videos};
    let known = [
        ("Bureau", &FOLDERID_Desktop, ic::DISPLAY),
        ("Téléchargements", &FOLDERID_Downloads, ic::DOWNLOAD),
        ("Documents", &FOLDERID_Documents, ic::FILE),
        ("Images", &FOLDERID_Pictures, ic::PICTURE),
        ("Musique", &FOLDERID_Music, ic::MUSIC),
        ("Vidéos", &FOLDERID_Videos, ic::VIDEO),
    ];
    let mut libs: Vec<NavItem> = vec![];
    for (lbl, id, g) in known {
        let Some(p) = crate::sh::known_dir(id).filter(|p| p.is_dir()) else { continue };
        libs.push(NavItem::new(Cat::Lib, Role::LibDefault, lbl.into(), p, g));
    }
    libs.push(NavItem::new(Cat::Lib, Role::LibDefault, "Corbeille".into(), PathBuf::from(crate::BIN), ic::DELETE));
    libs.retain(|it| !st.hidden.contains(&it.key()));
    for p in st.libs.iter().filter(|p| p.exists()) {
        if !libs.iter().any(|it| it.key() == places::key(p)) { libs.push(NavItem::new(Cat::Lib, Role::LibPinned, name_of(p), p.clone(), glyph_of(p))); }
    }
    for it in libs { add(it); }
    // Internet: OneDrive (personal and business), Nextcloud, SharePoint and any other Cloud Files sync root
    for c in crate::cloud::sync_roots() {
        add(NavItem::new(Cat::Web, Role::Web, c.title, c.path, c.glyph));
    }
    // Ce PC: local disks (with how full they are), Linux distributions, phones; Réseaux: mapped drives and network locations
    unsafe {
        use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
        let (mask, mut local) = (GetLogicalDrives(), vec![]);
        for i in 0..26u32 {
            if mask & (1 << i) == 0 { continue; }
            let letter = (b'A' + i as u8) as char;
            let root = format!("{letter}:\\");
            // fixed and removable disks only: asking a dead network share for its label would stall the window
            let ty = GetDriveTypeW(w(&root).as_ptr());
            if ty == 4 {
                // a mapped network drive: listed without label and size, they would stall the window while a share is down
                add(NavItem::new(Cat::Net, Role::NetDrive, format!("Lecteur réseau ({letter}:)"), PathBuf::from(root), ic::NETWORK_DRIVE));
                continue;
            }
            if !matches!(ty, 2 | 3) { continue; }
            // nom et place libre : dernière valeur connue ; un thread les relit (voir `drives`)
            let drives::Info { label: name, cap } = drives::cached(letter);
            local.push(letter);
            let base = if name.is_empty() { "Disque local" } else { &name };
            let mut it = NavItem::new(Cat::Pc, Role::Drive, format!("{base} ({letter}:)"), PathBuf::from(root), if ty == 2 { ic::USB } else { ic::DRIVE }); // 2 = removable: a stick or a card
            it.cap = cap;
            add(it);
        }
        drives::refresh(windows_sys::Win32::UI::WindowsAndMessaging::GetParent(h), local);
    }
    for n in crate::cloud::network_places() {
        add(NavItem::new(Cat::Net, Role::NetPlace, n.title, n.path, n.glyph));
    }
    for d in wsl_distros() {
        add(NavItem::new(Cat::Pc, Role::Other, d.clone(), PathBuf::from(format!(r"\\wsl.localhost\{d}\")), ic::TERMINAL));
    }
    if !crate::sh::portable_devices().is_empty() {
        add(NavItem::new(Cat::Pc, Role::Other, "Appareils portables".into(), PathBuf::from(crate::sh::PORTABLE), ic::PHONE));
    }
    let mut v = vec![];
    for (c, mut items) in secs {
        if items.is_empty() { continue; }
        places::arrange(&mut items, |it| it.key(), |it| it.title.clone(), &order(c));
        if c != Cat::Fav { v.push(NavItem::new(c, Role::Head, c.title().into(), PathBuf::new(), "")); }
        v.extend(items);
    }
    NAV.with_borrow_mut(|n| *n = v);
    // aperçu seulement (captures) : volet déjà défilé de N pixels
    if places::preview() && let Some(n) = env::var("OXYDE_NAV_SCROLL").ok().and_then(|v| v.parse::<i32>().ok()) { NAVSCROLL.set(n); }
}

pub fn nav_wnd() -> HWND { NAVWND.get() as HWND }

pub fn nav_path(i: usize) -> Option<PathBuf> {
    NAV.with_borrow(|n| n.get(i).map(|x| x.path.clone()).filter(|p| !p.as_os_str().is_empty()))
}

pub fn nav_dirty() {
    let h = NAVWND.get() as HWND;
    if !h.is_null() { unsafe { InvalidateRect(h, ptr::null(), 0) }; }
}

/// Chrome on top, the pane on the left (hidden when the window is narrow), the list takes the rest.
pub unsafe fn layout_children(cw: i32, ch: i32) {
    let (chrome, list) = ST.with(|c| c.try_borrow().map_or((ptr::null_mut(), ptr::null_mut()), |s| (s.tab, s.list)));
    let nav = NAVWND.get() as HWND;
    let (top, status) = (sc(CHROME_H), sc(STATUS_H));
    let nw = nav_w(cw);
    let h = (ch - top - status).max(0);
    MoveWindow(chrome, 0, 0, cw, top, 1);
    // the side pane starts under the toolbar row and covers the chrome's left part: the command row is only above the list
    let nav_top = sc(TOP_H);
    SetWindowPos(nav, HWND_TOP, 0, nav_top, nw, (ch - nav_top - status).max(0), SWP_NOACTIVATE); // above the chrome it overlaps
    // the list is a card: inset from the pane, the chrome and the status line, with rounded corners
    let m = sc(dz::SP_2);
    MoveWindow(list, nw + m, top + m, (cw - nw - 2 * m).max(0), (h - 2 * m).max(0), 1);
    round_region(list);
    fit_columns(list);
    InvalidateRect(GetParent(list), ptr::null(), 0); // the card's border follows the list
}

/// The pane's scroll offset after moving by `by` px: never past the first or the last item.
pub(crate) fn nav_clamp(cur: i32, by: i32, content: i32, view: i32) -> i32 {
    (cur + by).min(content - view).max(0)
}

pub(crate) unsafe fn nav_scroll(hwnd: HWND, by: i32) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    let content = NAV.with_borrow(|n| n.iter().map(nav_h).sum::<i32>()) + sc(dz::ESP_16);
    let s = nav_clamp(NAVSCROLL.get(), by, content, cr.bottom);
    if NAVSCROLL.replace(s) != s { InvalidateRect(hwnd, ptr::null(), 0); }
}

/// Row (heading, hint or item) under y.
pub(crate) fn nav_row_at(y: i32) -> Option<usize> {
    let mut top = sc(dz::ESP_8) - NAVSCROLL.get();
    NAV.with_borrow(|n| {
        for (i, it) in n.iter().enumerate() {
            let hgt = nav_h(it);
            if y >= top && y < top + hgt { return Some(i); }
            top += hgt;
        }
        None
    })
}

/// Item under y (None over headings or empty space).
pub(crate) fn nav_hit(y: i32) -> Option<usize> {
    nav_row_at(y).filter(|&i| NAV.with_borrow(|n| !n[i].path.as_os_str().is_empty()))
}

/// Top of row `i` in the pane's client area.
pub(crate) fn nav_top(i: usize) -> i32 {
    NAV.with_borrow(|n| sc(dz::ESP_8) - NAVSCROLL.get() + n.iter().take(i).map(nav_h).sum::<i32>())
}

/// Where a dragged item would land: the insertion slot (0..=count) among the items of its category, from pointer height `y`.
pub(crate) fn nav_slot(src: usize, y: i32) -> usize {
    let cat = NAV.with_borrow(|n| n[src].cat);
    let rows: Vec<usize> = NAV.with_borrow(|n| (0..n.len()).filter(|&i| n[i].cat == cat && !n[i].path.as_os_str().is_empty()).collect());
    rows.iter().filter(|&&i| nav_top(i) + nav_h_of(i) / 2 < y).count()
}

pub(crate) fn nav_h_of(i: usize) -> i32 { NAV.with_borrow(|n| nav_h(&n[i])) }

/// Keys of a category's items, in the order shown.
pub(crate) fn nav_keys(cat: Cat) -> Vec<String> {
    NAV.with_borrow(|n| n.iter().filter(|it| it.cat == cat && !it.path.as_os_str().is_empty()).map(|it| it.key()).collect())
}

pub(crate) fn nav_set_order(cat: Cat, keys: Vec<String>) {
    let mut st = places::load();
    st.set_order(cat, keys);
    places::save(&st);
    rebuild();
}

pub(crate) const NAV_TAB: u32 = 0x9101;
pub(crate) const NAV_FAV: u32 = 0x9103;
pub(crate) const NAV_EJECT: u32 = 0x9102;

/// Right click in the pane: the item's own menu (open, move up / down, favourites, detach / disconnect).
/// Returns the item to open when "Ouvrir" is picked.
pub unsafe fn nav_context(h: HWND, i: usize) -> Option<PathBuf> {
    let (cat, role, path, key) = NAV.with_borrow(|n| n.get(i).map(|it| (it.cat, it.role, it.path.clone(), it.key())))?;
    match role {
        Role::Hint | Role::FavHome => return None,
        Role::Head => {
            if cat == Cat::Lib && !places::load().hidden.is_empty() {
                let m = CreatePopupMenu();
                menu::item(m, 1, ic::REFRESH, "Restaurer les éléments par défaut", false);
                if menu::track(h, m) == 1 { places::restore_libs(); rebuild(); }
            }
            return None;
        }
        _ => {}
    }
    let keys = nav_keys(cat);
    let pos = keys.iter().position(|k| *k == key)?;
    let _ = pos;
    let real = !is_bin(&path) && !sh::is_portable(&path) && !matches!(role, Role::NetDrive | Role::NetPlace | Role::FavHome | Role::Other);
    let faved = places::is_fav(&path);
    let fav_label = if faved { "Retirer des favoris" } else { "Ajouter aux favoris" };
    let pick = if role == Role::Drive {
        // a disk keeps the system's own menu (Eject, Format, Properties...), with ours on top
        let mut extra = vec![(NAV_TAB, "Ouvrir dans un nouvel onglet"), (NAV_FAV, fav_label)];
        if windows_sys::Win32::Storage::FileSystem::GetDriveTypeW(w(&path.to_string_lossy()).as_ptr()) == 2 { extra.insert(0, (NAV_EJECT, "Éjecter")); } // DRIVE_REMOVABLE
        let r = sh::show(h, std::slice::from_ref(&path), &extra).ok().flatten().unwrap_or(0);
        nav_init(nav_wnd());
        nav_dirty();
        r
    } else {
        let m = CreatePopupMenu();
        menu::item(m, 1, ic::FOLDER_OPEN, "Ouvrir", false);
        menu::item(m, NAV_TAB as usize, ic::FOLDER_OPEN, "Ouvrir dans un nouvel onglet", false);
        menu::sep(m);
        if real { menu::item(m, NAV_FAV as usize, ic::PIN, fav_label, false); }
        match role {
            Role::LibDefault | Role::LibPinned => menu::item(m, 5, ic::REMOVE, "Détacher", false),
            Role::NetDrive => menu::item(m, 5, ic::REMOVE, "Déconnecter", false),
            _ => {}
        }
        menu::track(h, m) as u32
    };
    match pick {
        1 => return Some(path),
        NAV_TAB => return Some(PathBuf::from(format!("\u{1}tab\u{1}{}", path.display()))),
        NAV_EJECT => {
            if sh::eject(h as _, &path).is_err() { crate::warn(h, "Impossible d’éjecter : le lecteur est utilisé par un programme. Fermez les fichiers ouverts, puis réessayez."); }
            nav_init(nav_wnd());
        }
        NAV_FAV => { places::toggle_fav(&path); rebuild(); }
        5 => match role {
            Role::LibDefault | Role::LibPinned => { places::detach_lib(&path); rebuild(); }
            Role::NetDrive => {
                let root = path.to_string_lossy().trim_end_matches('\\').to_string(); // "Z:"
                // CONNECT_UPDATE_PROFILE: the drive does not come back at the next sign-in
                if windows_sys::Win32::NetworkManagement::WNet::WNetCancelConnection2W(w(&root).as_ptr(), 1, 0) == 0 {
                    if cur_dir().to_string_lossy().to_lowercase().starts_with(&root.to_lowercase()) {
                        load(h, PathBuf::from(env::var_os("USERPROFILE").unwrap_or_default()));
                    }
                } else {
                    warn(h, "Impossible de déconnecter ce lecteur réseau : un fichier ou un dossier y est peut-être encore ouvert.");
                }
                rebuild();
            }
            _ => {}
        },
        _ => {}
    }
    None
}

pub(crate) unsafe fn paint_nav(hwnd: HWND) {
    nav_scroll(hwnd, 0); // the window grew or a drive left: back inside the list
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(hwnd, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(hwnd, &mut cr);
    BUSY.set(false);
    let (dc, bmp) = (CreateCompatibleDC(wdc), backbuf(1, wdc, cr.right.max(1), cr.bottom.max(1)));
    let old = SelectObject(dc, bmp);
    let bg = CreateSolidBrush(dz::side());
    FillRect(dc, &cr, bg);
    DeleteObject(bg);
    SetBkMode(dc, TRANSPARENT as i32);
    let (f_txt, f_head, f_glyph, f_small) = (tfont(dz::FILE_TEXT) as HFONT, tfont(CAPTION_STRONG) as HFONT, gfont(dz::ICON_S) as HFONT, tfont(dz::CAPTION) as HFONT);
    let of = SelectObject(dc, f_txt);
    // where we are = the deepest item that contains the current folder
    let cur = ST.with(|c| c.try_borrow().ok().map(|s| s.dir.to_string_lossy().to_lowercase())).unwrap_or_default();
    let hot = NAVHOT.get();
    NAV.with_borrow(|n| {
        let here = n.iter().enumerate().filter(|(_, it)| !it.path.as_os_str().is_empty() && cur.starts_with(&it.path.to_string_lossy().to_lowercase())).max_by_key(|(_, it)| it.path.as_os_str().len()).map(|(i, _)| i);
        let mut y = sc(dz::ESP_8) - NAVSCROLL.get();
        for (i, it) in n.iter().enumerate() {
            if it.role == Role::Head {
                if y > sc(dz::ESP_8) {
                    fill(dc, rc(sc(dz::ESP_12), y + sc(NAV_HEAD) / 2, cr.right - sc(dz::ESP_12), y + sc(NAV_HEAD) / 2 + 1), dz::divider(), 0);
                }
                y += sc(NAV_HEAD);
                continue;
            }
            if it.role == Role::Hint {
                SelectObject(dc, f_small);
                text(dc, &it.title, rc(sc(dz::SP_4), y, cr.right - sc(dz::SP_2), y + sc(NAV_ROW)), pal().dim, DT_LEFT);
                y += sc(NAV_ROW);
                continue;
            }
            let hgt = nav_h(it);
            let r = rc(sc(dz::ESP_8), y, cr.right - sc(dz::ESP_8), y + hgt);
            let (th, ta) = (hv(5000 + i as i32, hot == i as i32), hv(6000 + i as i32, here == Some(i)));
            let line = rc(r.left, y, r.right, y + sc(NAV_ROW)); // the title line (a drive has its usage bar below it)
            // hover: fond_3; current place: selected() + full text; no marker (charter, vertical menu)
            if th > 0.5 || ta > 0.5 { fill(dc, if it.cap.is_some() { r } else { line }, if ta > 0.5 { dz::selected() } else { dz::row_hover() }, rr(dz::R_CONTROL)); }
            let tx = r.left + sc(dz::ESP_12 + dz::ICON_S + dz::ESP_8); // icon 16 + 8, like the charter's side menu line
            SelectObject(dc, f_glyph);
            text(dc, it.glyph, rc(r.left + sc(dz::ESP_12), line.top, r.left + sc(dz::ESP_12 + dz::ICON_S), line.bottom), dz::glyphe_teinte(it.glyph).unwrap_or(dz::atone()), DT_CENTER);
            SelectObject(dc, f_txt);
            text(dc, &it.title, rc(tx, line.top, r.right - sc(dz::ESP_8), line.bottom), dz::texte(), DT_LEFT);
            if let Some((free, total)) = it.cap {
                // usage bar like Windows' "This PC": accent, red once the drive is more than 90 % full
                let used = 1.0 - free as f32 / total as f32;
                let bar = rc(tx, y + sc(NAV_ROW), r.right - sc(dz::SP_4), y + sc(NAV_ROW + G6));
                fill(dc, bar, if ta > 0.5 { mix(dz::selected(), dz::texte(), 0.12) } else { dz::bord() }, rr(dz::R_PILL));
                let fw = ((bar.right - bar.left) as f32 * used) as i32;
                fill(dc, rc(bar.left, bar.top, bar.left + fw.max(sc(dz::ESP_6)), bar.bottom), if used > 0.9 { dz::erreur() } else { dz::anthracite() }, rr(dz::R_PILL));
                SelectObject(dc, f_small);
                text(dc, &places::cap_text(free, total), rc(bar.left, bar.bottom + sc(dz::SP_1), r.right - sc(dz::SP_2), y + hgt - sc(dz::SP_1)), dz::atone(), DT_LEFT);
            }
            y += hgt;
        }
    });
    let (src, _, dragging, slot) = NAVDRAG.get();
    if dragging && src >= 0 {
        // insertion line among the items of the dragged item's category
        let src = src as usize;
        let rows: Vec<usize> = NAV.with_borrow(|n| (0..n.len()).filter(|&i| n[i].cat == n[src].cat && !n[i].path.as_os_str().is_empty()).collect());
        let ly = match rows.get(slot) { Some(&i) => Some(nav_top(i)), None => rows.last().map(|&i| nav_top(i) + nav_h_of(i)) };
        if let Some(ly) = ly { fill(dc, rc(sc(dz::SP_3), ly - 1, cr.right - sc(dz::SP_3), ly + 1), dz::anthracite(), rr(dz::R_PILL)); }
    }
    fill(dc, rc(cr.right - 1, 0, cr.right, cr.bottom), dz::divider(), 0); // hairline between the pane and the list
    BitBlt(wdc, 0, 0, cr.right, cr.bottom, dc, 0, 0, SRCCOPY);
    SelectObject(dc, of);
    for f in [f_txt, f_head, f_glyph, f_small] { DeleteObject(f); }
    SelectObject(dc, old);
    DeleteDC(dc); // the bitmap stays in BACKBUF for the next paint
    if BUSY.get() { SetTimer(hwnd, 4, 16, None); } else { KillTimer(hwnd, 4); }
    EndPaint(hwnd, &ps);
}

pub unsafe extern "system" fn nav_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let y = ((lp >> 16) & 0xFFFF) as i16 as i32;
    match m {
        WM_PAINT => paint_nav(h),
        WM_ERASEBKGND => return 1,
        WM_TIMER if wp == 4 => { InvalidateRect(h, ptr::null(), 0); }
        WM_MOUSEMOVE if NAVDRAG.get().0 >= 0 && wp & 1 != 0 => {
            let (src, y0, dragging, _) = NAVDRAG.get();
            if dragging || (y - y0).abs() > sc(dz::ESP_6) {
                if !dragging { SetCapture(h); }
                NAVDRAG.set((src, y0, true, nav_slot(src as usize, y)));
                InvalidateRect(h, ptr::null(), 0);
            }
        }
        WM_MOUSEMOVE => {
            let k = nav_hit(y).map_or(-1, |i| i as i32);
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            if NAVHOT.replace(k) != k { InvalidateRect(h, ptr::null(), 0); }
        }
        WM_MOUSELEAVE => { NAVHOT.set(-1); InvalidateRect(h, ptr::null(), 0); }
        // one wheel notch (120) = two rows
        WM_MOUSEWHEEL => nav_scroll(h, -i32::from((wp >> 16) as u16 as i16) * sc(NAV_ROW * G2) / 120),
        WM_RBUTTONUP => {
            if let Some(i) = nav_row_at(y) { PostMessageW(GetParent(h), WM_UI, 22, i as isize); }
        }
        // middle click on an item: its folder opens in a new tab
        WM_MBUTTONUP => {
            if let Some(i) = nav_hit(y) { PostMessageW(GetParent(h), WM_UI, 24, i as isize); }
        }
        // a press on an item opens it on release, unless it became a drag (reordering inside its category)
        WM_LBUTTONDOWN => {
            if let Some(i) = nav_hit(y) {
                PRESS.set((5000 + i as i32, now()));
                NAVDRAG.set((i as i32, y, false, 0));
                InvalidateRect(h, ptr::null(), 0);
            }
        }
        WM_LBUTTONUP => {
            let (src, _, dragging, slot) = NAVDRAG.replace((-1, 0, false, 0));
            if src >= 0 {
                if dragging {
                    ReleaseCapture();
                    let cat = NAV.with_borrow(|n| n[src as usize].cat);
                    let k = NAV.with_borrow(|n| n[src as usize].key());
                    nav_set_order(cat, places::dropped(&nav_keys(cat), &k, slot));
                } else if nav_hit(y) == Some(src as usize) {
                    PostMessageW(GetParent(h), WM_UI, 20, src as isize);
                }
            }
        }
        0x0215 /* WM_CAPTURECHANGED */ => { NAVDRAG.set((-1, 0, false, 0)); InvalidateRect(h, ptr::null(), 0); }
        _ => return DefWindowProcW(h, m, wp, lp),
    }
    0
}

#[cfg(test)]
mod nav_tests {
    #[test]
    fn pane_scroll_stays_inside_the_list() {
        use super::nav_clamp;
        assert_eq!(nav_clamp(0, -50, 900, 400), 0);
        assert_eq!(nav_clamp(0, 50, 900, 400), 50);
        assert_eq!(nav_clamp(480, 50, 900, 400), 500);
        assert_eq!(nav_clamp(500, 0, 300, 400), 0); // everything fits
    }
}
