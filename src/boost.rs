//! Accélération Windows : services arrêtés à la demande (relancés ensuite), actions de `debloat.exe` rangées ici plutôt que dans
//! le Débloat, et vidage du cache mémoire. Aucun programme n'est fermé. Chaque service arrêté est d'abord écrit au journal.
use crate::*;
use oxyde_common::{guard::LockExt, journal::{Entry, Journal}, svc};

/// Les groupes de `debloat.exe` que cette page présente : le Débloat ne les montre pas.
const GROUPS: [&str; 4] = ["updaters", "background", "defender", "vbs"];

/// L'action (`groupe:…`) appartient-elle à cette page ?
pub(crate) fn owns(id: &str) -> bool {
    GROUPS.contains(&id.split(':').next().unwrap_or(""))
}

/// Des services qui ne servent qu'ensemble, arrêtés et relancés par un seul interrupteur.
pub(crate) struct Family {
    key: &'static str,
    pub(crate) title: &'static str,
    pub(crate) hint: &'static str,
    services: &'static [&'static str],
}

/// Dans l'ordre alphabétique des titres.
pub(crate) const FAMILIES: [Family; 10] = [
    Family { key: "cartes", title: "Cartes hors connexion", hint: "Les cartes téléchargées ne se mettent plus à jour.", services: &["MapsBroker"] },
    Family { key: "ea", title: "EA", hint: "Les jeux EA ne se mettent plus à jour en arrière-plan.", services: &["EABackgroundService"] },
    Family { key: "epic", title: "Epic Games", hint: "Les fonctions en ligne des jeux Epic peuvent manquer.", services: &["EpicOnlineServices"] },
    Family { key: "impression", title: "Impression", hint: "Aucune imprimante n'est disponible.", services: &["Spooler"] },
    Family { key: "erreurs", title: "Rapports d'erreurs", hint: "Les plantages ne sont plus signalés à Microsoft.", services: &["WerSvc"] },
    Family { key: "recherche", title: "Recherche Windows", hint: "La recherche de fichiers est plus lente et peut être incomplète.", services: &["WSearch"] },
    Family { key: "steam", title: "Steam", hint: "Steam le relance quand il installe ou met à jour un jeu.", services: &["Steam Client Service"] },
    Family { key: "telemetrie", title: "Télémétrie", hint: "Les données de diagnostic ne sont plus envoyées.", services: &["DiagTrack"] },
    Family { key: "mises-a-jour", title: "Windows Update et ses téléchargements", hint: "Aucune mise à jour, de sécurité comprise, n'est cherchée ni téléchargée.", services: &["wuauserv", "UsoSvc", "BITS", "DoSvc"] },
    Family { key: "xbox", title: "Xbox", hint: "Connexion Xbox, sauvegardes en ligne et parties multijoueurs indisponibles.", services: &["XblAuthManager", "XblGameSave", "XboxNetApiSvc"] },
];

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum State {
    /// Aucun de ces services n'existe sur ce PC.
    Absent,
    Running,
    /// Arrêtés par nous : l'interrupteur les relance.
    Stopped,
    /// À l'arrêt sans nous : il n'y a rien à arrêter ni à relancer.
    Idle,
}

/// Un service que Windows a relancé depuis (redémarrage, démarrage à la demande) n'est plus arrêté, quoi que dise le journal.
fn state_of(exists: bool, running: bool, recorded: bool) -> State {
    match (exists, running, recorded) {
        (false, ..) => State::Absent,
        (_, true, _) => State::Running,
        (_, _, true) => State::Stopped,
        _ => State::Idle,
    }
}

impl Family {
    fn journal(&self) -> Result<Journal, String> {
        Journal::open(&format!("acceleration-{}", self.key))
    }

    fn state(&self) -> State {
        let exists = self.services.iter().any(|s| svc::start_mode(s).is_some());
        let running = self.services.iter().any(|s| svc::is_running(s));
        state_of(exists, running, self.journal().is_ok_and(|j| j.exists()))
    }

    pub(crate) fn set(&self, stop: bool) -> Result<String, String> {
        if stop { self.stop() } else { self.restart() }
    }

    fn stop(&self) -> Result<String, String> {
        let journal = self.journal()?;
        let mut failed = vec![];
        for s in self.services.iter().filter(|s| svc::is_running(s)) {
            // écrit au journal AVANT l'arrêt : l'annulation relancera le service
            if let Err(e) = journal.record(&Entry::SvcRun { name: s.to_string() }) {
                failed.push(format!("{s} : {e}"));
            } else if !svc::stop(s) {
                failed.push(format!("{s} : ne s'est pas arrêté"));
            }
        }
        if failed.is_empty() { Ok("arrêté".into()) } else { Err(failed.join(" ; ")) }
    }

    fn restart(&self) -> Result<String, String> {
        restart_from(&self.journal()?)?;
        Ok("relancé".into())
    }
}

/// Relance les services notés ; un service désactivé entre-temps (par le Débloat) le reste.
fn restart_from(j: &Journal) -> Result<(), String> {
    let failed = j.replay(|e| match e {
        Entry::SvcRun { name } if svc::start_mode(name) == Some("disabled") => Ok(()),
        _ => oxyde_common::journal::restore_basic(e).unwrap_or(Ok(())),
    })?;
    if failed.is_empty() { Ok(()) } else { Err(failed.into_iter().map(|(_, why)| why).collect::<Vec<_>>().join(" ; ")) }
}

/// L'état de chaque famille, dans l'ordre de `FAMILIES`, tel que la dernière analyse l'a lu.
pub(crate) static STATES: Mutex<[State; FAMILIES.len()]> = Mutex::new([State::Absent; FAMILIES.len()]);

pub(crate) fn read_states() {
    *STATES.lock_safe() = std::array::from_fn(|i| FAMILIES[i].state());
}

fn program_data() -> PathBuf {
    PathBuf::from(env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()))
}

/// Celui du Débloat, du module, ou de l'ancien gestionnaire des tâches (pendant son retrait).
pub(crate) fn debloat_exe() -> Option<PathBuf> {
    [db_dir(), boost_dir(), tm_dir()].into_iter().map(|d| d.join(oxyde_common::contract::DEBLOAT_EXE)).find(|p| p.is_file())
}

/// Applique ou rétablit une action de `debloat.exe`.
pub(crate) fn run_item(id: &str, on: bool) -> Result<String, String> {
    let exe = debloat_exe().ok_or("debloat.exe introuvable : rouvrez la page du module")?;
    out(&exe.display().to_string(), &[if on { "--apply-items" } else { "--undo-items" }, id]).map_err(|e| {
        let told = ui::debloat_ui::explain_failures(&e);
        if told.is_empty() { e } else { told.join(" ; ") }
    })?;
    Ok(if on { "activé" } else { "rétabli" }.into())
}

fn group_applied(g: &str) -> bool {
    Journal::open(&format!("debloat-{g}")).is_ok_and(|j| j.exists()) || program_data().join("oxyde-debloat").join(format!("undo-{g}.txt")).is_file()
}

/// Rétablit les groupes de cette page, d'après leur journal.
pub(crate) fn undo_groups() -> Result<(), String> {
    for g in GROUPS.into_iter().filter(|g| group_applied(g)) {
        let exe = debloat_exe().ok_or("debloat.exe introuvable : rouvrez la page du module")?;
        out(&exe.display().to_string(), &[oxyde_common::contract::DEBLOAT_UNDO, g])?;
    }
    Ok(())
}

/// Annulation des réglages : tout ce qu'il a arrêté ou réglé revient, même ce que la page montre déjà comme relancé.
pub(crate) fn undo_all() -> Result<(), String> {
    let mut errs: Vec<String> = end_profile().err().into_iter().collect();
    errs.extend(FAMILIES.iter().filter_map(|f| f.restart().err()));
    errs.extend(undo_groups().err());
    if errs.is_empty() { Ok(()) } else { Err(errs.join(" ; ")) }
}

// ---------- anciens profils « Jeu » et « Travail » ----------

/// Marqueur du profil actif : première ligne `game` ou `work`.
fn profile_file() -> PathBuf {
    program_data().join(r"Oxyde\profile.txt")
}

/// Le profil et les services qu'une très ancienne version avait notés dans le marqueur (seulement ceux que nous connaissons).
fn parse_profile(text: &str) -> Option<(&'static str, Vec<String>)> {
    let mut lines = text.lines();
    let key = ["game", "work"].into_iter().find(|k| lines.clone().next().is_some_and(|l| l.trim() == *k))?;
    lines.next();
    let known = |s: &str| FAMILIES.iter().flat_map(|f| f.services).any(|a| a.eq_ignore_ascii_case(s));
    Some((key, lines.filter_map(|l| l.strip_prefix("svc|")).filter(|s| known(s)).map(str::to_string).collect()))
}

/// Les profils n'existent plus : celui qui était actif est annulé (ses services relancés). Sans profil, ne fait rien.
pub(crate) fn end_profile() -> Result<(), String> {
    let f = profile_file();
    let Some((key, legacy)) = fs::read_to_string(&f).ok().and_then(|t| parse_profile(&t)) else {
        return Ok(());
    };
    restart_from(&Journal::open(&format!("rtaskmgr-{key}"))?)?;
    if let Some(s) = legacy.iter().find(|s| !svc::start(s)) {
        return Err(format!("{s} : ne s'est pas lancé"));
    }
    fs::remove_file(&f).map_err(|e| e.to_string())
}

// ---------- cache mémoire ----------

/// Vide la liste « standby » de Windows (demande le privilège SeProfileSingleProcessPrivilege). Rien à rétablir.
pub(crate) fn purge_memory() -> Result<String, String> {
    use std::ffi::c_void;
    #[repr(C)]
    struct Luid { lo: u32, hi: i32 }
    #[repr(C)]
    struct Priv { n: u32, luid: Luid, attr: u32 }
    #[link(name = "advapi32")]
    unsafe extern "system" {
        fn OpenProcessToken(p: *mut c_void, access: u32, t: *mut *mut c_void) -> i32;
        fn LookupPrivilegeValueW(sys: *const u16, name: *const u16, l: *mut Luid) -> i32;
        fn AdjustTokenPrivileges(t: *mut c_void, all: i32, new: *const Priv, len: u32, old: *mut c_void, ret: *mut u32) -> i32;
    }
    #[link(name = "ntdll")]
    unsafe extern "system" {
        fn NtSetSystemInformation(class: u32, info: *mut c_void, len: u32) -> i32;
    }
    #[link(name = "kernel32")]
    unsafe extern "system" {
        fn GetCurrentProcess() -> *mut c_void;
        fn CloseHandle(h: *mut c_void) -> i32;
    }
    let name = wide("SeProfileSingleProcessPrivilege");
    // SAFETY: structures locales vivantes pendant les appels ; le jeton ouvert est refermé.
    unsafe {
        let mut tok = null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x28 /* ADJUST_PRIVILEGES | QUERY */, &mut tok) == 0 {
            return Err("accès au jeton refusé".into());
        }
        let mut luid = Luid { lo: 0, hi: 0 };
        let ok = LookupPrivilegeValueW(null(), name.as_ptr(), &mut luid) != 0;
        if ok {
            let p = Priv { n: 1, luid, attr: 2 /* SE_PRIVILEGE_ENABLED */ };
            AdjustTokenPrivileges(tok, 0, &p, 0, null_mut(), null_mut());
        }
        CloseHandle(tok);
        if !ok {
            return Err("privilège introuvable".into());
        }
        let mut cmd: u32 = 4; // MemoryPurgeStandbyList
        match NtSetSystemInformation(80 /* SystemMemoryListInformation */, &mut cmd as *mut u32 as *mut c_void, 4) {
            0 => Ok("cache mémoire vidé".into()),
            st => Err(format!("Windows a refusé (code {st:#x})")),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn profile_marker_and_legacy_lines() {
        let t = "game\nsvc|wuauserv\nrun|\"C:\\x.exe\"\nsvc|BITS\nsvc|NotOurs\n";
        assert_eq!(parse_profile(t).unwrap(), ("game", vec!["wuauserv".to_string(), "BITS".to_string()]));
        assert_eq!(parse_profile("work\n").unwrap(), ("work", vec![]));
        assert_eq!(parse_profile("junk\n"), None);
    }

    #[test]
    fn the_switch_tells_what_is_really_stopped() {
        assert_eq!(state_of(false, false, true), State::Absent);
        assert_eq!(state_of(true, true, true), State::Running, "relancé par Windows depuis : plus arrêté");
        assert_eq!(state_of(true, false, true), State::Stopped);
        assert_eq!(state_of(true, false, false), State::Idle);
    }

    #[test]
    fn each_service_has_one_switch_with_its_own_journal() {
        let mut services: Vec<&str> = FAMILIES.iter().flat_map(|f| f.services).copied().collect();
        let n = services.len();
        services.sort_unstable();
        services.dedup();
        assert_eq!(services.len(), n);
        let titles: Vec<&str> = FAMILIES.iter().map(|f| f.title).collect();
        assert_eq!(alphabetical(&titles), (0..titles.len()).collect::<Vec<_>>());
        for f in &FAMILIES {
            assert!(f.journal().is_ok() && !f.hint.is_empty(), "{}", f.key);
        }
    }

    #[test]
    fn moved_actions_are_told_from_the_debloat_ones() {
        assert!(owns("vbs:r:0") && owns("updaters:tasks") && owns("defender:all") && owns("background:r:1"));
        assert!(!owns("gaming:r:0") && !owns("base:s:DiagTrack") && !owns("widgets:r:0"));
    }
}
