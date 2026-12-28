//! Accélération Windows : profils « Jeu » et « Travail » (arrêt de services, rétablis ensuite), quatre groupes de `debloat.exe`
//! et vidage du cache mémoire. Aucun programme n'est fermé. Chaque service arrêté est d'abord écrit au journal ; les noms de
//! journaux sont ceux de l'ancienne page « Accélération », pour que ce qu'elle avait appliqué reste annulable.
use crate::*;
use oxyde_common::{journal::{Entry, Journal}, svc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Id {
    Game,
    Work,
    Updaters,
    Background,
    Defender,
    Vbs,
}

pub(crate) const ALL: [Id; 6] = [Id::Game, Id::Work, Id::Updaters, Id::Background, Id::Defender, Id::Vbs];

impl Id {
    fn key(self) -> &'static str {
        match self {
            Id::Game => "game",
            Id::Work => "work",
            Id::Updaters => "updaters",
            Id::Background => "background",
            Id::Defender => "defender",
            Id::Vbs => "vbs",
        }
    }
    pub(crate) fn title(self) -> &'static str {
        match self {
            Id::Game => "Profil « Jeu »",
            Id::Work => "Profil « Travail »",
            Id::Updaters => "Sans programmes de mise à jour tiers",
            Id::Background => "Moins de travail en arrière-plan",
            Id::Defender => "Exclusions Defender",
            Id::Vbs => "VBS et intégrité de la mémoire désactivées",
        }
    }
    pub(crate) fn hint(self) -> &'static str {
        match self {
            Id::Game => "Arrête Windows Update, les transferts, l'impression, la recherche et la télémétrie. Désactiver relance ces services.",
            Id::Work => "Arrête les services des lanceurs de jeux et de Xbox. Désactiver les relance.",
            Id::Updaters => "Adobe, Mozilla, Dropbox, OneDrive… ne se mettent plus à jour seuls. Les navigateurs, si.",
            Id::Background => "Les applications du Store ne tournent plus en arrière-plan ; plus de partage des mises à jour.",
            Id::Defender => "Réduit la sécurité : les caches de compilation et les bibliothèques de jeux ne sont plus analysés.",
            Id::Vbs => "Réduit la sécurité du noyau. Les jeux sont parfois plus rapides. Après un redémarrage.",
        }
    }
    /// La question posée avant d'activer un réglage qui réduit la sécurité.
    pub(crate) fn warning(self) -> Option<&'static str> {
        match self {
            Id::Defender => Some("Defender n'analysera plus les caches de compilation ni les bibliothèques de jeux (cargo, npm, pip, Steam, Epic…). Un fichier malveillant dans ces dossiers ne sera pas détecté à l'ouverture."),
            Id::Vbs => Some("La sécurité basée sur la virtualisation et l'intégrité de la mémoire seront désactivées au redémarrage : un pilote malveillant pourra plus facilement atteindre le noyau."),
            _ => None,
        }
    }
    fn group(self) -> Option<&'static str> {
        (!matches!(self, Id::Game | Id::Work)).then(|| self.key())
    }
}

fn program_data() -> PathBuf {
    PathBuf::from(env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()))
}

/// Celui du Débloat, du module, ou de l'ancien gestionnaire des tâches (pendant son retrait).
fn debloat_exe() -> Option<PathBuf> {
    [db_dir(), boost_dir(), tm_dir()].into_iter().map(|d| d.join(oxyde_common::contract::DEBLOAT_EXE)).find(|p| p.is_file())
}

fn journal_of(id: Id) -> Result<Journal, String> {
    Journal::open(&format!("rtaskmgr-{}", id.key()))
}

pub(crate) fn applied(id: Id) -> bool {
    match id.group() {
        Some(g) => Journal::open(&format!("debloat-{g}")).is_ok_and(|j| j.exists()) || program_data().join("oxyde-debloat").join(format!("undo-{g}.txt")).is_file(),
        None => active_profile() == Some(id),
    }
}

pub(crate) fn run(id: Id, on: bool) -> Result<String, String> {
    let done = if on { "activé" } else { "rétabli" };
    let Some(group) = id.group() else {
        return if on { profile_on(id) } else { profile_off() };
    };
    let exe = debloat_exe().ok_or("debloat.exe introuvable : réactivez le module")?;
    let verb = if on { oxyde_common::contract::DEBLOAT_APPLY } else { oxyde_common::contract::DEBLOAT_UNDO };
    out(&exe.display().to_string(), &[verb, group]).map(|_| done.to_string())
}

// ---------- profils ----------

const GAME_SVCS: &[&str] = &["wuauserv", "BITS", "DoSvc", "UsoSvc", "Spooler", "WSearch", "DiagTrack", "MapsBroker", "WerSvc"];
const WORK_SVCS: &[&str] = &["Steam Client Service", "XblAuthManager", "XblGameSave", "XboxNetApiSvc", "EABackgroundService", "EpicOnlineServices"];

/// Marqueur du profil actif : première ligne `game` ou `work`.
fn profile_file() -> PathBuf {
    program_data().join(r"Oxyde\profile.txt")
}

/// Le profil et les services qu'une ancienne version avait notés dans le marqueur (seulement ceux de nos listes).
fn parse_profile(text: &str) -> Option<(Id, Vec<String>)> {
    let mut lines = text.lines();
    let id = match lines.next()?.trim() {
        "game" => Id::Game,
        "work" => Id::Work,
        _ => return None,
    };
    let all = if id == Id::Game { GAME_SVCS } else { WORK_SVCS };
    let svcs = lines.filter_map(|l| l.strip_prefix("svc|")).filter(|s| all.iter().any(|a| a.eq_ignore_ascii_case(s))).map(str::to_string).collect();
    Some((id, svcs))
}

fn active_profile() -> Option<Id> {
    fs::read_to_string(profile_file()).ok().and_then(|t| parse_profile(&t)).map(|p| p.0)
}

fn profile_on(id: Id) -> Result<String, String> {
    if active_profile().is_some() {
        profile_off()?;
    }
    let journal = journal_of(id)?;
    let (mut stopped, mut failed) = (0, vec![]);
    for s in if id == Id::Game { GAME_SVCS } else { WORK_SVCS } {
        if !svc::is_running(s) {
            continue; // à l'arrêt : on n'y touche pas et on ne le note pas
        }
        // écrit au journal AVANT l'arrêt : l'annulation relancera le service
        if let Err(e) = journal.record(&Entry::SvcRun { name: s.to_string() }) {
            failed.push(format!("{s} : {e}"));
        } else if svc::stop(s) {
            stopped += 1;
        } else {
            failed.push(format!("{s} : ne s'est pas arrêté"));
        }
    }
    let f = profile_file();
    fs::create_dir_all(program_data().join("Oxyde")).and_then(|_| fs::write(&f, format!("{}\n", id.key()))).map_err(|e| e.to_string())?;
    let msg = format!("services arrêtés : {stopped} ; aucun programme fermé");
    if failed.is_empty() { Ok(msg) } else { Err(format!("{msg} ; {}", failed.join(" ; "))) }
}

/// Relance les services arrêtés par le profil actif ; sans profil, ne fait rien.
pub(crate) fn profile_off() -> Result<String, String> {
    let f = profile_file();
    let Some((id, legacy)) = fs::read_to_string(&f).ok().and_then(|t| parse_profile(&t)) else {
        return Ok("aucun profil n'était actif".into());
    };
    let failed = journal_of(id)?.replay(|e| oxyde_common::journal::restore_basic(e).unwrap_or(Ok(())))?;
    if let Some((e, why)) = failed.first() {
        return Err(format!("{e:?} : {why}"));
    }
    if let Some(s) = legacy.iter().find(|s| !svc::start(s)) {
        return Err(format!("{s} : ne s'est pas lancé"));
    }
    fs::remove_file(&f).map_err(|e| e.to_string())?;
    Ok("les services arrêtés sont relancés".into())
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
        assert_eq!(parse_profile(t).unwrap(), (Id::Game, vec!["wuauserv".to_string(), "BITS".to_string()]));
        assert_eq!(parse_profile("work\n").unwrap(), (Id::Work, vec![]));
        assert_eq!(parse_profile("junk\n"), None);
    }

    #[test]
    fn only_security_settings_ask_first_and_journals_are_valid() {
        for id in ALL {
            assert_eq!(id.warning().is_some(), matches!(id, Id::Defender | Id::Vbs));
            assert!(!id.title().is_empty() && !id.hint().is_empty());
        }
        assert!(journal_of(Id::Game).is_ok() && journal_of(Id::Work).is_ok());
    }
}
