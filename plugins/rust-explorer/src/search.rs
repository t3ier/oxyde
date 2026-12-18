//! Search: "? terms" asks the NTFS index service (rs), with a local walk as the fallback.
use super::*;

/// Asks the rust-search service of drive `d` (see plugins/rust-search): terms in, one path per line out.
/// None = no service for that drive or no access (its pipe is admin-only unless started with --allow).
pub(crate) fn ask(d: char, q: &str) -> Option<String> {
    use std::{fs::OpenOptions, io::{Read, Write}};
    let mut p = OpenOptions::new().read(true).write(true).open(format!(r"\\.\pipe\rs-search-{d}")).ok()?;
    p.write_all(q.as_bytes()).ok()?;
    let (mut out, mut chunk) = (Vec::new(), [0u8; 1 << 16]);
    // the server ends its reply by hanging up, which surfaces as a read error: treat any error as EOF
    while let Ok(n @ 1..) = p.read(&mut chunk) { out.extend_from_slice(&chunk[..n]); }
    Some(String::from_utf8_lossy(&out).into_owned())
}

/// What a search found, ready to put on screen.
pub(crate) struct Found { pub q: String, pub era: u32, rows: Vec<Row>, more: String, indexed: bool }

/// A search slower than this is finished later, from the message loop (WM_FOUND): a stuck service or a sleeping disk never
/// freezes the window.
const SEARCH_WAIT: std::time::Duration = std::time::Duration::from_millis(250);

/// The worker's part: asks every drive's service (rows hold absolute paths, so joining them onto the current dir still yields the
/// right file), or walks `dir` when no service answers. No UI access here.
fn gather(q: String, era: u32, dir: PathBuf) -> Found {
    let mut rows = vec![];
    let mut more = String::new();
    let mut indexed = false; // some drive had a rust-search service
    for d in 'A'..='Z' {
        let Some(reply) = ask(d, &q) else { continue };
        indexed = true;
        for line in reply.lines() {
            if line.starts_with("... ") { more = format!(", {}", line.trim_start_matches("... ")); continue; }
            let m = fs::metadata(line).ok();
            rows.push(row(line.to_string(), m.as_ref()));
        }
    }
    if !indexed {
        // no rust-search installed: look through the current folder and below instead
        let (local, cut, flipped) = local_search(&dir, &q);
        if flipped { more = format!(" pour « {} »", flip_layout(&q)); } // typed in the wrong layout: shown what was meant
        rows = local;
        if cut { more += ", arrêtée tôt : affinez la recherche"; }
    }
    Found { q, era, rows, more, indexed }
}

/// Runs the search; the list shows the hits as soon as they are in. Never call with ST borrowed.
pub(crate) fn search(h: HWND, q: &str) {
    let era = LOAD_ERA.fetch_add(1, Relaxed) + 1; // like a folder load: an older result that arrives late is dropped
    let (hw, dir, qq) = (h as usize, cur_dir(), q.to_string());
    let late = move |f: Found| { oxyde_common::ui_post::post(hw as HWND, WM_FOUND, f); };
    if let Some(f) = pending::run(move || gather(qq, era, dir), late, SEARCH_WAIT) {
        show(h, f);
    } else {
        unsafe { SetWindowTextW(h, w(&format!("recherche : {q} - en cours…")).as_ptr()) };
    }
}

/// A search came back: shown unless another load or search was started since.
pub(crate) fn found(h: HWND, f: Found) {
    if f.era == LOAD_ERA.load(Relaxed) { show(h, f); }
}

fn show(h: HWND, f: Found) {
    let Found { q, rows, more, indexed, .. } = f;
    let n = rows.len();
    let where_ = if indexed { "" } else { " dans ce dossier" };
    let title = if n == 0 {
        format!("recherche : {} - aucun résultat{}", q, where_)
    } else {
        format!("recherche : {} - {} résultats{}{}", q, n, where_, more)
    };
    ui::set_search(Some(q));
    unsafe { SetWindowTextW(h, w(&title).as_ptr()) };
    let list = ST.with_borrow_mut(|st| { st.rows = rows; st.list });
    reset_thumbs();
    put(list, LVM_DELETEALLITEMS, 0, 0);
    put(list, LVM_SETITEMCOUNT, n, 0);
}

/// The same keys typed in the other layout (QWERTY <-> ЙЦУКЕН): "сфкпщ" -> "cargo", "ljrevtyns" -> "документы".
pub(crate) fn flip_layout(q: &str) -> String {
    let en: Vec<char> = "qwertyuiop[]asdfghjkl;'zxcvbnm,.`QWERTYUIOP{}ASDFGHJKL:\"ZXCVBNM<>~".chars().collect();
    let ru: Vec<char> = "йцукенгшщзхъфывапролджэячсмитьбюёЙЦУКЕНГШЩЗХЪФЫВАПРОЛДЖЭЯЧСМИТЬБЮЁ".chars().collect();
    q.chars().map(|c| en.iter().position(|&x| x == c).map(|i| ru[i]).or_else(|| ru.iter().position(|&x| x == c).map(|i| en[i])).unwrap_or(c)).collect()
}

/// Files and folders under `dir` whose name contains `q` (any case), as rows with absolute names. Walks breadth-first and
/// stops after LOCAL_MAX hits or LOCAL_MS so a search from C:\ cannot hang the window. The same walk also matches `q` typed
/// in the other keyboard layout; those hits are used only when `q` itself found nothing.
/// Returns (rows, stopped early, rows are for the other layout).
/// Runs on the search worker (up to LOCAL_MS).
pub(crate) fn local_search(dir: &Path, q: &str) -> (Vec<Row>, bool, bool) {
    const LOCAL_MAX: usize = 500;
    const LOCAL_MS: u128 = 1500;
    let (q, t0) = (q.to_lowercase(), std::time::Instant::now());
    let alt = flip_layout(&q);
    let (mut out, mut other, mut queue) = (vec![], vec![], std::collections::VecDeque::from([dir.to_path_buf()]));
    let mut cut = false;
    'walk: while let Some(d) = queue.pop_front() {
        for e in fs::read_dir(&d).into_iter().flatten().flatten() {
            if out.len() >= LOCAL_MAX || t0.elapsed().as_millis() > LOCAL_MS { cut = true; break 'walk; }
            let Ok(ft) = e.file_type() else { continue };
            if ft.is_dir() && !ft.is_symlink() { queue.push_back(e.path()); } // no junction loops
            let name = e.file_name().to_string_lossy().to_lowercase();
            let hit = |v: &mut Vec<Row>| v.push(row(e.path().to_string_lossy().into_owned(), e.metadata().ok().as_ref()));
            if name.contains(&q) { hit(&mut out); } else if alt != q && other.len() < LOCAL_MAX && name.contains(&alt) { hit(&mut other); }
        }
    }
    if out.is_empty() && !other.is_empty() { (other, cut, true) } else { (out, cut, false) }
}

/// Address box in search mode ("? terms").
pub(crate) fn search_focus() {
    let edit = ST.with_borrow(|st| st.edit);
    unsafe {
        SetWindowTextW(edit, w("? ").as_ptr());
        SetFocus(edit);
    }
    put(edit, EM_SETSEL, 2, 2);
}
