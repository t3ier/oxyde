//! The rows of a folder: reading, sorting, grouping by date, and the text of the Type / Size / Date columns.
use oxyde_common::guard::LockExt;
use super::*;

#[derive(Clone)]
pub(crate) struct Row { pub(crate) name: String, pub(crate) dir: bool, pub(crate) size: u64, pub(crate) time: u64, pub(crate) icon: i32, pub(crate) thumb: i32, pub(crate) hdr: bool, pub(crate) attr: u32 } // time: FILETIME ticks; thumb: -2 not asked, -1 asked, >=0 image-list index


pub(crate) fn row(name: String, m: Option<&fs::Metadata>) -> Row {
    Row { name, dir: m.is_some_and(|m| m.is_dir()), size: m.map_or(0, |m| m.len()), time: m.map_or(0, |m| m.last_write_time()), icon: -1, thumb: -2, hdr: false, attr: m.map_or(0, |m| m.file_attributes()) }
}

/// Folders first (unless sorting by date, or "Folders first" is off in the folder's menu, #162); inside each group by the column (0 name, 1 size, 2 modified), ties by name.
pub(crate) fn sort_rows(rows: &mut [Row], col: usize, asc: bool) {
    use std::cmp::Ordering::Equal;
    let mixed = mixed_marker();
    // the keys are built once per row (no allocation per comparison)
    let mut v: Vec<(String, String, Row)> = rows.iter_mut().map(|r| {
        let name = r.name.rsplit('\\').next().unwrap_or("").to_lowercase();
        let kind = if col == 2 { type_text(&r.name, r.dir) } else { String::new() };
        (name, kind, std::mem::replace(r, row(String::new(), None)))
    }).collect();
    v.sort_by(|a, b| {
        let o = match col { 1 => a.2.time.cmp(&b.2.time), 2 => a.1.cmp(&b.1), 3 => a.2.size.cmp(&b.2.size), _ => a.0.cmp(&b.0) };
        let dirs = if mixed || col == 1 { Equal } else { (!a.2.dir).cmp(&!b.2.dir) };
        dirs.then(if asc { o } else { o.reverse() }).then_with(|| a.0.cmp(&b.0))
    });
    for (slot, (_, _, r)) in rows.iter_mut().zip(v) { *slot = r; }
    // grouped by date: the groups are contiguous (the stable sort keeps the order above inside each one)
    if group_on() { bucket_refresh(); rows.sort_by_cached_key(|r| bucket(r.time)); }
}


pub(crate) const DAY: i64 = 864_000_000_000; // FILETIME ticks per day
/// The date headings of "Group by date", in bucket order: shown above the rows of each group.
pub(crate) fn bucket_name(i: usize) -> &'static str {
    [
        "Aujourd’hui",
        "Hier",
        "Plus tôt cette semaine",
        "La semaine dernière",
        "Plus tôt ce mois-ci",
        "Le mois dernier",
        "Plus tôt cette année",
        "Il y a longtemps",
    ][i]
}

thread_local! {
    pub(crate) static BCTX: std::cell::Cell<(i64, i64)> = const { std::cell::Cell::new((0, 0)) }; // (today's local day number, local - UTC in ticks)
}

/// One window, every folder a tab of it (#313).
pub(crate) fn mixed_marker() -> bool { cfg_on("folders-mixed") }
pub(crate) fn group_marker() -> bool { cfg_on("group-by-date") }
pub(crate) static THUMBS: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // thumbnail view: no headings
pub(crate) fn group_on() -> bool { !THUMBS.load(Relaxed) && group_marker() }

/// Takes "now" and the time zone offset once, so bucket() is plain arithmetic while a folder is sorted and painted.
pub(crate) fn bucket_refresh() {
    use windows_sys::Win32::{Foundation::FILETIME, Storage::FileSystem::FileTimeToLocalFileTime};
    let now = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_nanos() / 100) as i64) + 116_444_736_000_000_000;
    let (utc, mut local) = (FILETIME { dwLowDateTime: now as u32, dwHighDateTime: (now >> 32) as u32 }, FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 });
    let off = if unsafe { FileTimeToLocalFileTime(&utc, &mut local) } != 0 { ((local.dwHighDateTime as i64) << 32 | local.dwLowDateTime as i64) - now } else { 0 };
    BCTX.set(((now + off) / DAY, off));
}

/// Index into BUCKETS of a FILETIME (UTC ticks).
pub(crate) fn bucket(time: u64) -> i32 {
    let (today, off) = BCTX.get();
    match today - (time as i64 + off) / DAY {
        i64::MIN..=0 => 0,
        1 => 1,
        2..=6 => 2,
        7..=13 => 3,
        14..=29 => 4,
        30..=59 => 5,
        60..=364 => 6,
        _ => 7,
    }
}

/// A heading row ("Today", ...) before the first row of each date group. Its name starts with '?', which no file can have.
pub(crate) fn add_headers(rows: &mut Vec<Row>) {
    // sorted by "Modifié le" without grouping: a heading with the date between two different days
    let by_day = !group_on() && SORT_COL.load(Relaxed) == 1 && !THUMBS.load(Relaxed);
    if !group_on() && !by_day { return; }
    bucket_refresh();
    let off = BCTX.get().1;
    let mut out = Vec::with_capacity(rows.len() + 8);
    let mut last: i64 = -1;
    for r in rows.drain(..) {
        let b = if by_day { (r.time as i64 + off) / DAY } else { bucket(r.time) as i64 };
        if b != last {
            last = b;
            let title = if by_day { ui::day_title(r.time) } else { bucket_name(b as usize).to_string() };
            out.push(Row { name: format!("?{title}"), dir: false, size: 0, time: 0, icon: -1, thumb: -1, hdr: true, attr: 0 });
        }
        out.push(r);
    }
    *rows = out;
}

/// Où poser la sélection quand le clavier arrive sur la ligne `i` : None si elle porte un fichier ; pour un titre, la première
/// ligne de fichier dans le sens de la touche, à défaut dans l'autre sens (le titre en tête de liste).
pub(crate) fn past_heading(len: usize, i: usize, down: bool, hdr: impl Fn(usize) -> bool) -> Option<usize> {
    if i >= len || !hdr(i) { return None; }
    let after = (i + 1..len).find(|&k| !hdr(k));
    let before = (0..i).rev().find(|&k| !hdr(k));
    if down { after.or(before) } else { before.or(after) }
}

/// Global et non par thread : le tri par Type tourne sur un nouveau thread à chaque listing et redemanderait tout à Windows.
static TYPES: std::sync::Mutex<Option<std::collections::HashMap<String, String>>> = std::sync::Mutex::new(None);
/// Explorer's "Type" column: the name Windows gives the extension ("Fichier système"), "Dossier de fichiers" for a folder.
pub(crate) fn type_text(name: &str, dir: bool) -> String {
    if dir { return "Dossier de fichiers".into(); }
    let file = name.rsplit('\\').next().unwrap_or(name);
    let ext = file.rsplit_once('.').filter(|(stem, e)| !stem.is_empty() && !e.is_empty()).map(|(_, e)| e.to_lowercase());
    let key = ext.clone().unwrap_or_default();
    if let Some(t) = TYPES.lock_safe().as_ref().and_then(|m| m.get(&key).cloned()) { return t; }
    // the type name Windows gives the extension ("Fichier système", "Image JPEG"), asked once per extension
    let t = unsafe {
        use windows_sys::Win32::UI::Shell::{SHFILEINFOW, SHGetFileInfoW, SHGFI_TYPENAME, SHGFI_USEFILEATTRIBUTES};
        let mut fi: SHFILEINFOW = std::mem::zeroed();
        let probe = w(&format!("x.{}", ext.as_deref().unwrap_or("")));
        let ok = ext.is_some() && SHGetFileInfoW(probe.as_ptr(), 0x80, &mut fi, size_of::<SHFILEINFOW>() as u32, SHGFI_TYPENAME | SHGFI_USEFILEATTRIBUTES) != 0; // FILE_ATTRIBUTE_NORMAL
        let n = fi.szTypeName.iter().position(|&c| c == 0).unwrap_or(0);
        if ok && n > 0 { String::from_utf16_lossy(&fi.szTypeName[..n]) } else { ext.as_ref().map_or("Fichier".into(), |e| format!("Fichier {}", e.to_uppercase())) }
    };
    TYPES.lock_safe().get_or_insert_with(Default::default).insert(key, t.clone());
    t
}

/// La colonne « Taille » : en Ko jusqu'1 Mo comme l'Explorateur de Windows (un petit fichier n'est jamais « 0 Ko »), au-delà la taille commune.
pub(crate) fn size_text(b: u64) -> String {
    if b == 0 { "0 o".into() } else if b < 1 << 20 { format!("{} Ko", b.div_ceil(1024)) } else { oxyde_common::fmt::size_fr(b) }
}

pub(crate) fn date_text(ft: u64) -> String {
    use windows_sys::Win32::{Foundation::{FILETIME, SYSTEMTIME}, System::Time::{FileTimeToSystemTime, SystemTimeToTzSpecificLocalTime}};
    if ft == 0 { return String::new(); }
    unsafe {
        let f = FILETIME { dwLowDateTime: ft as u32, dwHighDateTime: (ft >> 32) as u32 };
        let (mut u, mut l): (SYSTEMTIME, SYSTEMTIME) = (std::mem::zeroed(), std::mem::zeroed());
        if FileTimeToSystemTime(&f, &mut u) == 0 || SystemTimeToTzSpecificLocalTime(ptr::null(), &u, &mut l) == 0 { return String::new(); }
        format!("{:04}-{:02}-{:02} {:02}:{:02}", l.wYear, l.wMonth, l.wDay, l.wHour, l.wMinute)
    }
}

/// Rows of `dir`, folders first.
/// None = `dir` itself is unreadable.
pub(crate) fn rows_of(dir: &PathBuf) -> Option<Vec<Row>> {
    if is_favs(dir) {
        let mut rows: Vec<Row> = places::load().favs.iter().filter_map(|p| fs::metadata(p).ok().map(|m| row(p.to_string_lossy().into_owned(), Some(&m)))).collect();
        sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
        return Some(rows);
    }
    if sh::is_portable(dir) {
        let mut rows: Vec<Row> = sh::portable_rows(dir)?.into_iter().map(|(name, folder)| Row { name, dir: folder, size: 0, time: 0, icon: -1, thumb: -2, hdr: false, attr: 0 }).collect();
        sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
        return Some(rows);
    }
    if crate::net::unreachable(dir) { return None; }
    let mut rows = vec![];
    let see = visibility();
    for e in fs::read_dir(dir).ok()?.flatten() {
        let m = e.metadata().ok();
        if !shown(m.as_ref().map_or(0, |m| m.file_attributes()), see) { continue; }
        rows.push(row(e.file_name().to_string_lossy().into_owned(), m.as_ref()));
    }
    sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
    add_headers(&mut rows);
    Some(rows)
}

/// Relit les réglages d'affichage : (fichiers cachés visibles, fichiers système visibles).
fn visibility() -> (bool, bool) {
    SHOW_HIDDEN_CFG.store(cfg_on("show-hidden"), Relaxed);
    SHOW_SYSTEM.store(cfg_on("show-system"), Relaxed);
    HIDE_EXT.store(cfg_on("hide-extensions"), Relaxed);
    (SHOW_HIDDEN.load(Relaxed) || SHOW_HIDDEN_CFG.load(Relaxed), SHOW_SYSTEM.load(Relaxed))
}

/// A protected system file (FILE_ATTRIBUTE_SYSTEM) needs its own setting, a hidden one (FILE_ATTRIBUTE_HIDDEN) the other.
fn shown(attr: u32, (hidden_ok, system_ok): (bool, bool)) -> bool {
    !((attr & 4 != 0 && !system_ok) || (attr & 4 == 0 && attr & 2 != 0 && !hidden_ok))
}

/// Le dossier après un changement signalé par la surveillance : seuls les fichiers `names` sont relus sur le disque, les
/// autres lignes (`rows`, sans titres) sont gardées. Relire 100 000 entrées pour un fichier téléchargé coûtait un listing entier.
pub(crate) fn patched(dir: &std::path::Path, mut rows: Vec<Row>, names: &[String]) -> Vec<Row> {
    let see = visibility();
    let changed: std::collections::HashSet<String> = names.iter().map(|n| n.to_lowercase()).collect();
    rows.retain(|r| !r.hdr && !changed.contains(&r.name.to_lowercase()));
    for r in &mut rows { r.thumb = -2; } // les vignettes sont refaites avec la liste : leurs index ne valent plus
    let mut seen = std::collections::HashSet::new();
    for n in names.iter().filter(|n| seen.insert(n.to_lowercase())) {
        // absent : le fichier a été supprimé ou renommé, sa ligne est déjà retirée
        if let Some(m) = fs::symlink_metadata(dir.join(n)).ok().filter(|m| shown(m.file_attributes(), see)) { rows.push(row(n.clone(), Some(&m))); }
    }
    sort_rows(&mut rows, SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
    add_headers(&mut rows);
    rows
}

/// True when the two listings show the same thing: same names, kinds, dates, attributes, and sizes of files (the size of a folder is
/// filled in later by the background walk, so it is not compared).
pub(crate) fn same_listing(a: &[Row], b: &[Row]) -> bool {
    let (mut a, mut b) = (a.iter().filter(|r| !r.hdr), b.iter().filter(|r| !r.hdr));
    loop {
        match (a.next(), b.next()) {
            (None, None) => return true,
            (Some(x), Some(y)) if x.name == y.name && x.dir == y.dir && x.time == y.time && x.attr == y.attr && (x.dir || x.size == y.size) => {}
            _ => return false,
        }
    }
}

/// True for a folder read with plain `read_dir` (so safe to list on a worker thread). Favourites, the Recycle Bin and phones go
/// through shell objects that belong to the UI thread.
pub(crate) fn is_plain(dir: &std::path::Path) -> bool {
    !is_favs(dir) && !is_bin(dir) && !sh::is_portable(&dir.to_path_buf())
}
