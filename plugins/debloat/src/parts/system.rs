//! Accès au système : processus, registre, tâches, Defender, Steam.
use super::*;

/// Ends the Widgets panel's processes now (the policy keeps them from coming back). Nothing to undo: Windows starts them again
/// by itself once the policy is removed. A process that is not running is not an error.
pub(super) fn stop_widgets() {
    for p in WIDGET_PROCS {
        let (ok, _) = run("taskkill.exe", &["/f", "/im", p]);
        println!("{}  {p}", if ok { "arrêté" } else { "absent " });
    }
}

pub(super) fn run(prog: &str, args: &[&str]) -> (bool, String) {
    match oxyde_common::exec::run_hidden(prog, args) {
        Ok(o) => (o.status.success(), String::from_utf8_lossy(&o.stdout).into_owned()),
        Err(e) => (false, e.to_string()),
    }
}

pub(super) fn ps(script: &str) -> (bool, String) {
    run("powershell.exe", &["-NoProfile", "-NonInteractive", "-Command", script])
}

/// A PowerShell single-quoted string.
pub(super) fn psq(s: &str) -> String {
    format!("'{}'", s.replace('\'', "''"))
}

/// Current start mode as `sc config` spells it. None = service missing, or boot/system driver (never touched).
pub(super) fn start_mode(name: &str) -> Option<&'static str> {
    svc::start_mode(name)
}

#[derive(Debug, PartialEq)]
pub(super) enum Val {
    Missing,
    Dword(u32),
    Other, // a value of another type: not ours to overwrite
}

/// The value now, read natively; HKCU = the signed-in user's (see `reg::user_path`).
pub(super) fn reg_val(key: &str, value: &str) -> Val {
    let key = reg::user_path(key);
    match reg::get_dword(&key, value) {
        Some(d) => Val::Dword(d),
        None if reg::exists(&key, Some(value)) => Val::Other,
        None => Val::Missing,
    }
}

/// Writes the value and reads it back (common::reg): false = it does not read as `data`.
pub(super) fn reg_set(key: &str, value: &str, data: u32) -> bool {
    reg::set_dword(&reg::user_path(key), value, data)
}

pub(super) fn hosts_path() -> PathBuf {
    PathBuf::from(env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\drivers\etc\hosts")
}

/// Task paths (`\Folder\Name`) from `schtasks /query /fo csv /nh`: the first column, quoted.
pub(super) fn parse_task_names(csv: &str) -> Vec<String> {
    let mut v: Vec<String> = csv.lines().filter_map(|l| l.strip_prefix('"')?.split('"').next().map(str::to_string)).filter(|n| n.starts_with('\\')).collect();
    v.dedup();
    v
}

pub(super) fn is_updater_task(name: &str) -> bool {
    UPD_TASKS.iter().any(|p| name.to_lowercase().starts_with(&p.to_lowercase()))
}

pub(super) fn updater_tasks() -> Vec<String> {
    installed_task_names().iter().filter(|n| is_updater_task(n)).cloned().collect()
}

fn tasks_dir() -> PathBuf {
    PathBuf::from(env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into())).join(r"System32\Tasks")
}

fn walk_tasks(dir: &Path, prefix: &str, out: &mut Vec<String>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let name = format!("{prefix}\\{}", e.file_name().to_string_lossy());
        match e.file_type() {
            Ok(t) if t.is_dir() => walk_tasks(&e.path(), &name, out),
            Ok(_) => out.push(name),
            Err(_) => {}
        }
    }
}

/// Every registered task (`\Folder\Name`). Read from the task files: one directory walk instead of a `schtasks` process, and the
/// list does not change while this program runs (a task is disabled, never removed). `schtasks` stays the fallback.
pub(super) fn installed_task_names() -> &'static [String] {
    static NAMES: std::sync::OnceLock<Vec<String>> = std::sync::OnceLock::new();
    NAMES.get_or_init(|| {
        let mut v = vec![];
        walk_tasks(&tasks_dir(), "", &mut v);
        if v.is_empty() {
            let (_, out) = run("schtasks.exe", &["/query", "/fo", "csv", "/nh"]);
            v = parse_task_names(&out);
        }
        v
    })
}

/// A task file is UTF-16 with a byte-order mark (what Task Scheduler writes), or plain UTF-8.
pub(super) fn decode_task_xml(b: &[u8]) -> String {
    match b {
        [0xFF, 0xFE, rest @ ..] => String::from_utf16_lossy(&rest.as_chunks::<2>().0.iter().map(|c| u16::from_le_bytes([c[0], c[1]])).collect::<Vec<_>>()),
        [0xEF, 0xBB, 0xBF, rest @ ..] => String::from_utf8_lossy(rest).into_owned(),
        _ => String::from_utf8_lossy(b).into_owned(),
    }
}

/// The task's own Enabled flag (inside <Settings>; triggers carry their own flags).
pub(super) fn enabled_in_xml(xml: &str) -> Option<bool> {
    let settings = xml.split("<Settings>").nth(1)?.split("</Settings>").next()?;
    Some(!settings.contains("<Enabled>false</Enabled>"))
}

pub(super) fn task_enabled(name: &str) -> Option<bool> {
    let from_file = name.strip_prefix('\\').and_then(|rel| fs::read(tasks_dir().join(rel)).ok()).and_then(|b| enabled_in_xml(&decode_task_xml(&b)));
    if from_file.is_some() {
        return from_file;
    }
    let (ok, xml) = run("schtasks.exe", &["/query", "/tn", name, "/xml"]);
    if !ok {
        return None;
    }
    enabled_in_xml(&xml)
}

pub(super) fn has_winget() -> bool {
    run("where.exe", &["winget"]).0
}

/// Folders where a build or a game reads thousands of files: caches of cargo, rustup, npm, pip, NuGet, and game libraries.
pub(super) fn defender_paths() -> Vec<String> {
    let mut v = vec![];
    if let Some(home) = env::var_os("USERPROFILE").map(PathBuf::from) {
        for d in [".cargo", ".rustup", r".nuget\packages", r".gradle\caches", r".m2\repository"] {
            v.push(home.join(d));
        }
    }
    if let Some(la) = oxyde_common::paths::local_appdata("") {
        v.push(la.join("npm-cache"));
        v.push(la.join(r"pip\cache"));
        v.push(la.join(r"Yarn\Cache"));
        v.push(la.join(r"pnpm\store"));
    }
    if let Some(pf) = env::var_os("ProgramFiles").map(PathBuf::from) {
        v.push(pf.join("Epic Games"));
    }
    v.extend(steam_libraries());
    // SteamPath is stored with forward slashes and in lower case: one spelling per folder
    let mut seen = std::collections::HashSet::new();
    v.into_iter().filter(|p| p.is_dir()).map(|p| p.display().to_string().replace('/', "\\")).filter(|p| seen.insert(p.to_lowercase())).collect()
}

pub(super) fn steam_libraries() -> Vec<PathBuf> {
    let Some(root) = reg::get_text(&reg::user_path(r"HKCU\Software\Valve\Steam"), "SteamPath") else { return vec![] };
    let root = root.as_str();
    let vdf = fs::read_to_string(Path::new(root).join(r"steamapps\libraryfolders.vdf")).unwrap_or_default();
    let mut libs = vec![PathBuf::from(root)];
    libs.extend(parse_vdf_paths(&vdf).into_iter().map(PathBuf::from));
    libs.into_iter().map(|l| l.join(r"steamapps\common")).collect()
}

/// `"path"		"D:\\SteamLibrary"` lines of libraryfolders.vdf (backslashes are escaped there).
pub(super) fn parse_vdf_paths(vdf: &str) -> Vec<String> {
    vdf.lines()
        .filter_map(|l| {
            let f: Vec<&str> = l.split('"').collect();
            (f.len() >= 4 && f[1] == "path").then(|| f[3].replace(r"\\", r"\"))
        })
        .collect()
}

/// Current Defender exclusions (paths and processes), lower case. Err when Defender is not running (another antivirus).
pub(super) fn defender_exclusions() -> Result<Vec<String>, String> {
    let (ok, out) = ps("$p=Get-MpPreference -ErrorAction Stop; $p.ExclusionPath; $p.ExclusionProcess");
    if !ok {
        return Err("Microsoft Defender n'est pas actif ici (un autre antivirus ?) : rien à exclure".into());
    }
    Ok(out.lines().map(|l| l.trim().to_lowercase()).filter(|l| !l.is_empty()).collect())
}
