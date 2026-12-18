//! Robustness shared by every Oxyde program (they are windows: no console, a dead thread leaves no trace by itself).
//! - [`LockExt::lock_safe`]: locks a mutex even when another thread panicked while holding it (no cascade of panics).
//! - [`install_panic_hook`]: every panic, whichever thread, leaves a line in `%TEMP%\<app>-crash.log`.
//! - [`guard`] / [`spawn`]: run a worker so that its panic is logged and does not take the process down
//!   (the release profile uses `panic = "unwind"` for exactly this).
use std::{
    io::Write,
    path::{Path, PathBuf},
    sync::{Mutex, MutexGuard},
    thread::JoinHandle,
};

/// `Mutex::lock` that survives poisoning. Use it where the protected data stays consistent after a panic
/// (every update is a single call: a cache, a queue, a list of results), which is the case for all the Oxyde statics.
pub trait LockExt<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T>;
}

impl<T> LockExt<T> for Mutex<T> {
    fn lock_safe(&self) -> MutexGuard<'_, T> {
        self.lock().unwrap_or_else(|e| e.into_inner())
    }
}

/// For a failure that must not stop the caller but must not vanish either (a setting that could not be written):
/// the error goes to the crash log of `app`, the value (if any) comes back as an `Option`.
pub trait ResultExt<T> {
    fn log_err(self, app: &str, what: &str) -> Option<T>;
}

impl<T, E: std::fmt::Display> ResultExt<T> for Result<T, E> {
    fn log_err(self, app: &str, what: &str) -> Option<T> {
        match self {
            Ok(v) => Some(v),
            Err(e) => {
                crash_log(app, &format!("{what}: {e}"));
                None
            }
        }
    }
}

fn log_path(app: &str) -> PathBuf {
    std::env::temp_dir().join(format!("{app}-crash.log"))
}

fn append(path: &Path, line: &str) {
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(path) {
        let _ = writeln!(f, "[{t}] {line}");
    }
}

/// Appends `line` to `%TEMP%\<app>-crash.log` (temp: nothing to clean up, nothing to configure).
pub fn crash_log(app: &str, line: &str) {
    append(&log_path(app), line);
}

/// Call first in `main`. The previous hook (the default one prints to stderr) still runs afterwards.
pub fn install_panic_hook(app: &'static str) {
    let previous = std::panic::take_hook();
    std::panic::set_hook(Box::new(move |info| {
        let thread = std::thread::current();
        crash_log(app, &format!("panic in thread '{}': {info}", thread.name().unwrap_or("?")));
        previous(info);
    }));
}

/// Runs `f` and survives its panic: the panic itself is logged by the hook, the name of the worker here. `None` = it panicked.
pub fn guard<R>(app: &str, what: &str, f: impl FnOnce() -> R) -> Option<R> {
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(f)) {
        Ok(r) => Some(r),
        Err(_) => {
            crash_log(app, &format!("thread '{what}' ended after a panic"));
            None
        }
    }
}

/// A named worker thread whose panic is caught and logged ([`guard`]). The handle yields `None` when it panicked.
pub fn spawn<R: Send + 'static>(app: &'static str, what: &'static str, f: impl FnOnce() -> R + Send + 'static) -> std::io::Result<JoinHandle<Option<R>>> {
    std::thread::Builder::new().name(what.into()).spawn(move || guard(app, what, f))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::Arc;

    #[test]
    fn lock_safe_survives_a_poisoned_mutex() {
        let m = Arc::new(Mutex::new(5));
        let m2 = m.clone();
        let _ = std::thread::spawn(move || {
            let _g = m2.lock().unwrap();
            panic!("poison it");
        })
        .join();
        assert!(m.is_poisoned());
        assert_eq!(*m.lock_safe(), 5);
        *m.lock_safe() += 1;
        assert_eq!(*m.lock_safe(), 6);
    }

    #[test]
    fn guard_returns_the_value_or_none_after_a_panic() {
        assert_eq!(guard("oxyde-test-guard", "ok", || 3), Some(3));
        let p = log_path("oxyde-test-guard");
        let _ = std::fs::remove_file(&p);
        assert_eq!(guard("oxyde-test-guard", "bad worker", || -> u8 { panic!("boom") }), None);
        let log = std::fs::read_to_string(&p).unwrap();
        assert!(log.contains("thread 'bad worker' ended after a panic"), "{log}");
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn spawn_yields_none_for_a_panicking_worker_and_the_value_otherwise() {
        assert_eq!(spawn("oxyde-test-guard", "fine", || 7).unwrap().join().unwrap(), Some(7));
        assert_eq!(spawn("oxyde-test-guard", "dies", || -> u8 { panic!("boom") }).unwrap().join().unwrap(), None);
        let _ = std::fs::remove_file(log_path("oxyde-test-guard"));
    }

    #[test]
    fn log_err_keeps_the_value_and_logs_the_error() {
        let p = log_path("oxyde-test-logerr");
        let _ = std::fs::remove_file(&p);
        assert_eq!(Ok::<u8, String>(4).log_err("oxyde-test-logerr", "fine"), Some(4));
        assert!(!p.exists());
        assert_eq!(Err::<u8, String>("disk full".into()).log_err("oxyde-test-logerr", "write settings"), None);
        assert!(std::fs::read_to_string(&p).unwrap().contains("write settings: disk full"));
        let _ = std::fs::remove_file(&p);
    }

    #[test]
    fn append_writes_one_line_per_call() {
        let p = std::env::temp_dir().join("oxyde-test-append.log");
        let _ = std::fs::remove_file(&p);
        append(&p, "one");
        append(&p, "two");
        assert_eq!(std::fs::read_to_string(&p).unwrap().lines().count(), 2);
        let _ = std::fs::remove_file(&p);
    }
}
