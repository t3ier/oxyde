//! A job that is usually quick but can be very slow (the listing of a folder): the caller waits a short while for it, and if it is not
//! done by then lets it finish on its own and receive the result through `late`. Quick jobs behave exactly as if they were called
//! directly; slow ones never freeze the window.

use std::{sync::{Arc, Condvar, Mutex}, time::Duration};

enum State<T> { Waiting, Done(T), Late }

/// Runs `job` on a worker thread. Done within `wait`: its result is returned. Otherwise None, and `late` gets the result on the
/// worker thread when it is ready. (`Duration::MAX` waits for as long as it takes.)
pub fn run<T: Send + 'static>(job: impl FnOnce() -> T + Send + 'static, late: impl FnOnce(T) + Send + 'static, wait: Duration) -> Option<T> {
    let slot = Arc::new((Mutex::new(State::Waiting), Condvar::new()));
    let theirs = slot.clone();
    let _ = oxyde_common::guard::spawn("rx", "pending#1", move || {
        let v = job();
        let (m, cv) = &*theirs;
        let mut g = m.lock().unwrap_or_else(|e| e.into_inner());
        if matches!(*g, State::Late) { drop(g); late(v); } else { *g = State::Done(v); cv.notify_one(); }
    });
    let (m, cv) = &*slot;
    let g = m.lock().unwrap_or_else(|e| e.into_inner());
    let (mut g, _) = cv.wait_timeout_while(g, wait, |s| matches!(s, State::Waiting)).unwrap_or_else(|e| e.into_inner());
    match std::mem::replace(&mut *g, State::Late) {
        State::Done(v) => Some(v),
        _ => None, // (the state is Late now: the worker will call `late`)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::mpsc;

    #[test]
    fn a_quick_job_is_returned_directly() {
        let (tx, rx) = mpsc::channel::<u32>();
        assert_eq!(run(|| 7, move |v| tx.send(v).unwrap(), Duration::from_secs(5)), Some(7));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err(), "`late` must not also fire");
    }

    #[test]
    fn a_slow_job_arrives_late_and_exactly_once() {
        let (tx, rx) = mpsc::channel::<u32>();
        let got = run(|| { std::thread::sleep(Duration::from_millis(300)); 9 }, move |v| tx.send(v).unwrap(), Duration::from_millis(20));
        assert_eq!(got, None);
        assert_eq!(rx.recv_timeout(Duration::from_secs(5)), Ok(9));
        assert!(rx.recv_timeout(Duration::from_millis(200)).is_err());
    }

    #[test]
    fn waiting_without_limit_always_gets_the_result() {
        assert_eq!(run(|| { std::thread::sleep(Duration::from_millis(100)); "done" }, |_| panic!("not late"), Duration::MAX), Some("done"));
    }
}
