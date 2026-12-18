//! Modèle de l'interface : pages, colonnes, lignes des tableaux et leur construction depuis les données.
use crate::{data::*, ui::*};
use std::collections::{HashMap, HashSet};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Processes,
    Performance,
    History,
    Startup,
    Users,
    Details,
    Services,
    Insights,
    Rules,
    Boost,
}

/// Éléments du volet latéral : page, symbole d'icône, libellé.
use oxyde_common::design::icon;

pub static NAV: std::sync::LazyLock<[(Page, &'static str, &'static str); 10]> = std::sync::LazyLock::new(|| [
    (Page::Processes, icon::TM_PROCESSES, "Processus"),
    (Page::Performance, icon::TM_PERFORMANCE, "Performances"),
    (Page::History, icon::HISTORY, "Historique des applications"),
    (Page::Startup, icon::TM_STARTUP, "Démarrage"),
    (Page::Users, icon::USER, "Utilisateurs"),
    (Page::Details, icon::TM_DETAILS, "Détails"),
    (Page::Services, icon::TM_SERVICES, "Services"),
    (Page::Insights, icon::INFO, "Ce qui ralentit"),
    (Page::Rules, icon::WARNING, "Règles"),
    // en dernier : les réglages stockent l'indice de la page ouverte, une insertion au milieu le décalerait
    (Page::Boost, icon::BOOST, "Accélération"),
]);

pub fn page_title(p: Page) -> &'static str {
    NAV.iter().find(|n| n.0 == p).map_or("", |n| n.2)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub struct Col {
    pub title: &'static str,
    pub w: f64, // px logiques ; 0 = tout l'espace restant
    pub align: Align,
    pub metric: Option<Metric>, // colonne à agrégat dans l'en-tête et surbrillance thermique
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Metric {
    Cpu,
    Mem,
    Disk,
    Gpu,
}

const fn col(title: &'static str, w: f64, align: Align) -> Col {
    Col { title, w, align, metric: None }
}
const fn mcol(title: &'static str, m: Metric) -> Col {
    Col { title, w: 84.0, align: Align::Right, metric: Some(m) }
}

pub fn columns(p: Page) -> Vec<Col> {
    use Align::*;
    use Metric::*;
    match p {
        Page::Processes => vec![
            col("Nom", 270.0, Left),
            col("État", 112.0, Left),
            mcol("CPU", Cpu),
            mcol("Mémoire", Mem),
            mcol("Disque", Disk),
            mcol("GPU", Gpu),
        ],
        Page::Users => vec![
            col("Utilisateur", 270.0, Left),
            col("Processus", 112.0, Right),
            mcol("CPU", Cpu),
            mcol("Mémoire", Mem),
            mcol("Disque", Disk),
            mcol("GPU", Gpu),
        ],
        Page::Details => vec![col("Nom", 220.0, Left), col("PID", 70.0, Right), col("État", 132.0, Left), col("CPU", 70.0, Right), col("Mémoire", 110.0, Right), col("Disque", 100.0, Right), col("Ligne de commande", 0.0, Left)],
        Page::Services => vec![col("Nom", 200.0, Left), col("PID", 70.0, Right), col("Description", 360.0, Left), col("État", 140.0, Left)],
        Page::Startup => vec![col("Nom", 240.0, Left), col("Éditeur", 180.0, Left), col("État", 100.0, Left), col("Ralentit le démarrage", 320.0, Left), col("Commande", 0.0, Left)],
        Page::History => vec![col("Heure", 150.0, Left), col("CPU %", 80.0, Right), col("Mémoire %", 90.0, Right), col("E/S Ko/s", 130.0, Right), col("Réseau Ko/s", 110.0, Right), col("Principal consommateur", 0.0, Left)],
        Page::Boost => vec![col("Quoi", 320.0, Left), col("État", 220.0, Left), col("Fonction", 0.0, Left)],
        Page::Rules => vec![col("Processus", 220.0, Left), col("Condition", 280.0, Left), col("Action", 200.0, Left), col("Déclenchements", 130.0, Right)],
        _ => vec![],
    }
}

/// Tri par défaut : (indice de colonne, décroissant).
pub fn default_sort(p: Page) -> (usize, bool) {
    match p {
        Page::Processes | Page::Users => (2, true),
        Page::Details => (3, true),
        Page::History => (0, true),
        _ => (0, false),
    }
}

#[derive(Clone, Default)]
pub struct Row {
    pub key: String,
    pub depth: u8,
    pub expandable: bool,
    pub expanded: bool,
    pub icon_path: Option<String>,
    pub cells: Vec<String>,
    pub heat: Vec<Option<(f64, f64)>>, // (valeur, échelle) des colonnes de métrique
    pub sortv: Vec<f64>,               // clés de tri numériques ; NaN : tri textuel
    pub tip: String,
    pub pids: Vec<u32>,
    pub aux: String, // auxiliaire : nom du service, clé de démarrage, etc.
}

pub fn dec(v: f64, digits: usize) -> String {
    let s = format!("{:.*}", digits, v);
    s.replace('.', ",")
}

pub fn fmt_cpu(v: f32) -> String {
    if v < 0.05 { "0%".into() } else { format!("{}%", dec(v as f64, 1)) }
}

pub fn fmt_mem_ru(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1000.0 { format!("{} Mo", group_thousands(mb as u64)) } else if mb >= 100.0 { format!("{} Mo", dec(mb, 0)) } else { format!("{} Mo", dec(mb, 1)) }
}

pub fn fmt_disk_ru(bps: f64) -> String {
    let mb = bps / 1_048_576.0;
    if mb < 0.05 { "0 Mo/s".into() } else { format!("{} Mo/s", dec(mb, 1)) }
}

/// Nom à afficher : description du fichier si connue, sinon le nom sans « .exe ».
fn friendly(d: &Data, p: &Proc) -> String {
    if let Some(r) = p.exe.as_deref().and_then(|e| d.res.get(e))
        && !r.desc.is_empty() {
            return r.desc;
        }
    p.name.strip_suffix(".exe").or_else(|| p.name.strip_suffix(".EXE")).unwrap_or(&p.name).to_string()
}

fn svc_display(d: &Data, pid: u32) -> Option<String> {
    let name = d.svc_pids.get(&pid)?.first()?.clone();
    Some(d.svcs.iter().find(|s| s.name == name).map_or(name, |s| s.display.clone()))
}

fn child_name(d: &Data, p: &Proc) -> String {
    if p.name.eq_ignore_ascii_case("svchost.exe")
        && let Some(s) = svc_display(d, p.pid) {
            return format!("Hôte de service : {s}");
        }
    if let Some(t) = &p.title {
        return t.clone();
    }
    friendly(d, p)
}

fn proc_row(d: &Data, key: String, depth: u8, name: String, members: &[&Proc], expandable: bool, expanded: bool) -> Row {
    let cpu: f32 = members.iter().map(|p| p.cpu).sum();
    let mem: u64 = members.iter().map(|p| p.mem).sum();
    let disk: f64 = members.iter().map(|p| p.disk).sum();
    let gpu: f32 = members.iter().map(|p| p.gpu).fold(0.0, f32::max);
    let status = if members.iter().all(|p| d.suspended.contains(&p.pid)) {
        "Suspendu"
    } else if members.iter().all(|p| d.efficiency.contains(&p.pid)) {
        "Efficacité"
    } else {
        ""
    };
    Row {
        key,
        depth,
        expandable,
        expanded,
        icon_path: members.iter().find_map(|p| p.exe.clone()),
        cells: vec![name, status.into(), fmt_cpu(cpu), fmt_mem_ru(mem), fmt_disk_ru(disk), if gpu >= 0.05 { format!("{}%", dec(gpu as f64, 0)) } else { "0%".into() }],
        heat: vec![None, None, Some((cpu as f64, 40.0)), Some((mem as f64, 1.5e9)), Some((disk, 5e6)), Some((gpu as f64, 40.0))],
        sortv: vec![f64::NAN, f64::NAN, cpu as f64, mem as f64, disk, gpu as f64],
        tip: String::new(),
        pids: members.iter().map(|p| p.pid).collect(),
        aux: String::new(),
    }
}

pub struct BuildCtx<'a> {
    pub page: Page,
    pub search: &'a str,
    pub expanded: &'a HashSet<String>,
    pub sort: (usize, bool),
}

fn matches(d: &Data, p: &Proc, q: &str) -> bool {
    p.name.to_lowercase().contains(q)
        || p.pid.to_string() == q
        || friendly(d, p).to_lowercase().contains(q)
        || p.exe.as_deref().and_then(|e| d.res.get(e)).is_some_and(|r| r.company.to_lowercase().contains(q))
        || p.title.as_deref().is_some_and(|t| t.to_lowercase().contains(q))
}

/// 0 : applications (une fenêtre), 2 : processus de Windows, 1 : le reste.
fn group_class(ms: &[&Proc]) -> usize {
    if ms.iter().any(|p| p.title.is_some()) {
        0
    } else if ms.iter().all(|p| { let u = p.user.to_lowercase(); u.contains("system") || u.contains("système") || u.contains("service") || u.starts_with("dwm-") || u.starts_with("umfd-") }) {
        2
    } else {
        1
    }
}

pub fn build_rows(d: &Data, c: &BuildCtx) -> Vec<Row> {
    let q = c.search.trim().to_lowercase();
    let mut rows: Vec<Row> = match c.page {
        Page::Processes => {
            let mut groups: HashMap<String, Vec<&Proc>> = HashMap::new();
            for p in &d.procs {
                groups.entry(group_key(&p.name)).or_default().push(p);
            }
            let mut out: Vec<(Row, Vec<Row>)> = vec![];
            let mut classes: HashMap<String, usize> = HashMap::new();
            for (key, mut members) in groups {
                if !q.is_empty() && !members.iter().any(|p| matches(d, p, &q)) {
                    continue;
                }
                classes.insert(key.clone(), group_class(&members));
                members.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
                let multi = members.len() > 1;
                let base = if members[0].name.eq_ignore_ascii_case("svchost.exe") { "Hôte de service".to_string() } else { friendly(d, members[0]) };
                let name = if multi { format!("{base} ({})", members.len()) } else if members[0].name.eq_ignore_ascii_case("svchost.exe") { child_name(d, members[0]) } else { members[0].title.clone().filter(|_| false).unwrap_or(base) };
                let expanded = multi && c.expanded.contains(&key);
                let head = proc_row(d, key.clone(), 0, name, &members, multi, expanded);
                let kids: Vec<Row> = if expanded {
                    members.iter().map(|p| proc_row(d, format!("{key}#{}", p.pid), 1, child_name(d, p), &[p], false, false)).collect()
                } else {
                    vec![]
                };
                out.push((head, kids));
            }
            if c.sort.0 == 0 && q.is_empty() {
                // by name, like the Windows task manager: the applications you opened first, then the background processes, then
                // Windows' own, each under its heading (the headings are rows of kind "section", never selectable)
                let class = |key: &str| classes.get(key).copied().unwrap_or(1);
                let mut parts: [Vec<(Row, Vec<Row>)>; 3] = Default::default();
                for pair in out { parts[class(&pair.0.key)].push(pair); }
                let mut rows = vec![];
                for (i, (name, mut part)) in ["Applications", "Processus en arrière-plan", "Processus Windows"].into_iter().zip(parts).enumerate() {
                    if part.is_empty() { continue; }
                    sort_pairs(&mut part, c.sort);
                    rows.push(Row { key: format!("section:{i}"), cells: vec![format!("{name} ({})", part.len())], aux: "section".into(), heat: vec![], sortv: vec![], ..Default::default() });
                    rows.extend(part.into_iter().flat_map(|(h, k)| std::iter::once(h).chain(k)));
                }
                return rows;
            }
            sort_pairs(&mut out, c.sort);
            out.into_iter().flat_map(|(h, k)| std::iter::once(h).chain(k)).collect()
        }
        Page::Users => {
            let mut groups: HashMap<String, Vec<&Proc>> = HashMap::new();
            for p in &d.procs {
                groups.entry(p.user.clone()).or_default().push(p);
            }
            let mut out: Vec<(Row, Vec<Row>)> = vec![];
            for (user, mut members) in groups {
                if !q.is_empty() && !user.to_lowercase().contains(&q) && !members.iter().any(|p| matches(d, p, &q)) {
                    continue;
                }
                members.sort_by(|a, b| b.cpu.total_cmp(&a.cpu));
                let key = format!("user:{user}");
                let expanded = c.expanded.contains(&key);
                let mut head = proc_row(d, key.clone(), 0, user.clone(), &members, true, expanded);
                head.cells[1] = members.len().to_string();
                head.sortv[1] = members.len() as f64;
                head.icon_path = None;
                head.tip = String::new();
                let kids: Vec<Row> = if expanded { members.iter().map(|p| proc_row(d, format!("{key}#{}", p.pid), 1, child_name(d, p), &[p], false, false)).collect() } else { vec![] };
                out.push((head, kids));
            }
            sort_pairs(&mut out, c.sort);
            out.into_iter().flat_map(|(h, k)| std::iter::once(h).chain(k)).collect()
        }
        Page::Details => d
            .procs
            .iter()
            .filter(|p| q.is_empty() || matches(d, p, &q))
            .map(|p| Row {
                key: p.pid.to_string(),
                icon_path: p.exe.clone(),
                cells: vec![p.name.clone(), p.pid.to_string(), (if d.suspended.contains(&p.pid) { "Suspendu" } else { "En cours d'exécution" }).into(), fmt_cpu(p.cpu), fmt_mem_ru(p.mem), fmt_disk_ru(p.disk), process_cmd(d, p.pid)],
                sortv: vec![f64::NAN, p.pid as f64, f64::NAN, p.cpu as f64, p.mem as f64, p.disk, f64::NAN],
                pids: vec![p.pid],
                heat: vec![None; 7],
                ..Default::default()
            })
            .collect(),
        Page::Services => d
            .svcs
            .iter()
            .filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q) || s.display.to_lowercase().contains(&q))
            .map(|s| Row {
                key: s.name.clone(),
                cells: vec![s.name.clone(), if s.pid != 0 { s.pid.to_string() } else { String::new() }, s.display.clone(), (if s.running { "En cours d'exécution" } else { "Arrêté" }).into()],
                sortv: vec![f64::NAN, s.pid as f64, f64::NAN, f64::NAN],
                pids: vec![s.pid],
                heat: vec![None; 4],
                aux: s.name.clone(),
                ..Default::default()
            })
            .collect(),
        Page::Startup => {
            let items: Vec<(usize, Row)> = d
            .startup
            .iter()
            .filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q) || s.command.to_lowercase().contains(&q))
            .map(|s| {
                let exe = exe_from_command(&s.command);
                let company = exe.as_deref().and_then(|e| d.res.get(e)).map(|r| r.company).unwrap_or_default();
                // sans administrateur, le journal de démarrage est illisible : « pas de données », pas « ne ralentit pas »
                let impact = if d.is_admin { crate::startup::boot_impact(s, crate::startup::boot_log()) } else { None };
                // measured by this program since the sign-in (bootcost.rs), else what Windows' own log says, else nothing yet
                let cost = s.exe_name().and_then(|n| crate::bootcost::measured(&n));
                let impact_txt = match (cost, impact) {
                    (Some(c), Some(ms)) => format!("{} · +{} s selon Windows", crate::bootcost::describe(&c), dec(ms as f64 / 1000.0, 1)),
                    (Some(c), None) => crate::bootcost::describe(&c),
                    (None, Some(ms)) => format!("+{} s", dec(ms as f64 / 1000.0, 1)),
                    (None, None) => "Mesuré au prochain démarrage".into(),
                };
                (s.source, Row {
                    key: s.key(),
                    icon_path: exe,
                    cells: vec![s.name.clone(), company, (if s.enabled { "Activée" } else { "Désactivée" }).into(), impact_txt, s.command.clone()],
                    sortv: vec![f64::NAN, f64::NAN, f64::NAN, cost.map_or(impact.unwrap_or(0) as f64, |c| crate::bootcost::weight(&c)), f64::NAN],
                    heat: vec![None; 5],
                    tip: format!("Source : {}.{}", s.source_label(), if s.needs_admin() && !d.is_admin { " Les droits d'administrateur sont requis pour modifier ce réglage." } else { "" }),
                    ..Default::default()
                })
            })
            .collect();
            group_startup(items, c.sort)
        }
        Page::Boost => crate::boost::ALL
            .iter()
            .flat_map(|&id| {
                use crate::boost::{Fit, State};
                let (st, fxs) = crate::boost::row(id, d.is_admin);
                let active = st == State::On;
                let text = match &st {
                    State::On => "Activé".to_string(),
                    State::Off => "Désactivé".to_string(),
                    State::Busy => "En cours…".to_string(),
                    State::Unavailable(s) => format!("Indisponible : {s}"),
                };
                // les fonctions qui ont un sens sur ce PC, avec celles que quelqu'un d'autre a déjà faites
                let open = c.expanded.contains(id.key());
                let todo = fxs.iter().filter(|(_, f)| *f == Fit::Todo).count();
                let state_text = if fxs.is_empty() { "Sans objet sur ce PC".to_string() } else if todo == 0 && !active { "Déjà en place".to_string() } else { text.clone() };
                let head = Row {
                    key: id.key().into(),
                    expandable: !fxs.is_empty(),
                    expanded: open,
                    cells: vec![id.title().into(), state_text, id.desc().into()],
                    sortv: vec![f64::NAN; 3],
                    heat: vec![None; 3],
                    tip: id.desc().into(),
                    ..Default::default()
                };
                let kids = fxs.into_iter().filter(move |_| open).map(move |(f, fit)| Row {
                    key: format!("{}#{}", id.key(), f.name),
                    depth: 1,
                    cells: vec![f.name.into(), match fit { Fit::Already(w) => format!("{w} (hors Oxyde)"), _ => text.clone() }, f.what.into()],
                    sortv: vec![f64::NAN; 3],
                    heat: vec![None; 3],
                    tip: id.desc().into(),
                    ..Default::default()
                });
                std::iter::once(head).chain(kids)
            })
            .collect(),
        Page::History => d
            .hist
            .iter()
            .filter(|h| q.is_empty() || h.iter().any(|c| c.to_lowercase().contains(&q)))
            .map(|h| Row {
                key: h[0].clone(),
                cells: h.clone(),
                sortv: vec![f64::NAN, h[1].parse().unwrap_or(0.0), h[2].parse().unwrap_or(0.0), h[3].parse().unwrap_or(0.0), h[4].parse().unwrap_or(0.0), f64::NAN],
                heat: vec![None; 6],
                ..Default::default()
            })
            .collect(),
        Page::Rules => d
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| Row {
                key: i.to_string(),
                cells: vec![
                    if r.proc == "*" { "tous".into() } else { r.proc.clone() },
                    format!("CPU > {:.0} % pendant plus de {} s", r.cpu, r.secs),
                    (if r.act == crate::store::RuleAct::Lower { "Baisser la priorité" } else { "Notifier" }).into(),
                    r.hits.to_string(),
                ],
                sortv: vec![f64::NAN, f64::NAN, f64::NAN, r.hits as f64],
                heat: vec![None; 4],
                ..Default::default()
            })
            .collect(),
        _ => vec![],
    };
    if !matches!(c.page, Page::Processes | Page::Users | Page::Boost | Page::Startup) {
        let (ci, desc) = c.sort;
        rows.sort_by(|a, b| {
            let o = cmp_cells(a, b, ci);
            if desc { o.reverse() } else { o }
        });
    }
    rows
}

/// Démarrage : applications (clés Run, dossiers de démarrage), puis tâches planifiées, puis autres (services) ;
/// chaque groupe sous son en-tête (ligne « section »), le tri de colonne jouant à l'intérieur du groupe.
pub fn group_startup(items: Vec<(usize, Row)>, sort: (usize, bool)) -> Vec<Row> {
    let class = |source: usize| match source {
        crate::startup::TASK => 1,
        crate::startup::SERVICE => 2,
        _ => 0,
    };
    let mut parts: [Vec<Row>; 3] = Default::default();
    for (src, row) in items {
        parts[class(src)].push(row);
    }
    let (ci, desc) = sort;
    let mut rows = vec![];
    for (i, (name, mut part)) in ["Applications", "Tâches planifiées", "Autres (services)"].into_iter().zip(parts).enumerate() {
        if part.is_empty() {
            continue;
        }
        part.sort_by(|a, b| {
            let o = cmp_cells(a, b, ci);
            if desc { o.reverse() } else { o }
        });
        rows.push(Row { key: format!("section:{i}"), cells: vec![format!("{name} ({})", part.len())], aux: "section".into(), heat: vec![], sortv: vec![], ..Default::default() });
        rows.extend(part);
    }
    rows
}

fn cmp_cells(a: &Row, b: &Row, ci: usize) -> std::cmp::Ordering {
    let (x, y) = (a.sortv.get(ci).copied().unwrap_or(f64::NAN), b.sortv.get(ci).copied().unwrap_or(f64::NAN));
    if x.is_nan() || y.is_nan() {
        a.cells.get(ci).map(|s| s.to_lowercase()).cmp(&b.cells.get(ci).map(|s| s.to_lowercase()))
    } else {
        x.total_cmp(&y)
    }
}

fn sort_pairs(v: &mut [(Row, Vec<Row>)], sort: (usize, bool)) {
    let (ci, desc) = sort;
    let ord = |a: &Row, b: &Row| {
        let o = cmp_cells(a, b, ci);
        if desc { o.reverse() } else { o }
    };
    v.sort_by(|a, b| ord(&a.0, &b.0));
    for (_, kids) in v.iter_mut() {
        kids.sort_by(|a, b| ord(a, b));
    }
}

/// Chemin de l'exécutable d'une commande de démarrage (entre guillemets, ou jusqu'au premier espace après « .exe »).
pub fn exe_from_command(cmd: &str) -> Option<String> {
    let c = cmd.trim();
    let path = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next()?.to_string()
    } else {
        let l = c.to_lowercase();
        let end = l.find(".exe").map(|i| i + 4).unwrap_or(c.len());
        c[..end].to_string()
    };
    let path = path.replace("%windir%", &std::env::var("WINDIR").unwrap_or_default());
    (!path.is_empty() && path.contains('\\')).then_some(path)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn startup_groups_apps_then_tasks_then_services_sorted_inside() {
        let mk = |n: &str| Row { key: n.into(), cells: vec![n.into()], sortv: vec![f64::NAN], heat: vec![None], ..Default::default() };
        let items = vec![(crate::startup::SERVICE, mk("svc")), (crate::startup::TASK, mk("tache")), (1, mk("b-app")), (0, mk("a-app"))];
        let rows = group_startup(items, (0, false));
        let names: Vec<&str> = rows.iter().map(|r| r.cells[0].as_str()).collect();
        assert_eq!(names, ["Applications (2)", "a-app", "b-app", "Tâches planifiées (1)", "tache", "Autres (services) (1)", "svc"]);
        let rows = group_startup(vec![(0, mk("a")), (0, mk("b")), (crate::startup::TASK, mk("t"))], (0, true));
        assert_eq!(rows[1].key, "b");
        assert_eq!(rows[3].aux, "section");
    }

    #[test]
    fn exe_extraction() {
        assert_eq!(exe_from_command(r#""C:\Program Files\X\x.exe" --silent"#).as_deref(), Some(r"C:\Program Files\X\x.exe"));
        assert_eq!(exe_from_command(r"C:\Tools\a.exe -k b").as_deref(), Some(r"C:\Tools\a.exe"));
        assert_eq!(exe_from_command("cmd /c foo"), None);
    }

    #[test]
    fn number_formats_use_comma() {
        assert_eq!(fmt_cpu(2.04), "2,0%");
        assert_eq!(fmt_cpu(0.01), "0%");
        assert_eq!(fmt_mem_ru(3_746_000_000), "3 572 Mo");
        assert_eq!(fmt_mem_ru(73 * 1_048_576 + 100_000), "73,1 Mo");
        assert_eq!(fmt_disk_ru(0.0), "0 Mo/s");
    }

    #[test]
    fn every_page_with_table_has_valid_default_sort() {
        for p in [Page::Processes, Page::Users, Page::Details, Page::Services, Page::Startup, Page::History, Page::Rules] {
            assert!(default_sort(p).0 < columns(p).len(), "{p:?}");
        }
    }

    #[test]
    fn users_page_groups_processes_by_account() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let me = d.procs.iter().find(|p| p.pid == std::process::id()).expect("свой процесс").user.clone();
        assert!(!me.is_empty() && me != "СИСТЕМА", "свой токен должен читаться: {me}");
        let mut exp = HashSet::new();
        let rows = build_rows(&d, &BuildCtx { page: Page::Users, search: "", expanded: &exp, sort: default_sort(Page::Users) });
        assert!(rows.iter().all(|r| r.depth == 0 && r.expandable));
        let mine = rows.iter().find(|r| r.cells[0] == me).expect("строка текущего пользователя");
        assert!(mine.pids.contains(&std::process::id()));
        exp.insert(mine.key.clone());
        let rows2 = build_rows(&d, &BuildCtx { page: Page::Users, search: "", expanded: &exp, sort: default_sort(Page::Users) });
        assert!(rows2.iter().filter(|r| r.depth == 1).count() == mine.pids.len());
    }

    #[test]
    fn processes_rows_group_and_expand() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let exp: HashSet<String> = HashSet::new();
        let ctx = BuildCtx { page: Page::Processes, search: "", expanded: &exp, sort: default_sort(Page::Processes) };
        let rows = build_rows(&d, &ctx);
        assert!(!rows.is_empty() && rows.iter().all(|r| r.depth == 0));
        let multi = rows.iter().find(|r| r.expandable).expect("есть группа из нескольких процессов");
        let mut exp2 = HashSet::new();
        exp2.insert(multi.key.clone());
        let ctx2 = BuildCtx { page: Page::Processes, search: "", expanded: &exp2, sort: default_sort(Page::Processes) };
        let rows2 = build_rows(&d, &ctx2);
        assert!(rows2.len() > rows.len());
        assert!(rows2.iter().any(|r| r.depth == 1));
        // la recherche par PID trouve le bon groupe
        let pid = std::process::id().to_string();
        let ctx3 = BuildCtx { page: Page::Processes, search: &pid, expanded: &exp, sort: default_sort(Page::Processes) };
        assert!(build_rows(&d, &ctx3).iter().any(|r| r.pids.contains(&std::process::id())));
    }
}
