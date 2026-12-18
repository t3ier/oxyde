//! Live progress of the running job: the install and uninstall functions announce each real step (`step("…")`), the window
//! repaints from this list on a timer, and the same list stays as the journal of the result page.
//! Std only apart from the `Mutex`: no window, no registry, so it is a test target.
use std::{
    sync::Mutex,
    time::{Duration, Instant},
};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum St {
    Todo,
    Run,
    Done,
    Fail,
    /// Announced in the plan but never reached (a conditional step): not shown any more.
    Skip,
}

#[derive(Clone, Debug)]
pub(crate) struct StepRec {
    pub label: String,
    pub st: St,
    pub t0: Option<Instant>,
    pub dur: Option<Duration>,
}

/// One module of the job: its steps, the time it took, and the error that stopped it.
#[derive(Clone, Debug)]
pub(crate) struct ModRec {
    pub idx: usize,
    pub enable: bool,
    pub st: St,
    pub steps: Vec<StepRec>,
    pub t0: Option<Instant>,
    pub dur: Option<Duration>,
    pub error: Option<String>,
}

impl ModRec {
    fn new(idx: usize, enable: bool) -> ModRec {
        ModRec { idx, enable, st: St::Todo, steps: Vec::new(), t0: None, dur: None, error: None }
    }

    /// The time spent so far (a running module counts up).
    pub(crate) fn elapsed(&self) -> Option<Duration> {
        self.dur.or_else(|| self.t0.map(|t| t.elapsed()))
    }

    fn close_running(&mut self, to: St) {
        for s in self.steps.iter_mut().filter(|s| s.st == St::Run) {
            s.dur = s.t0.map(|t| t.elapsed());
            s.st = to;
        }
    }

    fn step(&mut self, label: &str) {
        self.close_running(St::Done);
        // a planned step: the ones planned before it that never ran are skipped (conditional steps)
        if let Some(p) = self.steps.iter().position(|s| s.st == St::Todo && s.label == label) {
            for s in self.steps[..p].iter_mut().filter(|s| s.st == St::Todo) {
                s.st = St::Skip;
            }
            self.steps[p].st = St::Run;
            self.steps[p].t0 = Some(Instant::now());
        } else {
            self.steps.push(StepRec { label: label.to_string(), st: St::Run, t0: Some(Instant::now()), dur: None });
        }
    }

    fn plan(&mut self, labels: &[&str]) {
        for l in labels {
            if !self.steps.iter().any(|s| s.label == *l) {
                self.steps.push(StepRec { label: l.to_string(), st: St::Todo, t0: None, dur: None });
            }
        }
    }

    fn end(&mut self, err: Option<&str>) {
        self.close_running(if err.is_some() { St::Fail } else { St::Done });
        for s in self.steps.iter_mut().filter(|s| s.st == St::Todo) {
            s.st = St::Skip;
        }
        self.dur = self.t0.map(|t| t.elapsed());
        self.error = err.map(str::to_string);
        self.st = if err.is_some() { St::Fail } else { St::Done };
    }
}

/// The job being run, module by module in order.
pub(crate) static PROGRESS: Mutex<Vec<ModRec>> = Mutex::new(Vec::new());

fn with<T>(f: impl FnOnce(&mut Vec<ModRec>) -> T) -> T {
    f(&mut PROGRESS.lock().unwrap_or_else(|e| e.into_inner()))
}

/// The current module: the one that is running, else none (a step announced outside a job is ignored).
fn running(v: &mut [ModRec]) -> Option<&mut ModRec> {
    v.iter_mut().rev().find(|m| m.st == St::Run)
}

/// A new job: forgets the journal of the previous one.
pub(crate) fn reset() {
    with(|v| v.clear());
}

/// Announces the modules the job will touch, so that the ones to come show up as waiting.
pub(crate) fn queue(items: &[(usize, bool)]) {
    with(|v| {
        v.clear();
        v.extend(items.iter().map(|&(i, e)| ModRec::new(i, e)));
    });
}

/// The module starts (queued before, or added now: the command line does not queue).
pub(crate) fn begin(idx: usize, enable: bool) {
    with(|v| {
        let pos = match v.iter().position(|m| m.idx == idx && m.enable == enable && m.st == St::Todo) {
            Some(p) => p,
            None => {
                v.push(ModRec::new(idx, enable));
                v.len() - 1
            }
        };
        v[pos].st = St::Run;
        v[pos].t0 = Some(Instant::now());
    });
}

/// The steps the running module will go through, in order (what is shown as "à venir").
pub(crate) fn plan(labels: &[&str]) {
    with(|v| {
        if let Some(m) = running(v) {
            m.plan(labels);
        }
    });
}

/// The running module moves on to this step: the previous one is finished.
pub(crate) fn step(label: &str) {
    with(|v| {
        if let Some(m) = running(v) {
            m.step(label);
        }
    });
}

/// The running module is over (`Err` keeps the message for the journal).
pub(crate) fn end(r: Result<(), &str>) {
    with(|v| {
        if let Some(m) = running(v) {
            m.end(r.err());
        }
    });
}

pub(crate) fn snapshot() -> Vec<ModRec> {
    with(|v| v.clone())
}

/// "0,4 s", "12 s", "1 min 05 s".
pub(crate) fn fmt_duration(d: Duration) -> String {
    let ms = d.as_millis();
    if ms < 10_000 {
        format!("{},{} s", ms / 1000, ms % 1000 / 100)
    } else if ms < 60_000 {
        format!("{} s", ms / 1000)
    } else {
        format!("{} min {:02} s", ms / 60_000, ms / 1000 % 60)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steps_are_planned_then_run_in_order() {
        let mut m = ModRec::new(0, true);
        m.st = St::Run;
        m.plan(&["a", "b", "c", "d"]);
        m.step("a");
        m.step("c"); // b was conditional: skipped, a is done
        assert_eq!(m.steps.iter().map(|s| s.st).collect::<Vec<_>>(), vec![St::Done, St::Skip, St::Run, St::Todo]);
        m.step("inattendu"); // an unplanned step is added, not lost
        assert_eq!(m.steps.last().unwrap().label, "inattendu");
        m.end(Some("boom"));
        assert_eq!(m.st, St::Fail);
        assert_eq!(m.steps.last().unwrap().st, St::Fail);
        assert!(m.steps.iter().all(|s| s.st != St::Todo && s.st != St::Run));
        assert_eq!(m.error.as_deref(), Some("boom"));
    }

    #[test]
    fn durations_read_well() {
        assert_eq!(fmt_duration(Duration::from_millis(400)), "0,4 s");
        assert_eq!(fmt_duration(Duration::from_millis(12_900)), "12 s");
        assert_eq!(fmt_duration(Duration::from_secs(65)), "1 min 05 s");
    }
}
