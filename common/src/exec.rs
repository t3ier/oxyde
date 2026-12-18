//! Running the Windows command-line tools (schtasks, reg, sc, taskkill, powershell…) the same way everywhere:
//! no console window, no stdin, the system copy of the program (an elevated process must not run a look-alike found
//! through the PATH or the current folder), and an optional time limit so a stuck tool cannot freeze its caller.
use std::{
    io::{self, Read},
    os::windows::process::CommandExt,
    path::PathBuf,
    process::{Command, Output, Stdio},
    time::{Duration, Instant},
};

/// `CREATE_NO_WINDOW`: a console program started by a window program must not flash a console.
pub const CREATE_NO_WINDOW: u32 = 0x0800_0000;

/// Programs that live in `%SystemRoot%\System32` (and `powershell` in its own subfolder).
const SYSTEM32: &[&str] = &["schtasks", "reg", "sc", "taskkill", "cmd", "ipconfig", "ping", "netsh", "wevtutil", "icacls", "takeown", "dism", "runas", "curl", "certutil"];

/// The full path of a Windows tool given by its bare name (`schtasks`, `reg.exe`, `powershell`); anything else (already a path, a
/// program of ours, an unknown name, a tool that is not there) comes back unchanged.
pub fn system_exe(prog: &str) -> PathBuf {
    let stem = prog.strip_suffix(".exe").or_else(|| prog.strip_suffix(".EXE")).unwrap_or(prog).to_ascii_lowercase();
    if prog.contains(['\\', '/']) {
        return PathBuf::from(prog);
    }
    let root = PathBuf::from(std::env::var_os("SystemRoot").unwrap_or_else(|| r"C:\Windows".into())).join("System32");
    let full = if stem == "powershell" {
        root.join(r"WindowsPowerShell\v1.0\powershell.exe")
    } else if SYSTEM32.contains(&stem.as_str()) {
        root.join(format!("{stem}.exe"))
    } else {
        return PathBuf::from(prog);
    };
    if full.is_file() { full } else { PathBuf::from(prog) }
}

/// A command for `prog` (see [`system_exe`]) without window and without stdin.
pub fn command(prog: &str) -> Command {
    let mut c = Command::new(system_exe(prog));
    c.creation_flags(CREATE_NO_WINDOW).stdin(Stdio::null());
    c
}

/// A command for a program with a window (Explorer, an editor, a viewer, a console the user must see): started as given, no
/// look-up in System32. The one place a window program is launched from, like [`command`] is for the console tools.
pub fn gui_command(prog: impl AsRef<std::ffi::OsStr>) -> Command {
    Command::new(prog)
}

/// Runs the tool to the end and collects its output.
pub fn run_hidden(prog: &str, args: &[&str]) -> io::Result<Output> {
    command(prog).args(args).output()
}

/// Like [`run_hidden`] but gives up after `limit`: the tool is killed and the error kind is `TimedOut`.
pub fn run_hidden_timeout(prog: &str, args: &[&str], limit: Duration) -> io::Result<Output> {
    let mut child = command(prog).args(args).stdout(Stdio::piped()).stderr(Stdio::piped()).spawn()?;
    fn drain(mut r: impl Read + Send + 'static) -> std::thread::JoinHandle<Vec<u8>> {
        std::thread::spawn(move || {
            let mut v = Vec::new();
            let _ = r.read_to_end(&mut v);
            v
        })
    }
    let out = child.stdout.take().map(drain);
    let err = child.stderr.take().map(drain);
    let end = Instant::now() + limit;
    loop {
        // waits on the process itself: no polling latency (a sleep loop cost up to 15 ms per tool, dozens of times a run)
        let left = end.saturating_duration_since(Instant::now()).as_millis().min(u32::MAX as u128 - 1) as u32;
        // SAFETY: the handle belongs to `child`, alive for the whole loop
        unsafe { windows_sys::Win32::System::Threading::WaitForSingleObject(std::os::windows::io::AsRawHandle::as_raw_handle(&child) as _, left) };
        if let Some(status) = child.try_wait()? {
            let got = |h: Option<std::thread::JoinHandle<Vec<u8>>>| h.and_then(|h| h.join().ok()).unwrap_or_default();
            return Ok(Output { status, stdout: got(out), stderr: got(err) });
        }
        if Instant::now() >= end {
            // the readers are left to finish by themselves: a grandchild may still hold the pipes open
            let _ = child.kill();
            let _ = child.wait();
            return Err(io::Error::new(io::ErrorKind::TimedOut, format!("{prog}: plus de {} s", limit.as_secs().max(1))));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn system_tools_resolve_to_system32_and_the_rest_is_left_alone() {
        for n in ["schtasks", "reg.exe", "SC", "taskkill", "powershell"] {
            let p = system_exe(n);
            assert!(p.is_absolute() && p.is_file(), "{n} -> {p:?}");
        }
        assert_eq!(system_exe("rust-explorer.exe"), PathBuf::from("rust-explorer.exe"));
        assert_eq!(system_exe(r"C:\x\reg.exe"), PathBuf::from(r"C:\x\reg.exe"));
    }

    #[test]
    fn run_hidden_collects_the_output() {
        let o = run_hidden("cmd", &["/c", "echo oxyde"]).unwrap();
        assert!(o.status.success());
        assert!(String::from_utf8_lossy(&o.stdout).contains("oxyde"));
        let o = run_hidden_timeout("cmd", &["/c", "echo vite & echo oups 1>&2"], Duration::from_secs(20)).unwrap();
        assert!(String::from_utf8_lossy(&o.stdout).contains("vite") && String::from_utf8_lossy(&o.stderr).contains("oups"));
    }

    #[test]
    fn a_stuck_tool_is_killed_at_the_limit() {
        let t = Instant::now();
        let e = run_hidden_timeout("ping", &["-n", "30", "127.0.0.1"], Duration::from_millis(400)).unwrap_err();
        assert_eq!(e.kind(), io::ErrorKind::TimedOut);
        assert!(t.elapsed() < Duration::from_secs(10), "{:?}", t.elapsed());
    }

    #[test]
    fn a_missing_program_is_an_error_not_a_hang() {
        assert!(run_hidden_timeout("oxyde-does-not-exist", &[], Duration::from_secs(5)).is_err());
    }
}
