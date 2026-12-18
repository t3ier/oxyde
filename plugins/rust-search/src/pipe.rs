//! The named-pipe side of the service: one pipe instance and one thread per client, so a client that connects and says nothing
//! never blocks the others.
use super::*;
use windows_sys::Win32::{Foundation::HANDLE, System::IO::CancelIoEx};

/// Pipe security: only SYSTEM, Administrators and `allow` (a user SID) get access. None = default (admins only).
pub(super) fn pipe_security(allow: Option<&str>) -> Result<Option<SECURITY_ATTRIBUTES>, String> {
    let Some(sid) = allow else { return Ok(None) };
    let sddl: Vec<u16> = format!("D:(A;;GA;;;SY)(A;;GA;;;BA)(A;;GRGW;;;{sid})").encode_utf16().chain([0]).collect();
    let mut sd = ptr::null_mut();
    let ok = unsafe { ConvertStringSecurityDescriptorToSecurityDescriptorW(sddl.as_ptr(), 1, &mut sd, ptr::null_mut()) };
    if ok == 0 {
        return Err(format!("bad --allow SID (error {})", unsafe { GetLastError() }));
    }
    // sd is intentionally never freed: it lives as long as the pipe, i.e. the process
    Ok(Some(SECURITY_ATTRIBUTES { nLength: size_of::<SECURITY_ATTRIBUTES>() as u32, lpSecurityDescriptor: sd, bInheritHandle: 0 }))
}

/// Accepts clients forever.
pub(super) fn listen(drive: char, sa: Option<SECURITY_ATTRIBUTES>, idx: Arc<Mutex<Shared>>) -> Result<(), String> {
    let name: Vec<u16> = pipe_name(drive).encode_utf16().chain([0]).collect();
    let create = |first: bool| unsafe {
        // PIPE_REJECT_REMOTE_CLIENTS: the service answers this machine only (a share could reach \\.\pipe\ otherwise)
        CreateNamedPipeW(
            name.as_ptr(),
            PIPE_ACCESS_DUPLEX | if first { FILE_FLAG_FIRST_PIPE_INSTANCE } else { 0 },
            PIPE_TYPE_BYTE | PIPE_WAIT | PIPE_REJECT_REMOTE_CLIENTS,
            PIPE_UNLIMITED_INSTANCES,
            1 << 16,
            1 << 16,
            0,
            sa.as_ref().map_or(ptr::null(), |s| s as *const _),
        )
    };
    let mut pipe = create(true);
    if pipe == INVALID_HANDLE_VALUE {
        return Err(format!("cannot create pipe (error {}); is a server already running?", unsafe { GetLastError() }));
    }
    let active = Arc::new(AtomicUsize::new(0));
    loop {
        let ok = unsafe { ConnectNamedPipe(pipe, ptr::null_mut()) };
        if (ok != 0 || unsafe { GetLastError() } == ERROR_PIPE_CONNECTED) && active.load(Ordering::Relaxed) < MAX_CLIENTS {
            // one thread per client: a client that connects and says nothing must not block the others
            active.fetch_add(1, Ordering::Relaxed);
            let (h, sh, n) = (pipe as usize, idx.clone(), active.clone());
            if oxyde_common::guard::spawn("rs-search", "client", move || {
                let _ = oxyde_common::guard::guard("rs-search", "client#query", || answer(h as HANDLE, drive, &sh));
                n.fetch_sub(1, Ordering::Relaxed);
            })
            .is_err()
            {
                active.fetch_sub(1, Ordering::Relaxed);
                unsafe { CloseHandle(pipe) };
            }
        } else {
            unsafe { CloseHandle(pipe) };
        }
        // the next instance must exist at once, or a second client finds no pipe at all
        pipe = loop {
            let p = create(false);
            if p != INVALID_HANDLE_VALUE {
                break p;
            }
            thread::sleep(Duration::from_millis(200));
        };
    }
}

/// How long a client may take to send its request (and to read the reply) before its I/O is cancelled.
const CLIENT_TIMEOUT: Duration = Duration::from_secs(3);
const MAX_CLIENTS: usize = 16;

/// Serves one connected client, then closes its pipe instance (also when the client never speaks: the watchdog cancels the read).
fn answer(h: HANDLE, drive: char, idx: &Mutex<Shared>) {
    let done = Arc::new(Mutex::new(false));
    let w = done.clone();
    let hh = h as usize;
    let _ = thread::Builder::new().name("client#watch".into()).spawn(move || {
        thread::sleep(CLIENT_TIMEOUT);
        let finished = oxyde_common::guard::LockExt::lock_safe(&*w);
        if !*finished {
            // SAFETY: the handle is closed only after `done` is set under this same lock, so it is still open here
            unsafe { CancelIoEx(hh as HANDLE, ptr::null()) };
        }
    });
    // ManuallyDrop: the handle is closed explicitly below, after the watchdog has been told
    let mut f = ManuallyDrop::new(unsafe { File::from_raw_handle(h as _) });
    let mut buf = [0u8; 4096];
    if let Ok(n) = f.read(&mut buf) {
        let terms = split_terms(&String::from_utf8_lossy(&buf[..n]));
        if !terms.is_empty() {
            let out = render(&lock(idx).idx, drive, &terms);
            let _ = f.write_all(out.as_bytes());
            let _ = f.sync_all(); // FlushFileBuffers: wait until the client has read the reply
        }
    }
    let mut finished = oxyde_common::guard::LockExt::lock_safe(&*done);
    *finished = true;
    unsafe {
        DisconnectNamedPipe(h);
        CloseHandle(h);
    }
}

