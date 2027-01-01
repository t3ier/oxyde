//! acceleration, debloat, capture and cleanup: small stand-alone tools, one exe each in its own Program Files folder.
use crate::*;

pub(crate) fn db_dir() -> PathBuf {
    program_files().join("debloat")
}

pub(crate) fn boost_dir() -> PathBuf {
    program_files().join("acceleration")
}

/// Rien n'est appliqué à l'activation : la page du module propose les réglages, portés en partie par `debloat.exe`.
pub(crate) fn boost_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers"]);
    soft("l'ancien profil « Jeu » ou « Travail » n'a pas été annulé", boost::end_profile());
    tool_install(oxyde_common::contract::DEBLOAT_EXE, &boost_dir(), None)
}

pub(crate) fn boost_uninstall() -> Result<(), String> {
    progress::plan(&["Annulation des réglages", "Suppression des fichiers"]);
    progress::step("Annulation des réglages");
    boost::undo_all()?;
    progress::step("Suppression des fichiers");
    tool_remove(oxyde_common::contract::DEBLOAT_EXE, &boost_dir(), None)
}

/// Les processus à arrêter pour remplacer ou retirer `target` : ceux qui exécutent ce fichier, et ceux du même nom dont le chemin est
/// illisible (session d'un autre compte). Un programme étranger du même nom (« capture.exe ») n'est pas touché.
fn running_copies(list: &[(u32, String)], target: &Path, path_of: impl Fn(u32) -> Option<String>) -> Vec<u32> {
    let name = target.file_name().unwrap_or_default().to_string_lossy();
    list.iter().filter(|(pid, n)| n.eq_ignore_ascii_case(&name) && path_of(*pid).is_none_or(|p| p.eq_ignore_ascii_case(&target.to_string_lossy()))).map(|(pid, _)| *pid).collect()
}

fn copies_of(target: &Path) -> Vec<u32> {
    running_copies(&oxyde_common::proc::list(), target, oxyde_common::proc::image_path)
}

pub(crate) fn stop_program(target: &Path) {
    for pid in copies_of(target) {
        let _ = run("taskkill", &["/f", "/pid", &pid.to_string()]);
    }
}

/// Le programme tourne-t-il encore une demi-seconde après être apparu (5 s au plus pour apparaître) ?
fn stays_up(target: &Path) -> bool {
    let wait = |ms| thread::sleep(std::time::Duration::from_millis(ms));
    for _ in 0..50 {
        if !copies_of(target).is_empty() {
            wait(500);
            return !copies_of(target).is_empty();
        }
        wait(100);
    }
    false
}

/// Lance en arrière-plan un programme résident et vérifie qu'il tourne ; sinon par sa tâche d'ouverture de session.
fn start_resident(task: &str, target: &Path) -> Result<(), String> {
    if oxyde_common::launch::command_line(&background_line(target)) && stays_up(target) {
        return Ok(());
    }
    run("schtasks", &["/run", "/tn", task])?;
    if stays_up(target) { Ok(()) } else { Err(format!("{} ne reste pas en marche", target.display())) }
}

const RUN_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Run";

/// Démarrage avec Windows, sans rien ouvrir : tâche planifiée, sinon la clé Run.
fn start_at_logon(task: &str, target: &Path, echec: &str) {
    if logon_task(task, target, oxyde_common::contract::BACKGROUND) {
        // une ancienne valeur Run, sans argument, ouvrirait la sélection de zone à chaque ouverture de session
        let _ = run("reg", &["delete", RUN_KEY, "/v", task, "/f"]);
    } else {
        soft(echec, run("reg", &["add", RUN_KEY, "/v", task, "/t", "REG_SZ", "/d", &background_line(target), "/f"]));
    }
}

/// Copies `exe` out of the payload into `dir` (an update: the running copy is killed first) and adds the Start Menu shortcut `lnk`.
pub(crate) fn tool_install(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    with_payload(&[exe], |d| {
        ask_to_close(exe);
        let dst = dir.join(exe);
        stop_program(&dst);
        fs::create_dir_all(dir).map_err(|e| e.to_string())?;
        put(&d.join(exe), &dst)?;
        if let Some(n) = lnk {
            soft(&format!("le raccourci « {n} » du menu Démarrer n'a pas été créé : la recherche ne le trouvera pas"), shortcut(n, &dst));
        }
        Ok(())
    })
}

/// Err : le programme est encore là (fichier tenu), donc toujours « installé » ; on peut recommencer.
pub(crate) fn tool_remove(exe: &str, dir: &Path, lnk: Option<&str>) -> Result<(), String> {
    if let Some(n) = lnk {
        let _ = fs::remove_file(start_lnk(n));
        remove_old_shortcuts(n, exe);
    }
    stop_program(&dir.join(exe));
    remove_dir(dir)
}

/// The pseudo-module of the journal: Oxyde itself (removal).
pub(crate) const SELF_ROW: usize = PLUGINS.len();

/// Name of a journal row: a module, or Oxyde itself.
pub(crate) fn row_name(i: usize) -> &'static str {
    match i {
        SELF_ROW => "Oxyde",
        i => PLUGINS[i].label,
    }
}

/// Comme pour l'accélération, rien n'est appliqué : la page du module propose les actions une à une.
pub(crate) fn db_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers"]);
    tool_install(oxyde_common::contract::DEBLOAT_EXE, &db_dir(), None)
}

/// Un module est toujours disponible : son programme est copié à la première ouverture de sa page.
pub(crate) fn prepare(name: &str) {
    if let Some(p) = PLUGINS.iter().find(|p| p.name == name && p.module)
        && !(p.installed)()
        && let Some((install, _)) = p.actions
    {
        soft("le programme du module n'a pas pu être copié", install());
        refresh();
    }
}

/// Removing debloat (and "Tout annuler") puts back every group that is applied, not only the base one ; the groups shown by
/// Accélération stay when that module is installed (it puts them back itself). On failure the exe and the undo files stay, so
/// it can be repeated.
pub(crate) fn db_uninstall() -> Result<(), String> {
    progress::plan(&["Lecture des groupes appliqués", "Annulation des groupes (anciennes valeurs)", "Suppression des fichiers"]);
    let exe = db_dir().join(oxyde_common::contract::DEBLOAT_EXE);
    if exe.is_file() {
        progress::step("Lecture des groupes appliqués");
        match db_groups() {
            Ok(groups) => {
                progress::step("Annulation des groupes (anciennes valeurs)");
                let boost_on = boost_dir().join(oxyde_common::contract::DEBLOAT_EXE).is_file();
                let errs: Vec<String> = groups.iter().filter(|g| g.on && !(boost_on && boost::owns(&g.name))).filter_map(|g| db_undo(&g.name).err()).collect();
                if !errs.is_empty() {
                    return Err(errs.join("; "));
                }
            }
            Err(_) => {
                out(&exe.display().to_string(), &[oxyde_common::contract::DEBLOAT_UNDO])?; // the list is unreadable: at least the base group
            }
        }
    }
    progress::step("Suppression des fichiers");
    tool_remove(oxyde_common::contract::DEBLOAT_EXE, &db_dir(), None)
}

// ---------- capture: the screenshot tool, resident in the notification area (the tray icon is its only trace) ----------

pub(crate) fn cap_dir() -> PathBuf {
    program_files().join("capture")
}

const SNIP_KEY: &str = r"HKCU\Control Panel\Keyboard";
const SNIP_VALUE: &str = "PrintScreenKeyForSnippingEnabled";

/// Le choix de l'utilisateur pour Impr. écran, noté avant que Snap le remplace.
fn save_snip() -> Result<(), String> {
    use oxyde_common::{journal::{Entry, Journal}, reg};
    let old = reg::get_dword(&reg::user_path(SNIP_KEY), SNIP_VALUE).map(|d| ("REG_DWORD".to_string(), d.to_string()));
    Journal::open("capture")?.record(&Entry::Reg { key: SNIP_KEY.into(), name: SNIP_VALUE.into(), old })
}

fn restore_snip() -> Result<(), String> {
    use oxyde_common::journal::{Journal, restore_basic};
    let j = Journal::open("capture")?;
    if !j.exists() {
        let _ = run("reg", &["delete", SNIP_KEY, "/v", SNIP_VALUE, "/f"]); // installé avant cette sauvegarde : absent = le défaut de Windows
        return Ok(());
    }
    let failed = j.replay(|e| restore_basic(e).unwrap_or(Ok(())))?;
    if failed.is_empty() { Ok(()) } else { Err(failed.into_iter().map(|(_, why)| why).collect::<Vec<_>>().join(" ; ")) }
}

pub(crate) fn cap_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie de capture.exe et raccourci du menu Démarrer", "Démarrage avec Windows", "Impression écran réservée à Oxyde", "Démarrage de la capture"]);
    progress::step("Copie de capture.exe et raccourci du menu Démarrer");
    let first = !cap_dir().join(oxyde_common::contract::CAPTURE_EXE).is_file();
    tool_install(oxyde_common::contract::CAPTURE_EXE, &cap_dir(), Some("Snap"))?;
    let dst = cap_dir().join(oxyde_common::contract::CAPTURE_EXE);
    progress::step("Démarrage avec Windows");
    start_at_logon("oxyde-capture", &dst, "démarrage automatique de Snap");
    // Windows would open its own snipping bar on Print Screen: it is Oxyde's now (the program also swallows the key itself)
    progress::step("Impression écran réservée à Oxyde");
    let saved = if first { save_snip() } else { Ok(()) }; // à la mise à jour, la valeur lue serait la nôtre
    soft("la touche Impr. écran reste associée à l'outil de Windows dans ses réglages", saved.and_then(|_| run("reg", &["add", SNIP_KEY, "/v", SNIP_VALUE, "/t", "REG_DWORD", "/d", "0", "/f"])));
    progress::step("Démarrage de la capture");
    soft("Snap n'a pas démarré : ouvrez-le depuis le menu Démarrer", start_resident("oxyde-capture", &dst));
    Ok(())
}

pub(crate) fn cap_uninstall() -> Result<(), String> {
    progress::plan(&["Arrêt et suppression des fichiers", "Rétablissement de l'Impression écran de Windows"]);
    progress::step("Arrêt et suppression des fichiers");
    let _ = run("schtasks", &["/delete", "/tn", "oxyde-capture", "/f"]);
    let _ = run("reg", &["delete", RUN_KEY, "/v", "oxyde-capture", "/f"]);
    let removed = tool_remove(oxyde_common::contract::CAPTURE_EXE, &cap_dir(), Some("Snap"));
    progress::step("Rétablissement de l'Impression écran de Windows");
    // l'exe encore là : Snap reste installé, la sauvegarde sert au prochain essai
    if !cap_dir().join(oxyde_common::contract::CAPTURE_EXE).is_file() {
        soft("le réglage de Windows pour Impr. écran n'a pas été rétabli", restore_snip());
    }
    removed
}

// ---------- applications à fenêtre (documents techniques, diagrammes) : les fichiers de l'utilisateur restent au retrait ----------

/// Une application et le type de fichier qu'elle ouvre d'un double-clic.
struct Fichiers {
    exe: &'static str,
    nom: &'static str,
    classe: &'static str,
    extension: &'static str,
}

const DOCUMENTS: Fichiers = Fichiers { exe: oxyde_common::contract::DOCUMENTS_EXE, nom: "DocForge", classe: "Oxyde.Document", extension: ".oxydoc" };
const DIAGRAMMES: Fichiers = Fichiers { exe: oxyde_common::contract::DIAGRAMS_EXE, nom: "Blueprint", classe: "Oxyde.Diagramme", extension: ".oxydiag" };

fn app_install(a: &Fichiers, dir: &Path) -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie du programme et raccourci du menu Démarrer", "Ouverture des fichiers"]);
    progress::step("Copie du programme et raccourci du menu Démarrer");
    tool_install(a.exe, dir, Some(a.nom))?;
    progress::step("Ouverture des fichiers");
    let command = format!("\"{}\" \"%1\"", dir.join(a.exe).display());
    let shell = format!(r"HKCU\Software\Classes\{}\shell\open\command", a.classe);
    let ext = format!(r"HKCU\Software\Classes\{}", a.extension);
    let echec = format!("les fichiers {} ne s'ouvrent pas d'un double-clic", a.extension);
    soft(&echec, run("reg", &["add", &shell, "/ve", "/t", "REG_SZ", "/d", &command, "/f"]));
    soft(&echec, run("reg", &["add", &ext, "/ve", "/t", "REG_SZ", "/d", a.classe, "/f"]));
    Ok(())
}

fn app_uninstall(a: &Fichiers, dir: &Path) -> Result<(), String> {
    progress::plan(&["Arrêt et suppression des fichiers"]);
    progress::step("Arrêt et suppression des fichiers");
    let removed = tool_remove(a.exe, dir, Some(a.nom));
    for key in [a.classe, a.extension] {
        let _ = run("reg", &["delete", &format!(r"HKCU\Software\Classes\{key}"), "/f"]);
    }
    removed
}

pub(crate) fn documents_dir() -> PathBuf {
    program_files().join("documents-techniques")
}

pub(crate) fn documents_install() -> Result<(), String> {
    app_install(&DOCUMENTS, &documents_dir())
}

pub(crate) fn documents_uninstall() -> Result<(), String> {
    app_uninstall(&DOCUMENTS, &documents_dir())
}

pub(crate) fn diagrammes_dir() -> PathBuf {
    program_files().join("diagrammes")
}

pub(crate) fn diagrammes_install() -> Result<(), String> {
    app_install(&DIAGRAMMES, &diagrammes_dir())
}

pub(crate) fn diagrammes_uninstall() -> Result<(), String> {
    app_uninstall(&DIAGRAMMES, &diagrammes_dir())
}

// ---------- projets: the project folders, resident in the notification area; the user's data stays when it is removed ----------

pub(crate) fn pj_dir() -> PathBuf {
    program_files().join("projets")
}

pub(crate) fn pj_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie de projets.exe et raccourci du menu Démarrer", "Démarrage avec Windows", "Démarrage en arrière-plan"]);
    progress::step("Copie de projets.exe et raccourci du menu Démarrer");
    tool_install(oxyde_common::contract::PROJECTS_EXE, &pj_dir(), Some("Pilot"))?;
    let dst = pj_dir().join(oxyde_common::contract::PROJECTS_EXE);
    progress::step("Démarrage avec Windows");
    start_at_logon("oxyde-projets", &dst, "démarrage automatique de Pilot");
    progress::step("Démarrage en arrière-plan");
    soft("Pilot n'a pas démarré : ouvrez-le depuis le menu Démarrer", start_resident("oxyde-projets", &dst));
    Ok(())
}

pub(crate) fn pj_uninstall() -> Result<(), String> {
    progress::plan(&["Arrêt et suppression des fichiers"]);
    progress::step("Arrêt et suppression des fichiers");
    let _ = run("schtasks", &["/delete", "/tn", "oxyde-projets", "/f"]);
    let _ = run("reg", &["delete", RUN_KEY, "/v", "oxyde-projets", "/f"]);
    let removed = tool_remove(oxyde_common::contract::PROJECTS_EXE, &pj_dir(), Some("Pilot"));
    // inscrits par le programme pour ses notifications de rappel
    for key in [r"HKCU\Software\Classes\AppUserModelId\Oxyde.GestionDeProjets", r"HKCU\Software\Classes\oxyde-projets"] {
        let _ = run("reg", &["delete", key, "/f"]);
    }
    removed
}

// ---------- cleanup: a stand-alone tool, nothing is replaced and nothing runs in the background ----------

pub(crate) fn cl_dir() -> PathBuf {
    program_files().join("cleanup")
}

pub(crate) fn cl_install() -> Result<(), String> {
    progress::plan(&["Extraction des fichiers", "Copie de cleanup.exe"]);
    tool_install("cleanup.exe", &cl_dir(), None)
}

pub(crate) fn cl_uninstall() -> Result<(), String> {
    progress::plan(&["Suppression des fichiers"]);
    progress::step("Suppression des fichiers");
    tool_remove("cleanup.exe", &cl_dir(), None)
}

/// One cleanable item as `cleanup --items` prints it.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct ClItem {
    pub id: String,
    pub cat: String,
    pub order: u8,
    pub title: String,
    pub detail: String,
    pub risk: u8,
    pub bytes: u64,
    pub files: u64,
}

#[cfg(test)]
impl DbItem {
    /// The group the action belongs to (its id starts with the group's name).
    pub(crate) fn group(&self) -> &str {
        self.id.split(':').next().unwrap_or("")
    }
}

/// The lines `id|category|order|title|detail|risk|bytes|files`.
pub(crate) fn parse_cl_items(text: &str) -> Vec<ClItem> {
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.trim().splitn(8, '|').collect();
            let [id, cat, order, title, detail, risk, bytes, files] = p[..] else { return None };
            Some(ClItem { id: id.into(), cat: cat.into(), order: order.parse().ok()?, title: title.into(), detail: detail.into(), risk: risk.parse().ok()?, bytes: bytes.parse().ok()?, files: files.parse().ok()? })
        })
        .collect()
}

/// What can be cleaned now, with the size of each (nothing is deleted). Empty when the module is not installed.
pub(crate) fn cl_items() -> Vec<ClItem> {
    let exe = cl_dir().join("cleanup.exe");
    if !exe.is_file() {
        return vec![];
    }
    out(&exe.display().to_string(), &[oxyde_common::contract::DEBLOAT_ITEMS]).map(|t| parse_cl_items(&t)).unwrap_or_default()
}

/// Deletes the chosen items (`cleanup --clean id…`); returns (bytes freed, files deleted, files skipped because in use).
pub(crate) fn cl_clean(ids: &[String]) -> Result<(u64, u64, u64), String> {
    let exe = cl_dir().join("cleanup.exe");
    if !exe.is_file() {
        return Err("le module Nettoyage n'est pas activé".into());
    }
    // pas de point de restauration ici : il ne rendrait pas les fichiers supprimés, et coûte un PowerShell à chaque nettoyage
    let mut args: Vec<&str> = vec!["--clean"];
    args.extend(ids.iter().map(String::as_str));
    // interrompu, il laisserait Windows Update arrêté : le temps de vider de très gros caches
    let text = out_within(&exe.display().to_string(), &args, std::time::Duration::from_secs(3600))?;
    let total = text.lines().find_map(|l| l.strip_prefix("total|")).ok_or("réponse de cleanup.exe illisible")?;
    let n: Vec<u64> = total.split('|').filter_map(|x| x.trim().parse().ok()).collect();
    let [bytes, files, skipped] = n[..] else { return Err("réponse de cleanup.exe illisible".into()) };
    Ok((bytes, files, skipped))
}

/// A debloat group as `debloat --list` prints it.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct DbGroup {
    pub name: String,
    pub on: bool,
}

/// The lines `name|1 or 0|…` (the texts that follow are for the command line).
pub(crate) fn parse_groups(text: &str) -> Vec<DbGroup> {
    text.lines()
        .filter_map(|l| {
            let mut p = l.trim().splitn(3, '|');
            let (name, applied) = (p.next()?, p.next()?);
            (!name.is_empty() && matches!(applied, "0" | "1")).then(|| DbGroup { name: name.to_string(), on: applied == "1" })
        })
        .collect()
}

/// The groups and whether each is applied. Not installed yet: the list comes from the embedded copy, nothing is written.
pub(crate) fn db_groups() -> Result<Vec<DbGroup>, String> {
    let exe = db_dir().join(oxyde_common::contract::DEBLOAT_EXE);
    let text = if exe.is_file() {
        out(&exe.display().to_string(), &[oxyde_common::contract::DEBLOAT_LIST])?
    } else {
        with_payload(&[oxyde_common::contract::DEBLOAT_EXE], |d| out(&d.join(oxyde_common::contract::DEBLOAT_EXE).display().to_string(), &[oxyde_common::contract::DEBLOAT_LIST]))?
    };
    Ok(parse_groups(&text))
}

/// One single debloat action as `debloat --items` prints it.
#[derive(Clone, Debug, PartialEq, Default)]
pub(crate) struct DbItem {
    pub id: String,
    pub cat: String,
    pub title: String,
    pub change: String,
    pub why: String,
    pub risk: u8,
    pub in_place: bool,
    /// Ce que cette action apporte, et ce qu'elle peut casser (propres à l'action).
    pub gain: String,
    pub warn: String,
}


/// The lines `id|category|order|title|change|why|risk|in place|gain|warning`.
pub(crate) fn parse_items(text: &str) -> Vec<DbItem> {
    text.lines()
        .filter_map(|l| {
            let p: Vec<&str> = l.trim().splitn(10, '|').collect();
            let [id, cat, _, title, change, why, risk, on, gain, warn] = p[..] else { return None };
            Some(DbItem { id: id.into(), cat: cat.into(), title: title.into(), change: change.into(), why: why.into(), risk: risk.parse().ok()?, in_place: on == "1", gain: gain.into(), warn: warn.into() })
        })
        .collect()
}

/// Every single action and whether it is already in place (an older debloat.exe has none: an empty list).
pub(crate) fn db_items() -> Vec<DbItem> {
    let text = if let Some(exe) = boost::debloat_exe() { out(&exe.display().to_string(), &[oxyde_common::contract::DEBLOAT_ITEMS]) } else { with_payload(&[oxyde_common::contract::DEBLOAT_EXE], |d| out(&d.join(oxyde_common::contract::DEBLOAT_EXE).display().to_string(), &[oxyde_common::contract::DEBLOAT_ITEMS])) };
    text.map(|t| parse_items(&t)).unwrap_or_default()
}

/// Applies (`apply`) or puts back the chosen single actions, one `debloat.exe` call each so that `on(id, finished)` can tell where it is.
/// debloat.exe is copied first when it is not there. One restore point for the whole run. Err: the output of every failed call.
pub(crate) fn db_run_items(apply: bool, ids: &[String], mut on: impl FnMut(&str, bool)) -> Result<(), String> {
    let exe = db_dir().join(oxyde_common::contract::DEBLOAT_EXE);
    if !exe.is_file() {
        tool_install(oxyde_common::contract::DEBLOAT_EXE, &db_dir(), None)?;
    }
    restore_point();
    let mut errs = vec![];
    for id in ids {
        on(id, false);
        if let Err(e) = out(&exe.display().to_string(), &[if apply { "--apply-items" } else { "--undo-items" }, id.as_str()]) {
            errs.push(e);
        }
        on(id, true);
    }
    if errs.is_empty() { Ok(()) } else { Err(errs.join("\n")) }
}

/// Undoes one group (`debloat --undo [group]`); "base" has no name on the command line.
fn db_undo(group: &str) -> Result<(), String> {
    let exe = db_dir().join(oxyde_common::contract::DEBLOAT_EXE);
    let mut args = vec![oxyde_common::contract::DEBLOAT_UNDO];
    if group != "base" {
        args.push(group);
    }
    out(&exe.display().to_string(), &args).map(|_| ())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_our_copy_of_a_program_is_stopped() {
        let ours = Path::new(r"C:\Program Files\capture\capture.exe");
        let list = [(1, "capture.exe".to_string()), (2, "Capture.exe".into()), (3, "capture.exe".into()), (4, "autre.exe".into())];
        let path = |pid| match pid {
            1 => Some(r"c:\program files\CAPTURE\capture.exe".to_string()),
            2 => Some(r"D:\Autre logiciel\Capture.exe".to_string()),
            _ => None,
        };
        assert_eq!(running_copies(&list, ours, path), [1, 3], "le nôtre, et celui dont le chemin est illisible");
    }

    #[test]
    fn items_are_read_from_the_list() {
        let v = parse_items("edge:r:3|Microsoft Edge|2|Barre latérale|Valeur : 1 → 0|raison|1|0|gain|\nbad line\nvbs:r:0|Sécurité|7|VBS|x|y|2|1||attention\n");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].group(), v[0].risk, v[0].in_place), ("edge", 1, false));
        assert!(v[1].in_place && v[1].title == "VBS");
    }

    #[test]
    fn cleanup_items_are_read_from_the_list() {
        let v = parse_cl_items("temp:user|Fichiers temporaires|0|Temp|détail|0|1048576|12\nbad\nwin:recycle|Windows|1|Corbeille|x|1|5|2\n");
        assert_eq!(v.len(), 2);
        assert_eq!((v[0].bytes, v[0].files, v[0].order, v[0].risk), (1_048_576, 12, 0, 0));
        assert_eq!((v[1].id.as_str(), v[1].risk), ("win:recycle", 1));
    }

    #[test]
    fn groups_are_read_from_the_list() {
        let g = parse_groups("base|1|Télémétrie|Gain|a¦b|w1\r\nvbs|0|Sécurité\nmauvais\nx|2|y\n");
        assert_eq!(g.iter().map(|g| (g.name.as_str(), g.on)).collect::<Vec<_>>(), [("base", true), ("vbs", false)]);
    }
}
