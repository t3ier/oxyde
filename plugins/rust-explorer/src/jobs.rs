//! Background file jobs, faster than the shell's: copying (several files at once on SSDs, unbuffered I/O for big files).
//! Progress shows in the status line (`status_text`),
//! the end comes to the window as WM_JOB.
use oxyde_common::guard::LockExt;
use std::{
    fs,
    path::{Path, PathBuf},
    sync::{
        Arc, Mutex,
        atomic::{AtomicBool, AtomicU64, Ordering::Relaxed},
    },
    time::Instant,
};

pub struct Progress {
    pub what: String, // "Copie", "Déplacement"
    pub files: AtomicU64,
    pub total_files: AtomicU64,
    pub bytes: AtomicU64,
    pub total_bytes: AtomicU64,
    cancel: AtomicBool, // Esc: the copy stops at the next step
    started: Instant,
}

impl Progress {
    fn new(what: String) -> Arc<Progress> {
        Arc::new(Progress { what, files: 0.into(), total_files: 0.into(), bytes: 0.into(), total_bytes: 0.into(), cancel: false.into(), started: Instant::now() })
    }

}

static JOB: Mutex<Option<Arc<Progress>>> = Mutex::new(None);
static RUNNING: AtomicBool = AtomicBool::new(false);

pub fn status_text() -> Option<String> {
    let p = JOB.lock_safe().clone()?;
    let (b, tb, f, tf) = (p.bytes.load(Relaxed), p.total_bytes.load(Relaxed), p.files.load(Relaxed), p.total_files.load(Relaxed));
    let secs = p.started.elapsed().as_secs_f64().max(0.1);
    let mut s = p.what.clone();
    if tf > 0 {
        let count = format!("{} sur {} fichiers", f, tf);
        s += &format!("  \u{00B7}  {count}");
    }
    if tb > 0 {
        s += &format!("  \u{00B7}  {} sur {} ({} %)  \u{00B7}  {}/s", super::size_text(b), super::size_text(tb), b * 100 / tb.max(1), super::size_text((b as f64 / secs) as u64));
    }
    Some(s + "\u{2026}")
}

/// How far the running job is, 0..1 (bytes when known, else files); None when nothing runs.
pub fn fraction() -> Option<f32> {
    let p = JOB.lock_safe().clone()?;
    let (b, tb, f, tf) = (p.bytes.load(Relaxed), p.total_bytes.load(Relaxed), p.files.load(Relaxed), p.total_files.load(Relaxed));
    Some(if tb > 0 { b as f32 / tb as f32 } else if tf > 0 { f as f32 / tf as f32 } else { 0.0 }.clamp(0.0, 1.0))
}

/// Captures only (OXYDE_PREVIEW_STATE=progress): a job that looks half done, so the status line can be looked at.
pub fn preview_job() {
    let p = Progress::new("Copie".into());
    p.total_files.store(12, Relaxed);
    p.files.store(5, Relaxed);
    p.total_bytes.store(480 << 20, Relaxed);
    p.bytes.store(190 << 20, Relaxed);
    *JOB.lock_safe() = Some(p);
}

pub fn busy() -> bool {
    RUNNING.load(Relaxed)
}

/// Asks the running copy to stop (a move between drives too: its source stays intact).
pub fn cancel() {
    if let Some(p) = JOB.lock_safe().as_ref() {
        p.cancel.store(true, Relaxed);
    }
}

/// Runs `f` on a worker thread; its error (or None) is posted to `h` as WM_JOB (wp = Box<Option<String>>).
fn spawn(h: isize, what: String, f: impl FnOnce(&Progress) -> Result<(), String> + Send + 'static) -> bool {
    if RUNNING.swap(true, Relaxed) {
        return false;
    }
    let p = Progress::new(what);
    *JOB.lock_safe() = Some(p.clone());
    let ticker = std::thread::spawn({
        let p = p.clone();
        move || {
            super::guard("job ticker", || {
                while RUNNING.load(Relaxed) {
                    unsafe { super::ui::status_dirty(h as _) };
                    std::thread::sleep(std::time::Duration::from_millis(200));
                }
            });
            drop(p);
        }
    });
    let _ = oxyde_common::guard::spawn("rx", "jobs#1", move || {
        // a panic inside the job (our deflate / inflate, a worker of the scope below) ends as an error, never as a job that
        // never finishes: the status line and the window would stay busy for ever
        let r = super::guard("job", || f(&p)).unwrap_or_else(|| Err("erreur interne".to_string()));
        *JOB.lock().unwrap_or_else(|e| e.into_inner()) = None;
        RUNNING.store(false, Relaxed);
        let _ = ticker.join();
        oxyde_common::ui_post::post(h as _, super::WM_JOB, r.err());
    });
    true
}


/// A file or folder to create: (source, path relative to the destination, size; None = folder).
type Entry = (PathBuf, PathBuf, Option<u64>);

/// Everything under `src`, folders before their contents. Links and junctions to folders are not followed (no loops).
/// `md` is the metadata of `src` itself: the callers already have it (from the directory listing), so no file is stat'ed twice.
fn walk(src: &Path, rel: PathBuf, md: fs::Metadata, out: &mut Vec<Entry>) -> std::io::Result<()> {
    if md.is_dir() {
        out.push((src.to_path_buf(), rel.clone(), None));
        for e in fs::read_dir(src)? {
            let e = e?;
            walk(&e.path(), rel.join(e.file_name()), e.metadata()?, out)?;
        }
    } else if md.file_type().is_symlink() && fs::metadata(src).is_ok_and(|m| m.is_dir()) {
        // a directory link: skipped on purpose
    } else if md.file_type().is_symlink() {
        out.push((src.to_path_buf(), rel, Some(fs::metadata(src).map_or(md.len(), |m| m.len()))));
    } else {
        out.push((src.to_path_buf(), rel, Some(md.len())));
    }
    Ok(())
}

/// `name`, or "name (2).ext", "name (3).ext"... the first that does not exist in `dir`.
pub fn free_name(dir: &Path, name: &str, is_dir: bool) -> PathBuf {
    let (stem, ext) = match name.rsplit_once('.') {
        Some((s, e)) if !is_dir && !s.is_empty() => (s.to_string(), format!(".{e}")),
        _ => (name.to_string(), String::new()),
    };
    (1..).map(|n| dir.join(if n == 1 { name.to_string() } else { format!("{stem} ({n}){ext}") })).find(|p| fs::symlink_metadata(p).is_err()).unwrap()
}

/// Plain paths on a drive (not shell items like a phone or a library), and the destination not inside a source.
pub fn can_fast_copy(from: &[PathBuf], to: &Path) -> bool {
    to.is_dir() && to.has_root() && !from.is_empty() && from.iter().all(|p| p.has_root() && fs::symlink_metadata(p).is_ok() && !to.starts_with(p))
}

/// The destination accepts new files without elevation (otherwise the shell copy asks for it).
pub fn writable(dir: &Path) -> bool {
    let t = dir.join(format!(".oxyde-{}.tmp", std::process::id()));
    let ok = fs::File::create(&t).is_ok();
    let _ = fs::remove_file(&t);
    ok
}

/// Same volume: a move is a rename there, the shell does that instantly.
pub fn same_volume(a: &Path, b: &Path) -> bool {
    let root = |p: &Path| p.components().next().map(|c| c.as_os_str().to_string_lossy().to_lowercase());
    root(a).is_some() && root(a) == root(b)
}


/// Whether the volume of `p` is a spinning disk (seeking costs time: copy one file at a time there).
fn seek_penalty(p: &Path) -> bool {
    use windows_sys::Win32::{Foundation::*, Storage::FileSystem::*, System::{IO::DeviceIoControl, Ioctl::*}};
    let Some(letter) = p.to_string_lossy().chars().next().filter(|c| c.is_ascii_alphabetic()) else { return false };
    let dev: Vec<u16> = format!(r"\\.\{letter}:").encode_utf16().chain([0]).collect();
    unsafe {
        let h = CreateFileW(dev.as_ptr(), 0, FILE_SHARE_READ | FILE_SHARE_WRITE, std::ptr::null(), OPEN_EXISTING, 0, std::ptr::null_mut());
        if h == INVALID_HANDLE_VALUE {
            return false;
        }
        let q = STORAGE_PROPERTY_QUERY { PropertyId: StorageDeviceSeekPenaltyProperty, QueryType: PropertyStandardQuery, AdditionalParameters: [0] };
        let mut d: DEVICE_SEEK_PENALTY_DESCRIPTOR = std::mem::zeroed();
        let mut n = 0u32;
        let ok = DeviceIoControl(h, IOCTL_STORAGE_QUERY_PROPERTY, &q as *const _ as _, size_of::<STORAGE_PROPERTY_QUERY>() as u32, &mut d as *mut _ as _, size_of::<DEVICE_SEEK_PENALTY_DESCRIPTOR>() as u32, &mut n, std::ptr::null_mut()) != 0;
        CloseHandle(h);
        ok && d.IncursSeekPenalty
    }
}

const BIG: u64 = 256 << 20;

/// The path as a NUL-ended wide string; past the old 260-character limit it gets the `\\?\` prefix (`\\?\UNC\` for a share), which the
/// Win32 file APIs need to go further.
fn wide_long(p: &Path) -> Vec<u16> {
    let mut s = p.as_os_str().to_string_lossy().into_owned();
    if s.len() >= 240 && !s.starts_with(r"\\?\") {
        s = match s.strip_prefix(r"\\") {
            Some(unc) => format!(r"\\?\UNC\{unc}"),
            None if s.as_bytes().get(1) == Some(&b':') => format!(r"\\?\{s}"),
            None => s,
        };
    }
    oxyde_common::wstr::wide(&s)
}

/// CopyFileExW; big files without the cache (faster for them, and they do not push everything else out of memory).
fn copy_file(src: &Path, dst: &Path, size: u64, p: &Progress) -> std::io::Result<()> {
    use windows_sys::Win32::Storage::FileSystem::{COPY_FILE_FAIL_IF_EXISTS, COPY_FILE_NO_BUFFERING, CopyFileExW};
    unsafe extern "system" fn cb(_total: i64, done: i64, _st: i64, _sd: i64, _id: u32, _r: u32, _s: *mut core::ffi::c_void, _d: *mut core::ffi::c_void, data: *const core::ffi::c_void) -> u32 {
        let (prog, last) = unsafe { &mut *(data as *mut (&Progress, u64)) };
        prog.bytes.fetch_add(done as u64 - *last, Relaxed);
        *last = done as u64;
        if prog.cancel.load(Relaxed) { 1 } else { 0 } // PROGRESS_CANCEL (Windows supprime la copie partielle) / CONTINUE
    }
    let mut state: (&Progress, u64) = (p, 0);
    let flags = COPY_FILE_FAIL_IF_EXISTS | if size >= BIG { COPY_FILE_NO_BUFFERING } else { 0 };
    let ok = unsafe { CopyFileExW(wide_long(src).as_ptr(), wide_long(dst).as_ptr(), Some(cb), &mut state as *mut _ as _, std::ptr::null_mut(), flags) } != 0;
    p.bytes.fetch_add(size.saturating_sub(state.1), Relaxed); // empty files and anything the callback did not report
    if ok { Ok(()) } else { Err(std::io::Error::last_os_error()) }
}

/// Copies `from` into `to` (names that exist there get " (2)"); `then_delete` = a move across drives: the sources go away
/// only when every file arrived.
pub fn copy(h: isize, from: Vec<PathBuf>, to: PathBuf, then_delete: bool) -> bool {
    let what = if then_delete { "Déplacement" } else { "Copie" }.to_string();
    spawn(h, what, move |p| copy_now(&from, &to, then_delete, p))
}

fn copy_now(from: &[PathBuf], to: &Path, then_delete: bool, p: &Progress) -> Result<(), String> {
    let mut entries = vec![];
    for src in from {
        let name = src.file_name().ok_or_else(|| format!("{} : sans nom", src.display()))?.to_string_lossy().into_owned();
        let top = free_name(to, &name, src.is_dir());
        let md = fs::symlink_metadata(src).map_err(|e| format!("{}: {e}", src.display()))?;
        walk(src, PathBuf::from(top.file_name().unwrap()), md, &mut entries).map_err(|e| format!("{}: {e}", src.display()))?;
    }
    p.total_files.store(entries.iter().filter(|e| e.2.is_some()).count() as u64, Relaxed);
    p.total_bytes.store(entries.iter().filter_map(|e| e.2).sum(), Relaxed);
    for (_, rel, size) in &entries {
        if size.is_none() {
            fs::create_dir_all(to.join(rel)).map_err(|e| format!("{}: {e}", to.join(rel).display()))?;
        }
    }
    let mut files: Vec<&Entry> = entries.iter().filter(|e| e.2.is_some()).collect();
    files.sort_by_key(|e| std::cmp::Reverse(e.2)); // big ones first: the small ones fill the gaps at the end
    let threads = if seek_penalty(&from[0]) || seek_penalty(to) { 1 } else { std::thread::available_parallelism().map_or(4, |n| n.get()).clamp(2, 8) };
    let next = AtomicU64::new(0);
    let errors: Mutex<Vec<String>> = Mutex::new(vec![]);
    std::thread::scope(|s| {
        for _ in 0..threads {
            s.spawn(|| {
                while let Some(e) = files.get(next.fetch_add(1, Relaxed) as usize) {
                    if p.cancel.load(Relaxed) { break; }
                    let dst = to.join(&e.1);
                    match copy_file(&e.0, &dst, e.2.unwrap(), p) {
                        Ok(()) => _ = p.files.fetch_add(1, Relaxed),
                        Err(err) => errors.lock_safe().push(format!("{}: {err}", e.0.display())),
                    }
                }
            });
        }
    });
    if p.cancel.load(Relaxed) {
        return Err(format!("Annulé.{}", if then_delete { " Rien n’a été supprimé de la source." } else { "" }));
    }
    let errors = errors.into_inner().unwrap();
    if !errors.is_empty() {
        let more = if errors.len() > 5 { format!("\n… et {} autre(s)", errors.len() - 5) } else { String::new() };
        let kept = if then_delete { "\nRien n’a été supprimé de la source." } else { "" };
        return Err(format!("{} fichier(s) non copié(s) :\n{}{more}{kept}", errors.len(), errors[..errors.len().min(5)].join("\n")));
    }
    if then_delete {
        for src in from {
            let r = if fs::symlink_metadata(src).is_ok_and(|m| m.is_dir()) { fs::remove_dir_all(src) } else { fs::remove_file(src) };
            r.map_err(|e| format!("Copié, mais {} n’a pas pu être supprimé : {e}", src.display()))?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tmp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("rx-jobs-{tag}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&d);
        fs::create_dir_all(&d).unwrap();
        d
    }

    fn tree(root: &Path) {
        fs::create_dir_all(root.join("src/a/b")).unwrap();
        fs::write(root.join("src/one.txt"), "hello").unwrap();
        fs::write(root.join("src/a/two.bin"), vec![7u8; 300_000]).unwrap();
        fs::write(root.join("src/a/b/empty"), "").unwrap();
    }

    #[test]
    fn long_paths_get_the_extended_prefix_and_short_ones_do_not() {
        let text = |v: Vec<u16>| String::from_utf16_lossy(&v[..v.len() - 1]);
        assert_eq!(text(wide_long(Path::new(r"C:\a\b.txt"))), r"C:\a\b.txt");
        let long = format!(r"C:\{}\f.txt", "d".repeat(250));
        assert_eq!(text(wide_long(Path::new(&long))), format!(r"\\?\{long}"));
        let unc = format!(r"\\srv\{}\f.txt", "d".repeat(250));
        assert!(text(wide_long(Path::new(&unc))).starts_with(r"\\?\UNC\srv\"));
    }

    #[test]
    fn a_cancelled_move_copies_nothing_and_leaves_the_source() {
        let (src, dst) = (tmp("cancel-src"), tmp("cancel-dst"));
        fs::write(src.join("a.txt"), "x").unwrap();
        let p = Progress::new("t".into());
        p.cancel.store(true, Relaxed);
        let err = copy_now(&[src.join("a.txt")], &dst, true, &p).unwrap_err();
        assert!(err.contains("Annulé"), "{err}");
        assert!(src.join("a.txt").exists() && !dst.join("a.txt").exists());
    }

    #[test]
    fn free_names() {
        let d = tmp("names");
        fs::write(d.join("x.txt"), "").unwrap();
        fs::create_dir(d.join("dir.v2")).unwrap();
        assert_eq!(free_name(&d, "x.txt", false), d.join("x (2).txt"));
        assert_eq!(free_name(&d, "y.txt", false), d.join("y.txt"));
        assert_eq!(free_name(&d, "dir.v2", true), d.join("dir.v2 (2)"));
        assert_eq!(free_name(&d, ".gitignore", false), d.join(".gitignore"));
        let _ = fs::remove_dir_all(&d);
    }

    #[test]
    fn copies_a_tree_and_moves_it() {
        let d = tmp("copy");
        tree(&d);
        fs::create_dir(d.join("dst")).unwrap();
        let p = Progress::new(String::new());
        copy_now(&[d.join("src")], &d.join("dst"), false, &p).unwrap();
        assert_eq!(fs::read_to_string(d.join("dst/src/one.txt")).unwrap(), "hello");
        assert_eq!(fs::read(d.join("dst/src/a/two.bin")).unwrap().len(), 300_000);
        assert!(d.join("dst/src/a/b/empty").is_file());
        assert_eq!((p.files.load(Relaxed), p.total_files.load(Relaxed)), (3, 3));
        assert_eq!(p.bytes.load(Relaxed), p.total_bytes.load(Relaxed));
        // again: the existing name gets " (2)", and as a move the source goes away
        copy_now(&[d.join("src")], &d.join("dst"), true, &Progress::new(String::new())).unwrap();
        assert!(d.join("dst/src (2)/a/two.bin").is_file() && !d.join("src").exists());
        assert!(!can_fast_copy(&[d.join("dst")], &d.join("dst/src")), "into itself");
        let _ = fs::remove_dir_all(&d);
    }

    /// Old path (IFileOperation, Explorer's engine) against ours on the same data. By hand:
    /// `set RX_BENCH=<empty dir on the disk to test>` and `cargo test -p rust-explorer --release bench -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn bench() {
        let Some(root) = std::env::var_os("RX_BENCH").map(PathBuf::from) else { return };
        let small = root.join("small");
        fs::create_dir_all(&small).unwrap();
        for i in 0..5000 {
            fs::write(small.join(format!("f{i}.bin")), vec![(i % 251) as u8; 4096 + (i * 37) % 60_000]).unwrap();
        }
        let big = root.join("big");
        fs::create_dir_all(&big).unwrap();
        let chunk: Vec<u8> = (0..1u32 << 20).map(|i| (i.wrapping_mul(2654435761) >> 24) as u8).collect();
        let mut f = fs::File::create(big.join("1gb.bin")).unwrap();
        for _ in 0..1024 {
            std::io::Write::write_all(&mut f, &chunk).unwrap();
        }
        drop(f);
        super::super::sh::init();
        for src in [&small, &big] {
            let dst_old = root.join("out-old");
            let dst_new = root.join("out-new");
            let _ = fs::remove_dir_all(&dst_old);
            let _ = fs::remove_dir_all(&dst_new);
            fs::create_dir_all(&dst_old).unwrap();
            fs::create_dir_all(&dst_new).unwrap();
            let t = Instant::now();
            super::super::sh::fileop(std::ptr::null_mut(), super::super::sh::Op::Copy, std::slice::from_ref(src), &dst_old).unwrap();
            let old = t.elapsed();
            let t = Instant::now();
            copy_now(std::slice::from_ref(src), &dst_new, false, &Progress::new(String::new())).unwrap();
            let new = t.elapsed();
            println!("BENCH copy {}: IFileOperation {:.2} s, ours {:.2} s", src.file_name().unwrap().to_string_lossy(), old.as_secs_f64(), new.as_secs_f64());
        }
    }

    #[test]
    fn volumes_and_names() {
        assert!(same_volume(Path::new(r"C:\a"), Path::new(r"c:\b\c")));
        assert!(!same_volume(Path::new(r"C:\a"), Path::new(r"D:\a")));
    }
}
