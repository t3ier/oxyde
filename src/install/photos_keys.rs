//! Pixel in the registry: what makes Windows list it as a program that can open images ("Open with", the Default apps
//! page). Only per-user keys (HKCU). Windows 11 protects the user's choice of default app (UserChoice carries a hash), so nothing
//! here, or anywhere, can make Pixel the default: the user picks it once in Settings.
//!
//! Pure (no registry access): `install_ops` and `remove_ops` are plain lists. The installer plays them through reg.exe, which
//! also aims HKCU at the signed-in user; the tests below check that undo mirrors do and leaves other programs' keys alone.
//! Also a test target of the workspace root (std only apart from the shared extension list).
use oxyde_common::imgview::{IMAGE_EXTS, REGISTERED_NAME};

/// The file name of the installed exe: also the name of its `Applications\<name>` key, which Windows requires to match.
pub(crate) const EXE: &str = "oxyde-photos.exe";
pub(crate) const PROG_ID: &str = "OxydePhotos.Image";
const CLASSES: &str = r"HKCU\Software\Classes";
const CAPS: &str = r"Software\Oxyde\Photos\Capabilities";

/// One registry change.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Op {
    /// `reg add key /v name /t REG_SZ /d data` (`name` empty: the key's default value).
    Set { key: String, name: String, data: String },
    /// `reg delete key /f`: a whole key, only ever one of ours.
    DelKey(String),
    /// `reg delete key /v name /f`: one value of a key that other programs share.
    DelValue { key: String, name: String },
}

fn set(key: &str, name: &str, data: &str) -> Op {
    Op::Set { key: key.to_string(), name: name.to_string(), data: data.to_string() }
}

/// The extensions Pixel offers to open (what WIC reads), with their dot.
pub(crate) fn types() -> Vec<String> {
    IMAGE_EXTS.iter().filter(|e| **e != "dib").map(|e| format!(".{e}")).collect()
}

/// Everything the install writes. `exe` is the full path of the installed `oxyde-photos.exe`.
pub(crate) fn install_ops(exe: &str) -> Vec<Op> {
    let cmd = format!("\"{exe}\" \"%1\"");
    let app = format!(r"{CLASSES}\Applications\{EXE}");
    let prog = format!(r"{CLASSES}\{PROG_ID}");
    let caps = format!(r"HKCU\{CAPS}");
    let mut v = vec![
        set(&app, "FriendlyAppName", "Oxyde Pixel"),
        set(&format!(r"{app}\shell\open\command"), "", &cmd),
        set(&prog, "", "Image (Pixel)"),
        set(&format!(r"{prog}\DefaultIcon"), "", &format!("\"{exe}\",0")),
        set(&format!(r"{prog}\shell\open\command"), "", &cmd),
        set(&caps, "ApplicationName", "Oxyde Pixel"),
        set(&caps, "ApplicationDescription", "Visionneuse d'images ultra légère"),
        set(r"HKCU\Software\RegisteredApplications", REGISTERED_NAME, CAPS),
    ];
    for t in types() {
        v.push(set(&format!(r"{app}\SupportedTypes"), &t, ""));
        v.push(set(&format!(r"{caps}\FileAssociations"), &t, PROG_ID));
        v.push(set(&format!(r"{CLASSES}\{t}\OpenWithProgids"), PROG_ID, ""));
    }
    v
}

/// What the removal deletes: our own keys whole, and only our value in the keys shared with other programs. Applied to a
/// half-done install too (a failed install is rolled back through it): deleting what is not there is not an error.
pub(crate) fn remove_ops() -> Vec<Op> {
    let mut v: Vec<Op> = types().into_iter().map(|t| Op::DelValue { key: format!(r"{CLASSES}\{t}\OpenWithProgids"), name: PROG_ID.into() }).collect();
    v.push(Op::DelValue { key: r"HKCU\Software\RegisteredApplications".into(), name: REGISTERED_NAME.into() });
    v.push(Op::DelKey(r"HKCU\Software\Oxyde\Photos".into()));
    v.push(Op::DelKey(format!(r"{CLASSES}\{PROG_ID}")));
    v.push(Op::DelKey(format!(r"{CLASSES}\Applications\{EXE}")));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    const SHARED: [&str; 2] = [r"HKCU\Software\RegisteredApplications", r"HKCU\Software\Classes\."];

    #[test]
    fn writes_only_per_user_keys() {
        for op in install_ops(r"C:\Program Files\oxyde-photos\oxyde-photos.exe") {
            let Op::Set { key, .. } = op else { panic!("l'installation n'écrit que des valeurs") };
            assert!(key.starts_with(r"HKCU\Software\"), "{key}");
        }
    }

    #[test]
    fn registers_the_app_the_way_windows_expects() {
        let ops = install_ops(r"C:\x\oxyde-photos.exe");
        let has = |key: &str, name: &str, data: &str| ops.contains(&set(key, name, data));
        assert!(has(r"HKCU\Software\Classes\Applications\oxyde-photos.exe\shell\open\command", "", r#""C:\x\oxyde-photos.exe" "%1""#));
        assert!(has(r"HKCU\Software\Classes\Applications\oxyde-photos.exe\SupportedTypes", ".jpg", ""));
        assert!(has(r"HKCU\Software\Oxyde\Photos\Capabilities\FileAssociations", ".png", PROG_ID));
        assert!(has(r"HKCU\Software\RegisteredApplications", "OxydePhotos", r"Software\Oxyde\Photos\Capabilities"));
        assert!(has(r"HKCU\Software\Classes\.webp\OpenWithProgids", PROG_ID, ""));
    }

    /// Le nom change, pas l'identité : `UserChoice` de l'utilisateur vise `PROG_ID`, et la page des Paramètres `REGISTERED_NAME`.
    #[test]
    fn the_visible_name_changes_without_losing_the_default_app() {
        assert_eq!((PROG_ID, REGISTERED_NAME), ("OxydePhotos.Image", "OxydePhotos"));
        let ops = install_ops("x");
        assert!(ops.contains(&set(r"HKCU\Software\Oxyde\Photos\Capabilities", "ApplicationName", "Oxyde Pixel")));
        assert!(ops.contains(&set(r"HKCU\Software\Classes\Applications\oxyde-photos.exe", "FriendlyAppName", "Oxyde Pixel")));
    }

    #[test]
    fn removal_undoes_everything_and_spares_other_programs() {
        let del = remove_ops();
        for op in install_ops(r"C:\x\oxyde-photos.exe") {
            let Op::Set { key, name, .. } = op else { unreachable!() };
            let covered = del.iter().any(|d| match d {
                Op::DelKey(k) => key == *k || key.starts_with(&format!(r"{k}\")),
                Op::DelValue { key: k, name: n } => *k == key && *n == name,
                Op::Set { .. } => false,
            });
            assert!(covered, "{key} / {name} n'est pas retiré");
        }
        for d in &del {
            if let Op::DelKey(k) = d {
                // a whole key is deleted only inside our own namespace
                assert!(k.contains("Oxyde") || k.ends_with(EXE), "{k} n'est pas à nous");
                assert!(!SHARED.iter().any(|s| k.starts_with(s)), "{k}");
            }
        }
    }

    #[test]
    fn extensions_are_dotted_and_lower_case() {
        let t = types();
        assert!(t.contains(&".jpg".to_string()) && t.contains(&".heic".to_string()));
        assert!(t.iter().all(|e| e.starts_with('.') && *e == e.to_lowercase()));
    }
}
