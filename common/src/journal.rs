//! The change journal, one file per plugin (or per plugin group): every system change is written down, old state first,
//! BEFORE the change; undo plays it back newest first. So the oldest line of an item holds the original (an update records
//! nothing new) and one playback restores everything. One change per line, the last field may contain `|`:
//!   reg|<key>|<name>|-              the value did not exist: undo deletes it
//!   reg|<key>|<name>|<TYPE>|<data>  undo writes it back (reg add /t TYPE /d data)
//!   svc|<name>|<mode>               undo: sc config <name> start= <mode>
//!   svcrun|<name>                   the service was running and we stopped it: undo starts it (written BEFORE its svc line,
//!                                   so a newest-first playback restores the start mode first, then starts it)
//!   task|<path>                     a scheduled task we disabled: undo enables it
//!   newtask|<path>                  a scheduled task we created: undo deletes it
//!   mpx|path|<p> / mpx|proc|<p>     a Defender exclusion we added: undo removes it
//!
//! Files live in `%ProgramFiles%\Oxyde\journal\` (administrators only: the elevated undo replays them, so a file a user could
//! plant or edit would be a way to write any HKLM value). A file anywhere else is refused (`Journal::from_path`).
use std::{
    fs::{self, OpenOptions},
    io::Write,
    path::{Path, PathBuf},
};

#[derive(Debug, PartialEq, Clone)]
pub enum Entry {
    Reg { key: String, name: String, old: Option<(String, String)> },
    Svc { name: String, mode: String },
    SvcRun { name: String },
    TaskOff { path: String },
    TaskNew { path: String },
    Exclusion { process: bool, value: String },
}

/// Types reg.exe writes back exactly from what `reg query` printed (DWORD data is kept as decimal).
const TYPES: [&str; 3] = ["REG_SZ", "REG_EXPAND_SZ", "REG_DWORD"];

/// A field that is stored as is: one line, no separator, no NUL, not blank.
fn field_ok(s: &str) -> bool {
    !s.trim().is_empty() && !s.contains(['\r', '\n', '|', '\0'])
}

impl Entry {
    /// The journal line; None when the entry cannot be stored faithfully (then the change must not be made).
    pub fn line(&self) -> Option<String> {
        let ok = |s: &str| !s.contains(['\r', '\n', '\0']);
        match self {
            Entry::Reg { key, name, old } => {
                // shortcut: no default values ((Default) prints localized text when unset), add them when a plugin needs one
                if name.is_empty() || !ok(key) || !ok(name) || key.contains('|') || name.contains('|') {
                    return None;
                }
                match old {
                    None => Some(format!("reg|{key}|{name}|-")),
                    Some((ty, d)) if TYPES.contains(&ty.as_str()) && ok(d) && (ty != "REG_DWORD" || d.parse::<u32>().is_ok()) => Some(format!("reg|{key}|{name}|{ty}|{d}")),
                    Some(_) => None,
                }
            }
            Entry::Svc { name, mode } => (field_ok(name) && ["auto", "delayed-auto", "demand", "disabled"].contains(&mode.as_str())).then(|| format!("svc|{name}|{mode}")),
            Entry::SvcRun { name } => field_ok(name).then(|| format!("svcrun|{name}")),
            Entry::TaskOff { path } => (field_ok(path) && path.starts_with('\\')).then(|| format!("task|{path}")),
            Entry::TaskNew { path } => (field_ok(path) && path.starts_with('\\')).then(|| format!("newtask|{path}")),
            Entry::Exclusion { process, value } => field_ok(value).then(|| format!("mpx|{}|{value}", if *process { "proc" } else { "path" })),
        }
    }

    pub fn parse(l: &str) -> Option<Entry> {
        let f: Vec<&str> = l.trim_end_matches(['\r', '\n']).splitn(5, '|').collect();
        let s = |i: usize| f[i].to_string();
        match f.as_slice() {
            ["reg", _, n, "-"] if !n.is_empty() => Some(Entry::Reg { key: s(1), name: s(2), old: None }),
            ["reg", _, n, ty, _] if !n.is_empty() && TYPES.contains(ty) => Some(Entry::Reg { key: s(1), name: s(2), old: Some((s(3), s(4))) }),
            ["svc", _, _] => Some(Entry::Svc { name: s(1), mode: s(2) }),
            ["svcrun", _] => Some(Entry::SvcRun { name: s(1) }),
            ["task", _] => Some(Entry::TaskOff { path: s(1) }),
            ["newtask", _] => Some(Entry::TaskNew { path: s(1) }),
            ["mpx", "path", _] => Some(Entry::Exclusion { process: false, value: s(2) }),
            ["mpx", "proc", _] => Some(Entry::Exclusion { process: true, value: s(2) }),
            _ => None,
        }
        .filter(|e| e.line().is_some())
    }

    /// Both describe the same value, service, task or exclusion: the later one is not recorded.
    pub fn same(&self, o: &Entry) -> bool {
        match (self, o) {
            (Entry::Reg { key: a, name: b, .. }, Entry::Reg { key: c, name: d, .. }) => a.eq_ignore_ascii_case(c) && b.eq_ignore_ascii_case(d),
            (Entry::Svc { name: a, .. }, Entry::Svc { name: b, .. }) | (Entry::SvcRun { name: a }, Entry::SvcRun { name: b }) => a.eq_ignore_ascii_case(b),
            (Entry::TaskOff { path: a }, Entry::TaskOff { path: b }) | (Entry::TaskNew { path: a }, Entry::TaskNew { path: b }) => a.eq_ignore_ascii_case(b),
            (Entry::Exclusion { process: p, value: a }, Entry::Exclusion { process: q, value: b }) => p == q && a.eq_ignore_ascii_case(b),
            _ => false,
        }
    }
}

/// Every entry, oldest first. Returns the one-based line number if a record is malformed or incomplete.
pub fn parse_all(text: &str) -> Result<Vec<Entry>, usize> {
    text.split_inclusive('\n')
        .enumerate()
        .map(|(i, line)| line.strip_suffix('\n').and_then(Entry::parse).ok_or(i + 1))
        .collect()
}

/// The text up to the last line break: a final line without one is a record torn by a power cut. It was written before the change
/// it describes, so that change never happened and dropping the line loses nothing.
fn complete_part(text: &str) -> &str {
    text.rfind('\n').map_or("", |i| &text[..=i])
}

/// `sc config` start mode from a service's Start and DelayedAutostart values. None = boot/system driver or unknown: never touched.
pub fn svc_mode(start: Option<u32>, delayed: Option<u32>) -> Option<&'static str> {
    match (start?, delayed.unwrap_or(0)) {
        (2, 0) => Some("auto"),
        (2, _) => Some("delayed-auto"),
        (3, _) => Some("demand"),
        (4, _) => Some("disabled"),
        _ => None,
    }
}

/// `%ProgramFiles%\Oxyde\journal`.
pub fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into())).join(r"Oxyde\journal")
}

fn same_dir(a: &Path, b: &Path) -> bool {
    match (fs::canonicalize(a), fs::canonicalize(b)) {
        (Ok(a), Ok(b)) => a == b,
        _ => false,
    }
}

/// One journal file. The folder must be the journal folder itself (checked on every access, links resolved).
pub struct Journal {
    root: PathBuf,
    path: PathBuf,
}

impl Journal {
    /// `name` is a plain file stem (letters, digits, `-`, `_`): the file is `<journal folder>\<name>.txt`.
    pub fn open(name: &str) -> Result<Journal, String> {
        Journal::in_dir(dir(), name)
    }

    /// For tests and tools: the same with another journal folder.
    pub fn in_dir(root: PathBuf, name: &str) -> Result<Journal, String> {
        if name.is_empty() || !name.chars().all(|c| c.is_ascii_alphanumeric() || c == '-' || c == '_') {
            return Err(format!("nom de journal non valide {name:?}"));
        }
        let path = root.join(format!("{name}.txt"));
        Ok(Journal { root, path })
    }

    /// A journal given as a path: refused unless it sits directly in the journal folder.
    pub fn from_path(path: &Path) -> Result<Journal, String> {
        let name = path.file_stem().and_then(|s| s.to_str()).ok_or("invalid journal path")?;
        let j = Journal::open(name)?;
        if path.parent().is_none_or(|p| !same_dir(p, &j.root)) || path.extension().is_none_or(|e| e != "txt") {
            return Err(format!("{} : pas dans {} : refusé", path.display(), j.root.display()));
        }
        Ok(j)
    }

    pub fn path(&self) -> &Path {
        &self.path
    }

    /// The file exists (something is recorded: the group is applied).
    pub fn exists(&self) -> bool {
        self.path.is_file()
    }

    fn guard(&self) -> Result<(), String> {
        if self.path.parent().is_some_and(|p| same_dir(p, &self.root)) {
            Ok(())
        } else {
            Err(format!("{} : pas dans {} : refusé", self.path.display(), self.root.display()))
        }
    }

    /// Every entry, oldest first. A missing file is empty; a corrupted one is an error and nothing is replayed.
    pub fn entries(&self) -> Result<Vec<Entry>, String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => return Ok(vec![]),
            Err(e) => return Err(format!("{}: {e}", self.path.display())),
        };
        self.guard()?;
        parse_all(complete_part(&text)).map_err(|line| format!("{} : enregistrement de journal non valide à la ligne {line}", self.path.display()))
    }

    /// Writes `e` down (and flushes it to disk) before the change it describes; an item already in the journal keeps its original.
    /// Err = not recorded: the change must not be made.
    pub fn record(&self, e: &Entry) -> Result<(), String> {
        if self.entries()?.iter().any(|x| x.same(e)) {
            return Ok(());
        }
        let line = e.line().ok_or_else(|| format!("impossible d'enregistrer l'ancien état : {e:?}"))?;
        self.drop_torn_tail()?;
        fs::create_dir_all(&self.root).map_err(|e| format!("{}: {e}", self.root.display()))?;
        self.guard()?;
        let mut f = OpenOptions::new().create(true).append(true).open(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        // one write: two (text, then line break) could be split by a power cut
        f.write_all(format!("{line}\n").as_bytes()).and_then(|_| f.sync_all()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Cuts a torn last line off the file so the next record does not get glued to it.
    fn drop_torn_tail(&self) -> Result<(), String> {
        let text = match fs::read_to_string(&self.path) {
            Ok(t) => t,
            Err(_) => return Ok(()),
        };
        let keep = complete_part(&text).len();
        if keep == text.len() {
            return Ok(());
        }
        self.guard()?;
        let f = OpenOptions::new().write(true).open(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
        f.set_len(keep as u64).and_then(|_| f.sync_all()).map_err(|e| format!("{}: {e}", self.path.display()))
    }

    /// Plays everything back, newest first. Returns the entries that failed with their error; the file is deleted only when
    /// none failed, so a retry can finish. Err = the journal itself is unreadable (nothing was touched).
    pub fn replay(&self, mut restore: impl FnMut(&Entry) -> Result<(), String>) -> Result<Vec<(Entry, String)>, String> {
        let failed: Vec<_> = self.entries()?.into_iter().rev().filter_map(|e| restore(&e).err().map(|m| (e, m))).collect();
        if failed.is_empty() && self.path.exists() {
            fs::remove_file(&self.path).map_err(|e| format!("{}: {e}", self.path.display()))?;
            let _ = fs::remove_dir(&self.root); // only when empty
        }
        Ok(failed)
    }
}

/// Puts a registry value or a service back natively. None = not a registry/service entry (the caller handles tasks, exclusions).
/// HKCU keys go to the signed-in user (`reg::user_path`); every write is read back.
pub fn restore_basic(e: &Entry) -> Option<Result<(), String>> {
    use crate::{reg, svc};
    Some(match e {
        Entry::Reg { key, name, old } => {
            let target = reg::user_path(key);
            let ok = match old {
                None => {
                    // an unloaded user hive does not prove that the value is absent
                    let hive = target.splitn(3, '\\').take(2).collect::<Vec<_>>().join("\\");
                    (target == *key || reg::exists(&hive, None)) && reg::delete_value(&target, name)
                }
                Some((ty, d)) if ty == "REG_DWORD" => d.parse().is_ok_and(|v| reg::set_dword(&target, name, v)),
                Some((ty, d)) => reg::set_text(&target, name, if ty == "REG_SZ" { 1 } else { 2 }, d),
            };
            ok.then_some(()).ok_or_else(|| format!("{key}\\{name} : non restauré"))
        }
        // a service that vanished since (uninstalled) has nothing to restore
        Entry::Svc { name, mode } => (svc::set_start(name, mode) || svc::start_mode(name).is_none()).then_some(()).ok_or_else(|| format!("{name} : mode de démarrage {mode} non restauré")),
        Entry::SvcRun { name } => (svc::start(name) || svc::start_mode(name).is_none()).then_some(()).ok_or_else(|| format!("{name} : n'a pas pu être redémarré")),
        _ => return None,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn reg(old: Option<(&str, &str)>) -> Entry {
        Entry::Reg { key: r"HKLM\SOFTWARE\X".into(), name: "Debugger".into(), old: old.map(|(t, d)| (t.into(), d.into())) }
    }

    #[test]
    fn lines_round_trip() {
        for e in [
            reg(None),
            reg(Some(("REG_SZ", r#""C:\a|b.exe" /x"#))),
            reg(Some(("REG_DWORD", "26"))),
            Entry::Svc { name: "WSearch".into(), mode: "delayed-auto".into() },
            Entry::SvcRun { name: "WSearch".into() },
            Entry::TaskOff { path: r"\Adobe Acrobat Update Task".into() },
            Entry::TaskNew { path: r"\Oxyde\Update apps".into() },
            Entry::Exclusion { process: false, value: r"C:\Users\a\.cargo".into() },
            Entry::Exclusion { process: true, value: "cargo.exe".into() },
        ] {
            assert_eq!(Entry::parse(&e.line().unwrap()), Some(e));
        }
    }

    #[test]
    fn reads_empty_journal_and_crlf_records_in_order() {
        assert_eq!(parse_all(""), Ok(vec![]));
        assert_eq!(parse_all("reg|K|V|REG_SZ|a|b\r\nsvc|S|auto\r\n").unwrap(), vec![
            Entry::Reg { key: "K".into(), name: "V".into(), old: Some(("REG_SZ".into(), "a|b".into())) },
            Entry::Svc { name: "S".into(), mode: "auto".into() },
        ]);
    }

    #[test]
    fn rejects_the_entire_journal_when_a_record_is_invalid_or_incomplete() {
        assert_eq!(parse_all("reg|K|V|-\r\ngarbage\nsvc|S|auto\n"), Err(2));
        assert_eq!(parse_all("svc|S|boot\n"), Err(1));
        assert_eq!(parse_all("svc|S|auto\nreg|K|V|REG_SZ|partial"), Err(2));
    }

    #[test]
    fn a_torn_last_record_is_dropped_and_the_next_record_is_not_glued_to_it() {
        let dir = std::env::temp_dir().join(format!("oxyde-journal-test-{}", std::process::id()));
        fs::create_dir_all(&dir).unwrap();
        let j = Journal::in_dir(dir.clone(), "torn").unwrap();
        fs::write(j.path(), "svc|S|auto\nreg|K|V|REG_SZ|part").unwrap();
        assert_eq!(j.entries().unwrap(), vec![Entry::Svc { name: "S".into(), mode: "auto".into() }]);
        j.record(&Entry::SvcRun { name: "R".into() }).unwrap();
        assert_eq!(fs::read_to_string(j.path()).unwrap(), "svc|S|auto\nsvcrun|R\n");
        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn refuses_what_it_cannot_restore() {
        assert_eq!(reg(Some(("REG_BINARY", "00ff"))).line(), None);
        assert_eq!(reg(Some(("REG_SZ", "a\nb"))).line(), None);
        assert_eq!(Entry::Reg { key: "K".into(), name: "".into(), old: None }.line(), None);
        assert_eq!(Entry::Svc { name: "S".into(), mode: "boot".into() }.line(), None);
        assert_eq!(Entry::parse("svc|S|boot"), None);
        assert_eq!(Entry::parse("reg|K|V|REG_BINARY|00"), None);
    }

    #[test]
    fn same_value_any_case() {
        let other = Entry::Reg { key: r"hklm\software\x".into(), name: "DEBUGGER".into(), old: Some(("REG_SZ".into(), "y".into())) };
        assert!(reg(None).same(&other));
        assert!(!reg(None).same(&Entry::Svc { name: "Debugger".into(), mode: "auto".into() }));
    }

    #[test]
    fn service_modes() {
        assert_eq!(svc_mode(Some(2), None), Some("auto"));
        assert_eq!(svc_mode(Some(2), Some(1)), Some("delayed-auto"));
        assert_eq!(svc_mode(Some(4), Some(1)), Some("disabled"));
        assert_eq!(svc_mode(Some(1), None), None);
        assert_eq!(svc_mode(None, None), None);
    }

    #[test]
    fn new_entry_kinds_are_strict() {
        assert_eq!(Entry::parse("task|NoSlash"), None);
        assert_eq!(Entry::parse("newtask|"), None);
        assert_eq!(Entry::parse("svcrun| "), None);
        assert_eq!(Entry::parse("mpx|dir|x"), None);
        assert_eq!(Entry::parse("mpx|path|a|b"), None);
        assert_eq!(Entry::parse("hosts|block"), None);
        assert_eq!(Entry::parse("reg|K|V|REG_DWORD|abc"), None);
        assert_eq!(Entry::Exclusion { process: false, value: "a\nb".into() }.line(), None);
        assert_eq!(parse_all("svcrun|S\ntask|\\T\nmpx|proc|x.exe\n").unwrap().len(), 3);
    }

    #[test]
    fn same_item_across_kinds() {
        let (a, b) = (Entry::TaskOff { path: r"\T".into() }, Entry::TaskNew { path: r"\T".into() });
        assert!(!a.same(&b) && a.same(&Entry::TaskOff { path: r"\t".into() }));
        let p = Entry::Exclusion { process: false, value: "C:\\X".into() };
        assert!(!p.same(&Entry::Exclusion { process: true, value: "C:\\X".into() }) && p.same(&Entry::Exclusion { process: false, value: "c:\\x".into() }));
        assert!(Entry::SvcRun { name: "A".into() }.same(&Entry::SvcRun { name: "a".into() }) && !Entry::SvcRun { name: "A".into() }.same(&Entry::Svc { name: "A".into(), mode: "auto".into() }));
    }

    fn temp(tag: &str) -> PathBuf {
        let d = std::env::temp_dir().join(format!("oxyde-journal-{tag}-{}-{}", std::process::id(), std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_nanos()));
        fs::create_dir_all(&d).unwrap();
        d
    }

    #[test]
    fn file_keeps_the_oldest_original_and_replays_newest_first() {
        let root = temp("file");
        let j = Journal::in_dir(root.clone(), "t").unwrap();
        assert!(!j.exists() && j.entries().unwrap().is_empty());
        j.record(&reg(Some(("REG_DWORD", "1")))).unwrap();
        j.record(&reg(Some(("REG_DWORD", "0")))).unwrap(); // same value: not recorded again, the first line is the original
        j.record(&Entry::SvcRun { name: "S".into() }).unwrap();
        j.record(&Entry::Svc { name: "S".into(), mode: "auto".into() }).unwrap();
        assert_eq!(j.entries().unwrap().len(), 3);
        assert_eq!(fs::read_to_string(j.path()).unwrap(), "reg|HKLM\\SOFTWARE\\X|Debugger|REG_DWORD|1\nsvcrun|S\nsvc|S|auto\n");
        assert!(j.record(&Entry::Svc { name: "T".into(), mode: "bad".into() }).is_err());
        let mut seen = vec![];
        let failed = j.replay(|e| { seen.push(e.line().unwrap()); if matches!(e, Entry::SvcRun { .. }) { Err("no".into()) } else { Ok(()) } }).unwrap();
        assert_eq!(seen, ["svc|S|auto", "svcrun|S", "reg|HKLM\\SOFTWARE\\X|Debugger|REG_DWORD|1"]);
        assert_eq!(failed.len(), 1);
        assert!(j.exists(), "kept for a retry");
        assert!(j.replay(|_| Ok(())).unwrap().is_empty());
        assert!(!j.exists());
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn corrupted_file_is_refused_and_untouched() {
        let root = temp("bad");
        let j = Journal::in_dir(root.clone(), "t").unwrap();
        for bad in ["svc|S|auto\nrubbish\n", "svc|S|auto\nrubbish\nsvc|T|auto"] {
            fs::write(j.path(), bad).unwrap();
            assert!(j.entries().is_err());
            assert!(j.replay(|_| panic!("replayed")).is_err());
            assert!(j.record(&Entry::SvcRun { name: "S".into() }).is_err());
            assert_eq!(fs::read_to_string(j.path()).unwrap(), bad);
        }
        let _ = fs::remove_dir_all(root);
    }

    #[test]
    fn refuses_files_outside_the_journal_folder() {
        let root = temp("out");
        let f = root.join("t.txt");
        fs::write(&f, "svc|S|auto\n").unwrap();
        assert!(Journal::from_path(&f).is_err(), "not under Program Files\\Oxyde\\journal");
        assert!(Journal::open("../x").is_err() && Journal::open("").is_err() && Journal::open("a b").is_err());
        let j = Journal::in_dir(dir(), "debloat-x").unwrap();
        assert!(j.path().starts_with(dir()));
        let _ = fs::remove_dir_all(root);
    }
}
