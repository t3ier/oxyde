//! Page « Accélération » : profils « Jeu »/« Travail » (arrêt de services seulement, tout est rétabli) et groupes debloat
//! (mises à jour, exclusions Defender, tâches de fond, VBS). Les profils ne ferment JAMAIS les programmes de l'utilisateur.
//! Chaque changement est d'abord écrit au journal (`oxyde_common::journal`, Program Files\Oxyde\journal), puis annulé depuis lui.
//! Les actions longues tournent en arrière-plan ; le tick de la fenêtre récupère le résultat (`take_done`).
use oxyde_common::guard::LockExt;
use std::{fs, path::PathBuf, sync::Mutex};
use oxyde_common::{journal::{Entry, Journal}, reg, svc};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Game,
    Work,
    Updaters,
    Defender,
    Background,
    Vbs,
    /// Action ponctuelle : vide le cache mémoire (liste standby). Rien à rétablir.
    Memory,
}

pub const ALL: [Id; 7] = [Id::Game, Id::Work, Id::Updaters, Id::Defender, Id::Background, Id::Vbs, Id::Memory];

impl Id {
    pub fn key(self) -> &'static str {
        match self {
            Id::Game => "game",
            Id::Work => "work",
            Id::Updaters => "updaters",
            Id::Defender => "defender",
            Id::Background => "background",
            Id::Vbs => "vbs",
            Id::Memory => "memory",
        }
    }
    pub fn from_key(k: &str) -> Option<Id> {
        ALL.iter().copied().find(|i| i.key() == k)
    }
    pub fn title(self) -> &'static str {
        match self {
            Id::Game => "Profil « Jeu »",
            Id::Work => "Profil « Travail »",
            Id::Updaters => "Désactiver les programmes de mise à jour tiers",
            Id::Defender => "Exclusions Defender pour les compilations et les jeux (réduit la sécurité)",
            Id::Background => "Moins de travail en arrière-plan",
            Id::Vbs => "Désactiver VBS et l'intégrité de la mémoire (réduit la sécurité)",
            Id::Memory => "Vider le cache mémoire",
        }
    }
    pub fn desc(self) -> &'static str {
        match self {
            Id::Game => "Arrête Windows Update, BITS, l'optimisation de la distribution, l'impression, la recherche et la télémétrie (uniquement ce qui fonctionnait ; consigné dans le journal avant l'arrêt). Les programmes ne sont jamais fermés. « Désactiver » relance les services arrêtés.",
            Id::Work => "Arrête les services des lanceurs et de Xbox (uniquement ceux qui fonctionnaient ; consigné dans le journal avant l'arrêt). Les programmes ne sont pas fermés. « Désactiver » relance les services.",
            Id::Updaters => "Désactive les services et les tâches de mise à jour d'Adobe, Mozilla, Dropbox, CCleaner, Opera, Apple, Zoom et OneDrive. Mettez ces programmes à jour manuellement : tant qu'ils sont désactivés, ils ne se mettent pas à jour seuls. Les navigateurs continuent de se mettre à jour seuls.",
            Id::Defender => "Réduit la sécurité : Defender n'analyse plus les caches de cargo, rustup, npm, pip, NuGet, Gradle et les bibliothèques Steam/Epic, ni cargo.exe et rustc.exe. Les compilations et le chargement des jeux sont plus rapides, mais ces dossiers ne sont pas analysés. Si la protection contre les falsifications (Tamper Protection) est activée, l'annulation peut échouer : ce sera alors indiqué clairement.",
            Id::Background => "Les applications du Store ne s'exécutent plus en arrière-plan (fermées, elles n'envoient aucune notification), et Windows ne partage pas les mises à jour avec d'autres ordinateurs via votre connexion.",
            Id::Vbs => "Réduit la sécurité : désactive VBS et l'intégrité de la mémoire (HVCI) : les jeux sont parfois plus rapides, mais le noyau est moins bien protégé contre les pilotes malveillants (et Credential Guard est désactivé s'il l'était). Après un redémarrage. Sans effet et non annulable si VBS est verrouillé dans l'UEFI : ce sera alors indiqué clairement.",
            Id::Memory => "Libère la mémoire « en attente » (standby) que Windows garde en cache, quand il ne reste presque plus de mémoire libre (moins de 5 %) et que le cache dépasse 1 Go : les jeux saccadent moins. Sans risque : rien n'est fermé ni perdu, Windows remplit de nouveau le cache avec le temps (les programmes déjà ouverts peuvent seulement se rouvrir un peu moins vite la première fois). Activé, le nettoyage se fait tout seul, au plus une fois toutes les 2 minutes, tant que ce gestionnaire tourne (il reste dans la zone de notification).",
        }
    }
    fn debloat_group(self) -> Option<&'static str> {
        matches!(self, Id::Updaters | Id::Defender | Id::Background | Id::Vbs).then(|| self.key())
    }
}

/// Comment savoir si une fonction a un sens sur ce PC.
#[derive(Clone, Copy)]
pub enum Probe {
    Always,
    Service(&'static str),
    /// Le programme est installé si l'un de ces chemins existe (`%VAR%` développés).
    Installed(&'static [&'static str]),
}

/// Une fonction d'un profil ou d'un groupe : son nom, son effet, et de quoi savoir si elle s'applique ici.
#[derive(Clone, Copy)]
pub struct Fx {
    pub name: &'static str,
    pub what: &'static str,
    pub probe: Probe,
}

/// Où en est une fonction sur ce PC.
#[derive(Clone, PartialEq, Debug)]
pub enum Fit {
    /// À appliquer (ou appliquée par Oxyde si le profil est actif).
    Todo,
    /// Déjà dans l'état voulu sans Oxyde (un autre module, un autre outil, l'utilisateur).
    Already(&'static str),
    /// Rien à faire ici : le programme ou le service n'existe pas. La ligne n'est pas affichée.
    Absent,
}

fn expand(p: &str) -> std::path::PathBuf {
    let mut out = String::new();
    let mut rest = p;
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let Some(b) = rest[a + 1..].find('%') else { break };
        out.push_str(&std::env::var(&rest[a + 1..a + 1 + b]).unwrap_or_default());
        rest = &rest[a + b + 2..];
    }
    out.push_str(rest);
    out.into()
}

/// `active` : le profil (ou groupe) est appliqué par Oxyde en ce moment.
pub fn fit(fx: &Fx, active: bool) -> Fit {
    match fx.probe {
        Probe::Always => Fit::Todo,
        Probe::Installed(paths) => if paths.iter().any(|p| expand(p).exists()) { Fit::Todo } else { Fit::Absent },
        Probe::Service(name) => match svc::start_mode(name) {
            None => Fit::Absent,
            Some(_) if active => Fit::Todo,
            Some("disabled") => Fit::Already("Déjà désactivé"),
            Some(_) if !svc::is_running(name) => Fit::Already("Déjà arrêté"),
            Some(_) => Fit::Todo,
        },
    }
}

const fn fx(name: &'static str, what: &'static str, probe: Probe) -> Fx {
    Fx { name, what, probe }
}

/// Ce que fait chaque profil ou groupe, une fonction par ligne. La page les affiche sous la ligne du profil, dépliée à la demande.
pub fn functions(id: Id) -> Vec<Fx> {
    use Probe::*;
    const UPD: &str = "Services et tâches de mise à jour désactivés";
    match id {
        Id::Game => vec![
            fx("Windows Update", "Service arrêté (wuauserv)", Service("wuauserv")),
            fx("Transfert intelligent en arrière-plan", "Service arrêté (BITS)", Service("BITS")),
            fx("Optimisation de la distribution", "Service arrêté (DoSvc)", Service("DoSvc")),
            fx("Orchestrateur de mises à jour", "Service arrêté (UsoSvc)", Service("UsoSvc")),
            fx("Spouleur d'impression", "Service arrêté (Spooler)", Service("Spooler")),
            fx("Recherche Windows", "Service arrêté (WSearch)", Service("WSearch")),
            fx("Télémétrie", "Service arrêté (DiagTrack)", Service("DiagTrack")),
            fx("Cartes téléchargées", "Service arrêté (MapsBroker)", Service("MapsBroker")),
            fx("Rapport d'erreurs Windows", "Service arrêté (WerSvc)", Service("WerSvc")),
        ],
        Id::Work => vec![
            fx("Steam", "Service arrêté (Steam Client Service)", Service("Steam Client Service")),
            fx("Xbox : authentification", "Service arrêté (XblAuthManager)", Service("XblAuthManager")),
            fx("Xbox : sauvegardes de jeu", "Service arrêté (XblGameSave)", Service("XblGameSave")),
            fx("Xbox : réseau", "Service arrêté (XboxNetApiSvc)", Service("XboxNetApiSvc")),
            fx("EA", "Service arrêté (EABackgroundService)", Service("EABackgroundService")),
            fx("Epic Online Services", "Service arrêté (EpicOnlineServices)", Service("EpicOnlineServices")),
        ],
        Id::Updaters => vec![
            fx("Adobe", UPD, Installed(&["%ProgramFiles%\\Adobe", "%ProgramFiles(x86)%\\Adobe", "%ProgramFiles(x86)%\\Common Files\\Adobe"])),
            fx("Mozilla", UPD, Installed(&["%ProgramFiles%\\Mozilla Firefox", "%ProgramFiles(x86)%\\Mozilla Maintenance Service", "%ProgramFiles%\\Mozilla Maintenance Service"])),
            fx("Dropbox", UPD, Installed(&["%ProgramFiles(x86)%\\Dropbox", "%ProgramFiles%\\Dropbox", "%LOCALAPPDATA%\\Dropbox"])),
            fx("CCleaner", UPD, Installed(&["%ProgramFiles%\\CCleaner", "%ProgramFiles(x86)%\\CCleaner"])),
            fx("Opera", UPD, Installed(&["%LOCALAPPDATA%\\Programs\\Opera", "%ProgramFiles%\\Opera", "%ProgramFiles(x86)%\\Opera"])),
            fx("Apple", UPD, Installed(&["%ProgramFiles%\\Common Files\\Apple", "%ProgramFiles(x86)%\\Apple Software Update", "%ProgramFiles%\\iTunes"])),
            fx("Zoom", UPD, Installed(&["%APPDATA%\\Zoom", "%ProgramFiles%\\Zoom", "%ProgramFiles(x86)%\\Zoom"])),
            fx("OneDrive", UPD, Installed(&["%LOCALAPPDATA%\\Microsoft\\OneDrive\\OneDrive.exe", "%ProgramFiles%\\Microsoft OneDrive"])),
        ],
        Id::Defender => vec![
            fx("Caches de cargo et rustup", "Exclus de l'analyse de Defender", Installed(&["%USERPROFILE%\\.cargo", "%USERPROFILE%\\.rustup"])),
            fx("Caches de npm, pip, NuGet et Gradle", "Exclus de l'analyse de Defender", Installed(&["%APPDATA%\\npm", "%APPDATA%\\npm-cache", "%LOCALAPPDATA%\\npm-cache", "%LOCALAPPDATA%\\pip", "%USERPROFILE%\\.nuget", "%USERPROFILE%\\.gradle"])),
            fx("Bibliothèques Steam et Epic", "Exclues de l'analyse de Defender", Installed(&["%ProgramFiles(x86)%\\Steam", "%ProgramFiles%\\Steam", "%ProgramFiles%\\Epic Games", "%ProgramFiles(x86)%\\Epic Games"])),
            fx("cargo.exe et rustc.exe", "Processus exclus de l'analyse de Defender", Installed(&["%USERPROFILE%\\.cargo\\bin\\cargo.exe"])),
        ],
        Id::Background => vec![
            fx("Applications du Store", "N'ont plus le droit de s'exécuter en arrière-plan", Always),
            fx("Partage des mises à jour", "Plus de partage avec d'autres ordinateurs", Always),
        ],
        Id::Memory => vec![fx("Cache mémoire (standby)", "Vidé automatiquement quand la mémoire libre manque", Always)],
        Id::Vbs => vec![
            fx("Sécurité basée sur la virtualisation (VBS)", "Désactivée au prochain redémarrage", Always),
            fx("Intégrité de la mémoire (HVCI)", "Désactivée au prochain redémarrage", Always),
            fx("Credential Guard", "Désactivé s'il était activé", Always),
        ],
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    On,
    Off,
    Busy,
    Unavailable(String), // raison du refus
}

static BUSY: Mutex<Vec<Id>> = Mutex::new(vec![]);
static DONE: Mutex<Vec<String>> = Mutex::new(vec![]);

pub fn take_done() -> Vec<String> {
    let done = std::mem::take(&mut *DONE.lock_safe());
    if !done.is_empty() {
        invalidate();
    }
    done
}

/// L'état d'une ligne de la page : lu sur le disque, dans le registre et auprès du gestionnaire de services. La page se reconstruit
/// à chaque tick, à chaque clic et à chaque frappe : on garde la lecture quelques secondes, jusqu'à la prochaine action.
const CACHE_TTL: std::time::Duration = std::time::Duration::from_secs(5);
type Row = (State, Vec<(Fx, Fit)>);
static CACHE: Mutex<Vec<(Id, bool, std::time::Instant, Row)>> = Mutex::new(vec![]);

fn invalidate() {
    CACHE.lock_safe().clear();
}

/// L'état du profil et ses fonctions qui ont un sens sur ce PC (celles que quelqu'un d'autre a déjà faites comprises).
pub fn row(id: Id, is_admin: bool) -> Row {
    let busy = BUSY.lock_safe().contains(&id);
    // en cours de travail le cache est vidé : on ne relit pas les fonctions à chaque tick, on garde les dernières connues
    if let Some((.., r)) = CACHE.lock_safe().iter().find(|(i, a, at, _)| *i == id && *a == is_admin && (busy || at.elapsed() < CACHE_TTL)) {
        return if busy { (State::Busy, r.1.clone()) } else { r.clone() };
    }
    let st = state(id, is_admin);
    let active = st == State::On;
    let fxs = functions(id).into_iter().map(|f| (f, fit(&f, active))).filter(|(_, fit)| *fit != Fit::Absent).collect();
    let r = (st, fxs);
    if busy {
        return r;
    }
    let mut c = CACHE.lock_safe();
    c.retain(|(i, a, ..)| !(*i == id && *a == is_admin));
    c.push((id, is_admin, std::time::Instant::now(), r.clone()));
    r
}

fn program_files() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into()))
}

fn program_data() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()))
}

/// debloat.exe : plugin installé ou copie à côté du gestionnaire (posée par l'installateur).
fn debloat_exe() -> Option<PathBuf> {
    let near = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join(oxyde_common::contract::DEBLOAT_EXE)));
    [Some(program_files().join(r"debloat\debloat.exe")), near].into_iter().flatten().find(|p| p.is_file())
}

/// Groupe appliqué : son journal existe (ou le fichier d'annulation d'une ancienne version dans ProgramData).
fn debloat_applied(group: &str) -> bool {
    Journal::open(&format!("debloat-{group}")).is_ok_and(|j| j.exists()) || program_data().join("oxyde-debloat").join(format!("undo-{group}.txt")).is_file()
}

pub fn state(id: Id, is_admin: bool) -> State {
    if BUSY.lock_safe().contains(&id) {
        return State::Busy;
    }
    if !is_admin {
        return State::Unavailable("administrateur requis".into());
    }
    let on = |b: bool| if b { State::On } else { State::Off };
    match id {
        Id::Game | Id::Work => on(active_profile() == Some(id)),
        Id::Memory => on(auto_purge_enabled()),
        _ => match (id.debloat_group(), debloat_exe()) {
            (Some(g), Some(_)) => on(debloat_applied(g)),
            _ => State::Unavailable("debloat.exe introuvable (réinstallez le gestionnaire des tâches)".into()),
        },
    }
}

/// Lance l'activation/désactivation en arrière-plan. Err : refus immédiat (texte de l'info-bulle).
pub fn start(id: Id, on: bool) -> Result<(), String> {
    match state(id, true) {
        State::Busy => return Err("déjà en cours".into()),
        State::Unavailable(why) => return Err(why),
        _ => {}
    }
    BUSY.lock_safe().push(id);
    let _ = oxyde_common::guard::spawn("rtaskmgr", "boost#1", move || {
        let r = run(id, on);
        invalidate();
        BUSY.lock_safe().retain(|&x| x != id);
        let head = id.title();
        DONE.lock_safe().push(match r {
            Ok(msg) => format!("{head} : {msg}"),
            Err(e) => format!("{head} : erreur — {e}"),
        });
    });
    Ok(())
}

fn run(id: Id, on: bool) -> Result<String, String> {
    match id {
        Id::Game | Id::Work if on => profile_on(id),
        Id::Game | Id::Work => profile_off(),
        Id::Memory if on => {
            fs::create_dir_all(crate::store::dir()).and_then(|_| fs::write(auto_purge_flag(), "")).map_err(|e| e.to_string())?;
            purge_standby().map(|m| format!("automatique activé ; {m}"))
        }
        Id::Memory => {
            let _ = fs::remove_file(auto_purge_flag());
            Ok("automatique désactivé".into())
        }
        _ => {
            let exe = debloat_exe().ok_or(oxyde_common::contract::DEBLOAT_EXE)?;
            let g = id.debloat_group().unwrap();
            let o = oxyde_common::exec::command(&exe.to_string_lossy()).args([if on { oxyde_common::contract::DEBLOAT_APPLY } else { oxyde_common::contract::DEBLOAT_UNDO }, g]).output().map_err(|e| e.to_string())?;
            if o.status.success() {
                Ok(if on { "activé" } else { "rétabli" }.into())
            } else {
                let err = String::from_utf8_lossy(&o.stderr);
                Err(err.lines().last().unwrap_or("debloat").to_string())
            }
        }
    }
}

fn auto_purge_flag() -> PathBuf {
    crate::store::dir().join("auto-purge.flag")
}

pub fn auto_purge_enabled() -> bool {
    auto_purge_flag().is_file()
}

/// Presque plus de mémoire libre alors que le cache standby est gros : ce que le diagnostic signale et ce que le nettoyage automatique traite.
pub fn memory_starved(total: u64, free: u64, standby: u64) -> bool {
    total > 0 && free < total / 20 && standby > 1 << 30
}

static LAST_AUTO: Mutex<Option<std::time::Instant>> = Mutex::new(None);

/// À chaque mesure : vide le cache standby si le réglage est actif et que la mémoire manque (au plus toutes les 2 minutes).
pub fn auto_purge_tick(total: u64, free: u64, standby: u64) {
    if !memory_starved(total, free, standby) || !auto_purge_enabled() {
        return;
    }
    let mut last = LAST_AUTO.lock_safe();
    if last.is_some_and(|t| t.elapsed() < std::time::Duration::from_secs(120)) {
        return;
    }
    *last = Some(std::time::Instant::now());
    let _ = oxyde_common::guard::spawn("rtaskmgr", "auto-purge", || {
        let _ = purge_standby();
    });
}

/// Vide la liste « standby » (NtSetSystemInformation, MemoryPurgeStandbyList) : demande le privilège SeProfileSingleProcessPrivilege.
fn purge_standby() -> Result<String, String> {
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
    unsafe {
        let mut tok = std::ptr::null_mut();
        if OpenProcessToken(GetCurrentProcess(), 0x28 /* ADJUST_PRIVILEGES | QUERY */, &mut tok) == 0 {
            return Err("accès au jeton refusé".into());
        }
        let name: Vec<u16> = "SeProfileSingleProcessPrivilege".encode_utf16().chain([0]).collect();
        let mut luid = Luid { lo: 0, hi: 0 };
        let ok = LookupPrivilegeValueW(std::ptr::null(), name.as_ptr(), &mut luid) != 0;
        if ok {
            let p = Priv { n: 1, luid, attr: 2 /* SE_PRIVILEGE_ENABLED */ };
            AdjustTokenPrivileges(tok, 0, &p, 0, std::ptr::null_mut(), std::ptr::null_mut());
        }
        CloseHandle(tok);
        if !ok {
            return Err("privilège introuvable".into());
        }
        let mut cmd: u32 = 4; // MemoryPurgeStandbyList
        let st = NtSetSystemInformation(80 /* SystemMemoryListInformation */, &mut cmd as *mut u32 as *mut c_void, 4);
        if st == 0 { Ok("cache mémoire vidé".into()) } else { Err(format!("Windows a refusé (code {st:#x}) : lancez le gestionnaire en administrateur")) }
    }
}

/// Rétablit tout ce qui a été activé (désinstallation du gestionnaire). Synchrone ; renvoie la liste des erreurs.
pub fn undo_all() -> Vec<String> {
    let mut errs = vec![];
    for id in ALL {
        let applied = match id {
            Id::Game | Id::Work => active_profile() == Some(id) || journal_of(id).is_ok_and(|j| j.exists()),
            _ => id.debloat_group().is_some_and(debloat_applied),
        };
        // les deux profils partagent un marqueur : un seul arrêt suffit
        if applied && let Err(e) = run(id, false) {
            errs.push(format!("{}: {e}", id.title()));
        }
    }
    // l'ancien blocage « shell » (versions précédentes) ne doit pas rester : sans lui, le menu Démarrer de Windows ne se lance pas
    if let Err(e) = legacy_shell_undo() {
        errs.push(format!("shell: {e}"));
    }
    errs
}

// ---------- profils ----------

const GAME_SVCS: &[&str] = &["wuauserv", "BITS", "DoSvc", "UsoSvc", "Spooler", "WSearch", "DiagTrack", "MapsBroker", "WerSvc"];
const WORK_SVCS: &[&str] = &["Steam Client Service", "XblAuthManager", "XblGameSave", "XboxNetApiSvc", "EABackgroundService", "EpicOnlineServices"];

/// Marqueur de profil : première ligne game/work (état du profil actif).
/// Rien n'y est exécuté : les lignes de service d'une ancienne version (`svc|`, `run|`) ne servent qu'à l'annulation, `run|` est ignoré.
fn profile_file() -> PathBuf {
    program_data().join(r"Oxyde\profile.txt")
}

fn journal_of(id: Id) -> Result<Journal, String> {
    Journal::open(&format!("rtaskmgr-{}", id.key()))
}

/// Profil et services arrêtés par l'ancienne version (seulement ceux de nos listes).
pub fn parse_profile(text: &str) -> Option<(Id, Vec<String>)> {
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
    let list = if id == Id::Game { GAME_SVCS } else { WORK_SVCS };
    let journal = journal_of(id)?;
    let (mut stopped, mut failed) = (0, vec![]);
    for s in list {
        if !svc::is_running(s) {
            continue; // à l'arrêt : on n'y touche pas et on ne le note pas
        }
        // écriture au journal AVANT l'arrêt : l'annulation relancera le service
        if let Err(e) = journal.record(&Entry::SvcRun { name: s.to_string() }) {
            failed.push(format!("{s}: {e}"));
            continue;
        }
        if svc::stop(s) {
            stopped += 1;
        } else {
            failed.push(format!("{s} : ne s'est pas arrêté"));
        }
    }
    let f = profile_file();
    fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&f, format!("{}\n", id.key()))).map_err(|e| e.to_string())?;
    let msg = format!("services arrêtés : {stopped} ; aucun programme fermé");
    if failed.is_empty() { Ok(msg) } else { Err(format!("{msg}; {}", failed.join("; "))) }
}

fn profile_off() -> Result<String, String> {
    let f = profile_file();
    let Some((id, legacy)) = fs::read_to_string(&f).ok().and_then(|t| parse_profile(&t)) else {
        return Ok("aucun profil n'était actif".into());
    };
    let journal = journal_of(id)?;
    let failed = journal.replay(|e| oxyde_common::journal::restore_basic(e).unwrap_or(Ok(())))?;
    // services arrêtés par l'ancienne version (sans journal)
    let legacy_failed: Vec<&String> = legacy.iter().filter(|s| !svc::start(s)).collect();
    if let Some((e, why)) = failed.first() {
        return Err(format!("{e:?} : {why}"));
    }
    if let Some(s) = legacy_failed.first() {
        return Err(format!("{s} : ne s'est pas lancé"));
    }
    fs::remove_file(&f).map_err(|e| e.to_string())?;
    Ok("les services arrêtés sont relancés".into())
}

// ---------- ancien blocage « shell » (retiré ; seule l'annulation est conservée) ----------

const SHELL_EXES: [&str; 4] = ["StartMenuExperienceHost.exe", "Widgets.exe", "WidgetService.exe", "PhoneExperienceHost.exe"];
const IFEO: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options";

fn debugger(exe: &str) -> Option<String> {
    reg::get_text(&format!(r"{IFEO}\{exe}"), "Debugger")
}

/// Un Debugger posé par l'ancienne option : il pointe vers systray.exe (ne fait rien).
fn ours(v: &str) -> bool {
    v.to_lowercase().ends_with(r"\system32\systray.exe")
}

/// Retire les valeurs `Debugger` écrites par l'ancienne option (journal `rtaskmgr-shell`, puis valeurs sans journal).
/// Seules nos valeurs sont retirées : un autre Debugger n'est pas touché. Sans effet si rien n'a été posé.
fn legacy_shell_undo() -> Result<(), String> {
    if let Ok(journal) = Journal::open("rtaskmgr-shell") {
        let failed = journal.replay(|e| {
            let Entry::Reg { key, name, .. } = e else { return Ok(()) };
            match reg::get_text(key, name) {
                Some(d) if ours(&d) => if reg::delete_value(key, name) { Ok(()) } else { Err(format!("{key} : la valeur n'a pas été supprimée")) },
                _ => Ok(()),
            }
        })?;
        if let Some((_, why)) = failed.first() {
            return Err(why.clone());
        }
    }
    for exe in SHELL_EXES {
        if debugger(exe).is_some_and(|d| ours(&d)) && !reg::delete_value(&format!(r"{IFEO}\{exe}"), "Debugger") {
            return Err(format!("{exe} : la valeur n'a pas été supprimée"));
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn memory_is_starved_only_when_free_is_low_and_cache_is_big() {
        let go = 1u64 << 30;
        assert!(memory_starved(16 * go, go / 2, 17 * go));
        assert!(!memory_starved(16 * go, 4 * go, 17 * go));
        assert!(!memory_starved(16 * go, go / 2, go / 2));
        assert!(!memory_starved(0, 0, 2 * go));
    }

    #[test]
    fn profile_marker_and_legacy_lines() {
        let t = "game\nsvc|wuauserv\nrun|\"C:\\Users\\a\\OneDrive.exe\" /background\nsvc|BITS\nsvc|NotOurs\n";
        let (id, svcs) = parse_profile(t).unwrap();
        assert_eq!(id, Id::Game);
        assert_eq!(svcs, ["wuauserv", "BITS"], "run| lines are never executed, foreign services are ignored");
        assert_eq!(parse_profile("work\n").unwrap(), (Id::Work, vec![]));
        assert_eq!(parse_profile("junk\n"), None);
        assert_eq!(parse_profile(""), None);
    }

    #[test]
    fn every_profile_lists_its_functions() {
        assert!(ALL.iter().all(|&i| !functions(i).is_empty()));
        assert_eq!(expand("%X_NOT_SET%\\a"), std::path::PathBuf::from("\\a"));
        assert_eq!(functions(Id::Game).len(), GAME_SVCS.len());
        assert_eq!(functions(Id::Work).len(), WORK_SVCS.len());
    }

    #[test]
    fn keys_round_trip() {
        for id in ALL {
            assert_eq!(Id::from_key(id.key()), Some(id));
            assert!(!id.title().is_empty() && !id.desc().is_empty());
        }
        assert!(ours(r"C:\WINDOWS\System32\systray.exe") && !ours("cmd.exe /c exit"));
        // the profile journals have valid names
        for id in [Id::Game, Id::Work] {
            assert!(journal_of(id).is_ok());
        }
    }

    #[test]
    fn needs_admin_without_it() {
        assert!(matches!(state(Id::Game, false), State::Unavailable(_)));
    }
}
