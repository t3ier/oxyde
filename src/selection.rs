//! Pure rules of the installer: which mode the exe runs in, where Oxyde installs itself, default component selection for
//! `install all`, and what a switch of the window changes. Std only: it is also a test target.
use std::path::{Path, PathBuf};

/// `Setup`: the exe runs from anywhere but `%ProgramFiles%\Oxyde\` and only offers to install itself.
/// `App`: it runs from the installed folder and shows the modules.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Mode {
    Setup,
    App,
}

/// Where Oxyde installs itself: `<Program Files>\Oxyde`.
pub(crate) fn home_dir(program_files: &Path) -> PathBuf {
    program_files.join("Oxyde")
}

/// The installed copy: `<Program Files>\Oxyde\Oxyde.exe`.
pub(crate) fn home_exe(program_files: &Path) -> PathBuf {
    home_dir(program_files).join("Oxyde.exe")
}

/// A path as comparable text: lower case, `\` separators, no `\\?\` prefix (canonicalize adds it), no trailing separator.
fn norm(p: &Path) -> String {
    let s = p.to_string_lossy().replace('/', "\\").to_lowercase();
    s.strip_prefix("\\\\?\\").unwrap_or(&s).trim_end_matches('\\').to_string()
}

/// The mode of an exe: `App` only when it sits directly in the installed folder.
pub(crate) fn mode_for(exe: &Path, program_files: &Path) -> Mode {
    match exe.parent() {
        Some(d) if norm(d) == norm(&home_dir(program_files)) => Mode::App,
        _ => Mode::Setup,
    }
}

/// The `payload\` folders an exe may take its modules from instead of its embedded copies: next to the installed Oxyde
/// (`Program Files` is admin-only), or the cargo `target\release` layout of a build. Never next to an exe run from a folder a
/// user can write (Downloads, a USB stick): a planted `payload\rs.exe` would be installed as SYSTEM.
pub(crate) fn payload_dirs(exe_dir: &Path, program_files: &Path) -> Vec<PathBuf> {
    if norm(exe_dir) == norm(&home_dir(program_files)) {
        vec![exe_dir.join("payload")]
    } else if norm(exe_dir).ends_with("\\target\\release") {
        vec![exe_dir.join(r"..\..\payload")]
    } else {
        vec![]
    }
}

/// A version as numbers: "0.8.1" or "v0.8.1" (missing parts count as 0, anything after a `-` or `+` is ignored).
pub(crate) fn parse_version(s: &str) -> Option<(u32, u32, u32)> {
    let core = s.trim().trim_start_matches(['v', 'V']).split(['-', '+']).next()?;
    let mut parts = core.split('.');
    let mut next = || parts.next().map_or(Some(0), |p| p.trim().parse().ok());
    let v = (next()?, next()?, next()?);
    (!core.is_empty() && parts.next().is_none()).then_some(v)
}

/// How the exe that was just started compares with the installed copy.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Relation {
    Newer,
    Same,
    Older,
    /// One of the two versions is unreadable: updating is allowed, nothing can be compared.
    Unknown,
}

/// This exe (`new`) against the installed version.
pub(crate) fn relation(installed: Option<&str>, new: &str) -> Relation {
    match (installed.and_then(parse_version), parse_version(new)) {
        (Some(i), Some(n)) => match n.cmp(&i) {
            std::cmp::Ordering::Greater => Relation::Newer,
            std::cmp::Ordering::Equal => Relation::Same,
            std::cmp::Ordering::Less => Relation::Older,
        },
        _ => Relation::Unknown,
    }
}

/// What the welcome screen offers: "Installer Oxyde", or "Mettre à jour Oxyde" when Oxyde.exe is already in Program Files.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Offer {
    Install,
    Update(Relation),
}

impl Offer {
    /// Going back to an older version needs an explicit confirmation.
    pub(crate) fn needs_confirmation(self) -> bool {
        self == Offer::Update(Relation::Older)
    }
}

/// The page the application opens on: `--page accueil|reglages|<module>`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum StartPage {
    Home,
    Settings,
    /// A module's page, by its slug (`debloat`, `explorateur`, `fichiers`, `taches`, `photos`, `nettoyage`, `capture`).
    Module(&'static str),
}

/// Every module page: its slug and the other names it answers to (the program names, for the programs that call Oxyde).
pub(crate) const MODULE_PAGES: [(&str, &[&str]); 7] = [
    ("debloat", &["debloat", "débloat"]),
    ("explorateur", &["rust-explorer", "explorer", "rust-search", "recherche", "search"]),
    ("fichiers", &["rust-explorer-app", "files"]),
    ("taches", &["rtaskmgr-win32", "rtaskmgr", "taskmgr", "gestionnaire"]),
    ("photos", &["rust-photos", "visionneuse", "images"]),
    ("nettoyage", &["rust-cleanup", "cleanup", "nettoyer"]),
    ("capture", &["rust-capture", "capture", "capture d'ecran", "capture d'écran", "screenshot"]),
];

/// The page named `name` (accents and case do not matter); the old `modules` and `options` still open home and settings.
pub(crate) fn page_named(name: &str) -> Option<StartPage> {
    let n = name.trim().to_lowercase();
    match n.as_str() {
        "accueil" | "modules" | "home" => Some(StartPage::Home),
        "reglages" | "réglages" | "options" | "settings" => Some(StartPage::Settings),
        _ => MODULE_PAGES.iter().find(|(slug, alias)| *slug == n || alias.contains(&n.as_str())).map(|(slug, _)| StartPage::Module(slug)),
    }
}

/// `--page <name>` and nothing else on the line: the way the bar and the other programs open a page of Oxyde.
pub(crate) fn start_page(args: &[String]) -> Option<StartPage> {
    match args {
        [flag, page] if flag == "--page" => page_named(page),
        _ => None,
    }
}

/// A word without accents and in lower case: the sort key of the menu (Débloat sits between Barre and Explorateur).
pub(crate) fn fold(s: &str) -> String {
    s.chars()
        .map(|c| match c.to_lowercase().next().unwrap_or(c) {
            'é' | 'è' | 'ê' | 'ë' => 'e',
            'à' | 'â' | 'ä' => 'a',
            'î' | 'ï' => 'i',
            'ô' | 'ö' => 'o',
            'ù' | 'û' | 'ü' => 'u',
            'ç' => 'c',
            c => c.to_lowercase().next().unwrap_or(c),
        })
        .collect()
}

/// The order of the menu: the indexes of `labels`, alphabetical in French (stable for equal words).
pub(crate) fn alphabetical(labels: &[&str]) -> Vec<usize> {
    let mut idx: Vec<usize> = (0..labels.len()).collect();
    idx.sort_by_key(|&i| fold(labels[i]));
    idx
}

/// A slider value snapped to its step and bounds (the window turns a mouse position into one of these).
pub(crate) fn snap(v: f32, min: f32, max: f32, step: f32) -> f32 {
    (((v - min) / step).round() * step + min).clamp(min, max)
}

pub(crate) const RUST_EXPLORER: &str = "rust-explorer";

pub(crate) fn selected_by_default(name: &str, installed: bool) -> bool {
    name != RUST_EXPLORER || installed
}

/// What the window's button does with the switches: (to remove, to install). A switch says "I want this installed", so
/// only the difference is touched. `rows` is in install order; removal runs backwards.
pub(crate) fn plan(rows: &[usize], installed: impl Fn(usize) -> bool, wanted: impl Fn(usize) -> bool) -> (Vec<usize>, Vec<usize>) {
    let remove = rows.iter().rev().copied().filter(|&i| installed(i) && !wanted(i)).collect();
    let install = rows.iter().copied().filter(|&i| !installed(i) && wanted(i)).collect();
    (remove, install)
}

/// "Supprimer Oxyde" removes the installed copy only when every module was undone: the journals live in that folder, and a
/// failed undo keeps its journal so that it can be retried.
pub(crate) fn remove_self_allowed(undo_errors: &[String]) -> bool {
    undo_errors.is_empty()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn plan_touches_only_the_difference() {
        // 0 installed+wanted, 1 installed+unwanted, 2 new+wanted, 3 new+unwanted, 4 installed+unwanted
        let inst = [true, true, false, false, true];
        let want = [true, false, true, false, false];
        let (rm, add) = plan(&[0, 1, 2, 3, 4], |i| inst[i], |i| want[i]);
        assert_eq!(rm, vec![4, 1]); // backwards
        assert_eq!(add, vec![2]);
    }

    #[test]
    fn page_argument_opens_the_right_page() {
        let a = |v: &[&str]| v.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(start_page(&a(&["--page", "options"])), Some(StartPage::Settings));
        assert_eq!(start_page(&a(&["--page", "reglages"])), Some(StartPage::Settings));
        assert_eq!(start_page(&a(&["--page", "modules"])), Some(StartPage::Home));
        assert_eq!(start_page(&a(&["--page", "accueil"])), Some(StartPage::Home));
        assert_eq!(start_page(&a(&["--page", "barre"])), None);
        assert_eq!(start_page(&a(&["--page", "rtaskmgr-win32"])), Some(StartPage::Module("taches")));
        assert_eq!(start_page(&a(&["--page", "autre"])), None);
        assert_eq!(start_page(&a(&["--page"])), None);
        assert_eq!(start_page(&a(&["list"])), None);
        for (slug, _) in MODULE_PAGES {
            assert_eq!(page_named(slug), Some(StartPage::Module(slug)));
        }
    }

    #[test]
    fn the_menu_is_alphabetical_in_french() {
        let labels = ["Recherche", "Gestionnaire des tâches", "Explorateur", "Fichiers", "Débloat"];
        let order: Vec<&str> = alphabetical(&labels).into_iter().map(|i| labels[i]).collect();
        assert_eq!(order, ["Débloat", "Explorateur", "Fichiers", "Gestionnaire des tâches", "Recherche"]);
        assert_eq!(fold("Éléphant"), "elephant");
    }

    #[test]
    fn sliders_snap_to_their_step() {
        assert_eq!(snap(47.0, 50.0, 100.0, 10.0), 50.0);
        assert_eq!(snap(64.0, 50.0, 100.0, 10.0), 60.0);
        assert_eq!(snap(66.0, 50.0, 100.0, 10.0), 70.0);
        assert_eq!(snap(999.0, 30.0, 100.0, 5.0), 100.0);
        assert_eq!(snap(87.0, 30.0, 100.0, 5.0), 85.0);
    }

    #[test]
    fn fresh_install_does_not_replace_explorer_by_default() {
        assert!(!selected_by_default(RUST_EXPLORER, false));
    }

    #[test]
    fn mode_follows_the_folder_of_the_exe() {
        let pf = Path::new(r"C:\Program Files");
        assert_eq!(mode_for(Path::new(r"C:\Program Files\Oxyde\Oxyde.exe"), pf), Mode::App);
        assert_eq!(mode_for(Path::new(r"c:\program files\oxyde\oxyde.exe"), pf), Mode::App, "case does not matter");
        assert_eq!(mode_for(Path::new(r"\\?\C:\Program Files\Oxyde\Oxyde.exe"), pf), Mode::App, "canonical form");
        assert_eq!(mode_for(Path::new(r"C:\Users\me\Downloads\oxyde.exe"), pf), Mode::Setup);
        assert_eq!(mode_for(Path::new(r"C:\Program Files\Oxyde\sub\Oxyde.exe"), pf), Mode::Setup, "only the folder itself");
        assert_eq!(mode_for(Path::new(r"C:\Program Files\Oxyde2\Oxyde.exe"), pf), Mode::Setup, "not a prefix match");
        assert_eq!(mode_for(Path::new(r"C:\Program Files (x86)\Oxyde\Oxyde.exe"), pf), Mode::Setup);
        assert_eq!(mode_for(Path::new("Oxyde.exe"), pf), Mode::Setup);
    }

    #[test]
    fn install_targets_are_under_program_files() {
        let pf = Path::new(r"C:\Program Files");
        assert_eq!(home_dir(pf), PathBuf::from(r"C:\Program Files\Oxyde"));
        assert_eq!(home_exe(pf), PathBuf::from(r"C:\Program Files\Oxyde\Oxyde.exe"));
    }

    #[test]
    fn existing_rust_explorer_is_selected_for_gui_updates() {
        assert!(selected_by_default(RUST_EXPLORER, true));
    }

    #[test]
    fn versions_parse_with_or_without_v() {
        assert_eq!(parse_version("0.8.1"), Some((0, 8, 1)));
        assert_eq!(parse_version("v1.2.3"), Some((1, 2, 3)));
        assert_eq!(parse_version(" 1.2 "), Some((1, 2, 0)));
        assert_eq!(parse_version("2.0.0-beta+7"), Some((2, 0, 0)));
        assert_eq!(parse_version(""), None);
        assert_eq!(parse_version("abc"), None);
        assert_eq!(parse_version("1.2.3.4"), None);
        assert_eq!(parse_version("1..3"), None);
    }

    #[test]
    fn versions_compare_as_numbers_not_text() {
        assert_eq!(relation(Some("0.8.1"), "0.9.0"), Relation::Newer);
        assert_eq!(relation(Some("0.9.0"), "0.10.0"), Relation::Newer, "10 > 9");
        assert_eq!(relation(Some("v0.8.1"), "0.8.1"), Relation::Same);
        assert_eq!(relation(Some("1.0.0"), "0.8.1"), Relation::Older);
        assert_eq!(relation(Some("0.8.2"), "0.8.1"), Relation::Older);
        assert_eq!(relation(None, "0.8.1"), Relation::Unknown);
        assert_eq!(relation(Some("???"), "0.8.1"), Relation::Unknown);
    }

    #[test]
    fn only_going_back_needs_confirmation() {
        assert!(Offer::Update(Relation::Older).needs_confirmation());
        for r in [Relation::Newer, Relation::Same, Relation::Unknown] {
            assert!(!Offer::Update(r).needs_confirmation());
        }
        assert!(!Offer::Install.needs_confirmation());
    }

    #[test]
    fn a_failed_undo_keeps_oxyde_and_its_journals() {
        assert!(remove_self_allowed(&[]));
        assert!(!remove_self_allowed(&["debloat: Defender".to_string()]));
    }

    #[test]
    fn modules_come_from_disk_only_next_to_the_installed_exe_or_a_build() {
        let pf = Path::new(r"C:\Program Files");
        assert_eq!(payload_dirs(Path::new(r"C:\Program Files\Oxyde"), pf), vec![PathBuf::from(r"C:\Program Files\Oxyde\payload")]);
        assert_eq!(payload_dirs(Path::new(r"C:\dev\oxyde\target\release"), pf).len(), 1);
        assert!(payload_dirs(Path::new(r"C:\Users\x\Downloads"), pf).is_empty());
        assert!(payload_dirs(Path::new(r"D:\usb"), pf).is_empty());
    }
}
