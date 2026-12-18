//! Géométrie des graphiques et éléments de la page Performances.
use super::*;

/// Rectangles de la page CPU (physiques) : zone des graphiques, courbe globale, grille des cœurs, bouton de bascule.
pub struct CpuGeo {
    pub block: R,
    pub graph: R,
    pub cores: R,
    pub btn: R,
}

pub fn cpu_geo(g: &G, m: R, cores_on: bool) -> CpuGeo {
    let top = m.t + g.sp(G56);
    let frac = if cores_on { 0.60 } else { 0.36 };
    let block = R::new(m.l, top, m.r, top + ((m.h() as f64 * frac) as i32).max(g.sp(G180)));
    // les cœurs logiques REMPLACENT la courbe globale (un seul des deux est affiché), comme dans le Gestionnaire de Windows
    let graph = if cores_on { R::new(0, 0, 0, 0) } else { block };
    let cores = if cores_on { block } else { R::new(0, 0, 0, 0) };
    let w = (g.text_w("Afficher le graphique global", Font::Semibold) + g.sp(SP_3 * G2 + ICON_S + SP_2)).min(block.w());
    let by = block.b + g.sp(SP_1);
    CpuGeo { block, graph, cores, btn: R::new(m.r - w, by, m.r, by + g.sp(ds::H_BUTTON)) }
}

pub struct GridDims {
    pub cols: i32,
    pub rows: i32,
    pub cw: i32,
    pub ch: i32,
}

/// Grille adaptative de `n` cellules dans `w` x `h` : le plus de surface par cellule, cellules jamais plus étroites que
/// `min_w` ni plus basses que `min_h` ; s'il y en a trop, la hauteur reste `min_h` et la grille défile.
pub fn grid_dims(n: usize, w: i32, h: i32, gap: i32, min_w: i32, min_h: i32) -> GridDims {
    let n = n.max(1) as i32;
    let mut best: Option<(i64, GridDims)> = None;
    for cols in 1..=n {
        let cw = (w - gap * (cols - 1)) / cols;
        if cw < min_w && cols > 1 {
            break;
        }
        let rows = (n + cols - 1) / cols;
        let ch = (h - gap * (rows - 1)) / rows;
        if ch < min_h {
            continue;
        }
        let ch = ch.min(cw * 3 / 4).max(min_h);
        let score = cw as i64 * ch as i64;
        if best.as_ref().is_none_or(|b| score > b.0) {
            best = Some((score, GridDims { cols, rows, cw, ch }));
        }
    }
    best.map(|b| b.1).unwrap_or_else(|| {
        // trop de cœurs pour la hauteur : le plus de colonnes possible, hauteur minimale, défilement
        let cols = ((w + gap) / (min_w + gap)).clamp(1, n);
        GridDims { cols, rows: (n + cols - 1) / cols, cw: (w - gap * (cols - 1)) / cols, ch: min_h }
    })
}

pub(super) fn agg_value(d: &Data, m: Metric) -> f64 {
    match m {
        Metric::Cpu => d.cpu_total as f64,
        Metric::Mem => d.mem_pct as f64,
        Metric::Disk => d.sample.disk_active as f64,
        Metric::Gpu => d.sample.gpu_total as f64,
    }
}

pub(super) fn agg_text(d: &Data, m: Metric) -> String {
    format!("{:.0}%", agg_value(d, m))
}

pub struct GraphSpec<'a> {
    pub label: String,
    pub right: String,
    pub series: Vec<(&'a VecDeque<f32>, Rgb)>,
    pub ymax: f32,
}

#[derive(Clone, Copy, PartialEq)]
pub enum GLayout {
    Single,
    Stack,
    Grid,
}

/// Ressource que montre un élément de la liste de gauche.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum PerfKind {
    Cpu,
    Mem,
    Disk(usize),
    Nic(usize),
    Gpu(usize),
}

/// Éléments de la liste : CPU, mémoire, chaque disque physique, chaque carte réseau, chaque carte graphique.
pub fn perf_kinds(d: &Data) -> Vec<PerfKind> {
    let mut v = vec![PerfKind::Cpu, PerfKind::Mem];
    v.extend((0..d.disks.len()).map(PerfKind::Disk));
    v.extend((0..d.nics.len()).map(PerfKind::Nic));
    v.extend((0..d.gpus.len()).map(PerfKind::Gpu));
    v
}

/// Élément de la liste des ressources (page Performances) et données du panneau de droite.
pub struct PerfItem<'a> {
    pub kind: PerfKind,
    pub title: String,
    pub line1: String,
    pub line2: String,
    pub graphs: Vec<GraphSpec<'a>>,
    pub layout: GLayout,
    pub big_title: String,
    pub device: String,
    pub stats: Vec<(String, String)>,
    pub stat_cols: usize,
    pub facts: Vec<(String, String)>,
    pub composition: Option<(String, Vec<(f32, Rgb)>)>,
}

pub(super) fn gb(b: u64) -> String {
    format!("{} Go", dec(b as f64 / 1_073_741_824.0, 1))
}

pub(super) fn mb_cache(b: u64) -> String {
    if b >= 1 << 20 { format!("{} Mo", dec(b as f64 / 1_048_576.0, 1)) } else { format!("{} Ko", b >> 10) }
}

/// Nom de connexion d'après le nom de l'adaptateur : « Wi-Fi », « Ethernet », « Bluetooth »...
pub fn conn_name(adapter: &str) -> &'static str {
    let l = adapter.to_lowercase();
    if l.contains("wi-fi") || l.contains("wireless") || l.contains("wlan") || l.contains("802.11") {
        "Wi-Fi"
    } else if l.contains("bluetooth") {
        "Bluetooth"
    } else if l.contains("vmware") || l.contains("virtual") || l.contains("hyper-v") || l.contains("vethernet") || l.contains("vpn") || l.contains("tap-") {
        "Adaptateur virtuel"
    } else {
        "Ethernet"
    }
}

pub fn perf_items(d: &Data) -> Vec<PerfItem<'_>> {
    let th = theme();
    let second = series_second(&th);
    let col = |i: usize| Rgb::from_c(ds::chart_series(i)); // 0 CPU (texte), 1 mémoire, 2 disque, 3 réseau, 4 GPU (COU-11)
    let s = &d.series;
    let last = |q: &VecDeque<f32>| q.back().copied().unwrap_or(0.0);
    let si = &d.sysinfo;
    let speed = si.base_mhz as f32 * d.sample.cpu_perf.max(1.0) / 100.0 / 1000.0;
    let total = d.sys.total_memory();
    let used = d.sys.used_memory();
    let cpu_brand = d.sys.cpus().first().map_or(String::new(), |c| c.brand().to_string());
    let m = &d.meminfo;
    let ms = |x: f64| format!("{} Mo/s", dec(x / 1_048_576.0, 1));
    let gspec = |label: &str, right: &str, q, color, ymax| GraphSpec { label: label.into(), right: right.into(), series: vec![(q, color)], ymax };
    let kinds = perf_kinds(d);
    let mut v = vec![];

    // noms de connexion identiques : on ajoute un numéro (« Wi-Fi », « Wi-Fi 2 »)
    let nic_titles: Vec<String> = {
        let mut seen: HashMap<&str, usize> = HashMap::new();
        d.nics
            .iter()
            .map(|n| {
                let c = conn_name(&n.name);
                let k = seen.entry(c).or_insert(0);
                *k += 1;
                if *k > 1 { format!("{c} {k}") } else { c.to_string() }
            })
            .collect()
    };

    for kind in kinds {
        match kind {
            PerfKind::Cpu => v.push(PerfItem {
                kind,
                title: "CPU".into(),
                line1: format!("{:.0} %  {} GHz", last(&s.cpu), dec(speed as f64, 2)),
                line2: String::new(),
                graphs: vec![gspec("% d'utilisation", "100%", &s.cpu, col(0), 100.0)],
                layout: GLayout::Single,
                big_title: "CPU".into(),
                device: cpu_brand.clone(),
                stats: vec![
                    ("Utilisation".into(), format!("{:.0}%", last(&s.cpu))),
                    ("Vitesse".into(), format!("{} GHz", dec(speed as f64, 2))),
                    ("Processus".into(), m.processes.to_string()),
                    ("Threads".into(), m.threads.to_string()),
                    ("Handles".into(), m.handles.to_string()),
                    ("Disponibilité".into(), fmt_uptime(crate::perf::uptime_secs())),
                ],
                stat_cols: 3,
                facts: vec![
                    ("Vitesse de base :".into(), format!("{} GHz", dec(si.base_mhz as f64 / 1000.0, 2))),
                    ("Sockets :".into(), si.sockets.to_string()),
                    ("Cœurs :".into(), { static CORES: std::sync::OnceLock<usize> = std::sync::OnceLock::new(); *CORES.get_or_init(|| sysinfo::System::physical_core_count().unwrap_or(0)) }.to_string()),
                    ("Processeurs logiques :".into(), d.sys.cpus().len().to_string()),
                    ("Virtualisation :".into(), if si.virt { "Activée" } else { "Désactivée" }.into()),
                    ("Cache L1 :".into(), mb_cache(si.l1)),
                    ("Cache L2 :".into(), mb_cache(si.l2)),
                    ("Cache L3 :".into(), mb_cache(si.l3)),
                ],
                composition: None,
            }),

            PerfKind::Mem => {
                let avail = total.saturating_sub(used);
                let compressed = d.procs.iter().find(|p| p.name.eq_ignore_ascii_case("Memory Compression")).map_or(0, |p| p.mem);
                let cached = if d.sample.mem_modified + d.sample.mem_standby > 0 { d.sample.mem_modified + d.sample.mem_standby } else { m.cache };
                let t = total.max(1) as f32;
                let (mut seg, mut parts): (Vec<(f32, Rgb)>, Vec<String>) = (vec![], vec![]);
                seg.push((used as f32 / t, th.accent));
                parts.push(format!("Utilisée {}", gb(used)));
                if d.sample.mem_modified > 0 {
                    seg.push((d.sample.mem_modified as f32 / t, th.dim));
                    parts.push(format!("Modifiée {}", gb(d.sample.mem_modified)));
                }
                if d.sample.mem_standby > 0 {
                    seg.push(((d.sample.mem_standby.min(avail)) as f32 / t, th.discret));
                    parts.push(format!("En attente {}", gb(d.sample.mem_standby)));
                }
                if d.sample.mem_free > 0 {
                    parts.push(format!("Libre {}", gb(d.sample.mem_free)));
                }
                v.push(PerfItem {
                    kind,
                    title: "Mémoire".into(),
                    line1: format!("{}/{} ({:.0}%)", dec(used as f64 / 1_073_741_824.0, 1), gb(total), d.mem_pct),
                    line2: String::new(),
                    graphs: vec![gspec("Utilisation de la mémoire", &gb(total), &s.mem, col(1), 100.0)],
                    layout: GLayout::Single,
                    big_title: "Mémoire".into(),
                    device: gb(total),
                    stats: vec![
                        (if compressed > 0 { "Utilisée (compressée)" } else { "Utilisée" }.into(), if compressed > 0 { format!("{} ({})", gb(used), gb(compressed)) } else { gb(used) }),
                        ("Disponible".into(), gb(avail)),
                        ("Engagée".into(), format!("{}/{}", dec(m.commit_total as f64 / 1_073_741_824.0, 1), gb(m.commit_limit))),
                        ("En cache".into(), gb(cached)),
                        ("Pool paginé".into(), format!("{} Mo", dec(m.paged as f64 / 1_048_576.0, 0))),
                        ("Pool non paginé".into(), format!("{} Mo", dec(m.nonpaged as f64 / 1_048_576.0, 0))),
                    ],
                    stat_cols: 3,
                    facts: vec![],
                    composition: Some((format!("Composition de la mémoire : {}", parts.join(" · ")), seg)),
                });
            }

            PerfKind::Disk(i) => {
                let dk = &d.disks[i];
                let model = format!("Disque {}", dk.number);
                let title = format!("Disque {} ({})", dk.number, dk.letters.trim());
                let xfer_max = dk.s_rd.iter().chain(dk.s_wr.iter()).cloned().fold(1.0f32, f32::max) * 1.15;
                let system = dk.letters.to_uppercase().contains("C:");
                v.push(PerfItem {
                    kind,
                    title: title.clone(),
                    line1: "Disque local".into(),
                    line2: format!("{:.0}%", dk.active),
                    graphs: vec![
                        gspec("Temps d'activité", "100%", &dk.s_active, col(2), 100.0),
                        GraphSpec { label: "Débit : lecture (trait épais), écriture (trait fin)".into(), right: format!("{} Mo/s", dec(xfer_max as f64, 0)), series: vec![(&dk.s_rd, col(2)), (&dk.s_wr, second)], ymax: xfer_max },
                    ],
                    layout: GLayout::Stack,
                    big_title: title,
                    device: model,
                    stats: vec![
                        ("Temps d'activité".into(), format!("{:.0}%", dk.active)),
                        ("Temps de réponse moyen".into(), format!("{} ms", dec(dk.ms as f64, 1))),
                        ("Vitesse de lecture".into(), ms(dk.rd)),
                        ("Vitesse d'écriture".into(), ms(dk.wr)),
                    ],
                    stat_cols: 2,
                    facts: vec![
                        ("Capacité formatée :".into(), gb(dk.formatted)),
                        ("Disque système :".into(), if system { "Oui" } else { "Non" }.into()),
                        ("Fichier d'échange :".into(), if system { "Oui" } else { "Non" }.into()),
                    ],
                    composition: None,
                });
            }

            PerfKind::Nic(i) => {
                let n = &d.nics[i];
                let title = nic_titles[i].clone();
                let (rx, tx) = (last(&n.s_rx), last(&n.s_tx));
                let ymax = n.s_rx.iter().chain(n.s_tx.iter()).cloned().fold(1000.0f32, f32::max) * 1.15;
                let conn = conn_name(&n.name);
                v.push(PerfItem {
                    kind,
                    title: title.clone(),
                    line1: conn.into(),
                    line2: format!("E : {} R : {} kbit/s", tx as i64, rx as i64),
                    graphs: vec![GraphSpec { label: "Débit : réception (trait épais), envoi (trait fin)".into(), right: format!("{} kbit/s", ymax as i64), series: vec![(&n.s_rx, col(3)), (&n.s_tx, second)], ymax }],
                    layout: GLayout::Single,
                    big_title: title,
                    device: n.name.clone(),
                    stats: vec![("Envoi".into(), format!("{} kbit/s", tx as i64)), ("Réception".into(), format!("{} kbit/s", rx as i64))],
                    stat_cols: 2,
                    facts: vec![("Nom de l'adaptateur :".into(), n.name.clone()), ("Type de connexion :".into(), conn.into()), ("Vitesse de liaison :".into(), format!("{:.0} Mbit/s", n.bw / 1e6))],
                    composition: None,
                });
            }

            PerfKind::Gpu(i) => {
                let g = &d.gpus[i];
                let a = &g.adapter;
                let vram = a.dedicated;
                let shared_total = a.shared;
                let temp = g.temp.map(|t| format!("{} °C", dec(t as f64, 0)));
                let name = a.name.clone();
                let title = format!("GPU {i}");
                let vram_mb = (vram >> 20).max(1) as f32;
                v.push(PerfItem {
                    kind,
                    title: title.clone(),
                    line1: name.clone(),
                    line2: match &temp {
                        Some(t) => format!("{:.0}% ({t})", g.util),
                        None => format!("{:.0}%", g.util),
                    },
                    graphs: vec![
                        gspec("3D", "100%", &g.series.g3d, col(4), 100.0),
                        gspec("Copie", "100%", &g.series.gcopy, col(4), 100.0),
                        gspec("Encodage vidéo", "100%", &g.series.genc, col(4), 100.0),
                        gspec("Décodage vidéo", "100%", &g.series.gdec, col(4), 100.0),
                        gspec("Utilisation de la mémoire GPU dédiée", &gb(vram), &g.series.ded, col(4), vram_mb),
                        gspec("Utilisation de la mémoire GPU partagée", &gb(shared_total), &g.series.shr, col(4), (shared_total >> 20).max(1) as f32),
                    ],
                    layout: GLayout::Grid,
                    big_title: title,
                    device: name.clone(),
                    stats: vec![
                        ("Utilisation".into(), format!("{:.0}%", g.util)),
                        ("Mémoire GPU partagée".into(), format!("{}/{}", dec(g.shr_used as f64 / 1_073_741_824.0, 1), gb(shared_total))),
                        ("Mémoire GPU".into(), format!("{}/{}", dec((g.ded_used + g.shr_used) as f64 / 1_073_741_824.0, 1), gb(vram + shared_total))),
                        ("Température du GPU".into(), temp.clone().unwrap_or_else(|| "—".into())),
                    ],
                    stat_cols: 2,
                    facts: {
                        let dash = |s: &str| if s.is_empty() { "—".to_string() } else { s.to_string() };
                        vec![
                            ("Mémoire GPU dédiée :".into(), format!("{}/{}", dec(g.ded_used as f64 / 1_073_741_824.0, 1), gb(vram))),
                            ("Version de DirectX :".into(), dash(&a.dx)),
                            ("Emplacement physique :".into(), dash(&a.location)),
                        ]
                    },
                    composition: None,
                });
            }
        }
    }
    v
}
