//! Données système : processus, services, démarrage, historique, règles, indicateurs de performance.
//! Ne connaît rien de l'interface.
use crate::{alert, gpu, perf, res::ResCache, startup, store, sys};
use std::{
    collections::{HashMap, VecDeque},
    time::Instant,
};
use store::{Rule, RuleAct};
use sysinfo::{Networks, Pid, ProcessRefreshKind, ProcessesToUpdate, System, UpdateKind};

pub const CAP: usize = 60; // points par graphique (≈ une minute)
const EMA: f32 = 2.0 / 31.0; // lissage ≈ moyenne sur 30 mesures
pub const CRITICAL: [&str; 8] = ["system", "registry", "smss.exe", "csrss.exe", "wininit.exe", "winlogon.exe", "services.exe", "lsass.exe"];

#[derive(Clone)]
pub struct Proc {
    pub pid: u32,
    pub ppid: u32,
    pub name: String,
    pub exe: Option<String>,
    pub cpu: f32, // % de tous les cœurs
    pub avg: f32, // moyenne sur ~30 s
    pub mem: u64,
    pub disk: f64, // octets/s (lecture + écriture)
    pub gpu: f32,
    pub title: Option<String>, // titre de la fenêtre visible (s'il y en a une)
    pub user: String,          // compte ; processus au jeton inaccessible : compte système
}

#[derive(Default)]
pub struct Series {
    pub cpu: VecDeque<f32>,
    pub mem: VecDeque<f32>,
    pub disk: VecDeque<f32>,
    pub rd: VecDeque<f32>,   // Mo/s
    pub wr: VecDeque<f32>,
    pub rx: VecDeque<f32>, // Kbit/s
    pub tx: VecDeque<f32>,
    pub gpu: VecDeque<f32>, // charge globale (maximum des adaptateurs)
    pub cores: Vec<VecDeque<f32>>,
}

pub fn push(q: &mut VecDeque<f32>, v: f32) {
    if q.len() == CAP {
        q.pop_front();
    }
    q.push_back(v);
}

/// Séries d'un adaptateur vidéo.
#[derive(Default)]
pub struct GpuSeries {
    pub total: VecDeque<f32>,
    pub g3d: VecDeque<f32>,
    pub gcopy: VecDeque<f32>,
    pub genc: VecDeque<f32>,
    pub gdec: VecDeque<f32>,
    pub ded: VecDeque<f32>, // Mo
    pub shr: VecDeque<f32>, // Mo
}

pub struct GpuState {
    pub adapter: gpu::Adapter,
    pub util: f32,
    pub ded_used: u64,
    pub shr_used: u64,
    pub temp: Option<f32>,
    pub series: GpuSeries,
}

/// Un disque physique : infos et séries.
pub struct DiskState {
    pub number: u32,
    pub letters: String,
    pub formatted: u64,
    pub active: f32,
    pub rd: f64,
    pub wr: f64,
    pub ms: f32,
    pub s_active: VecDeque<f32>,
    pub s_rd: VecDeque<f32>, // Mo/s
    pub s_wr: VecDeque<f32>,
}

/// Une carte réseau.
pub struct NicState {
    pub name: String,
    pub rx: f64, // octets/s
    pub tx: f64,
    pub bw: f64, // bits/s
    pub s_rx: VecDeque<f32>, // Kbit/s
    pub s_tx: VecDeque<f32>,
}

#[derive(Default)]
struct HistAcc {
    n: u32,
    cpu: f32,
    mem: f32,
    disk: f32,
    net: f32,
}

pub struct Data {
    pub sys: System,
    nets: Networks,
    pub procs: Vec<Proc>,
    ema: HashMap<u32, f32>,
    pub svcs: Vec<sys::Svc>,
    pub svc_pids: HashMap<u32, Vec<String>>,
    pub startup: Vec<startup::Item>,
    pub hist: Vec<Vec<String>>,
    pub series: Series,
    pub rules: Vec<Rule>,
    rule_cnt: HashMap<(usize, u32), u32>,
    acc: HistAcc,
    pub cfg: store::Settings,
    pub perf: Option<perf::Perf>,
    pub sample: perf::Sample,
    pub sysinfo: perf::SysInfo,
    pub meminfo: perf::MemInfo,
    pub res: ResCache,
    pub cpu_total: f32,
    pub mem_pct: f32,
    pub ticks: u32,
    prev: Instant,
    pub is_admin: bool,
    pub efficiency: std::collections::HashSet<u32>, // processus passés en mode efficacité par nous
    pub suspended: std::collections::HashSet<u32>,  // processus suspendus par nous
    pub disk_total: u64,
    pub gpus: Vec<GpuState>,
    pub disks: Vec<DiskState>,
    pub nics: Vec<NicState>,
    user_cache: HashMap<u32, String>,
    /// Température GPU lue seulement sur la page GPU (ou toujours si l'option est activée) :
    /// interroger le pilote peut réveiller la carte discrète d'un portable.
    pub want_gpu_temp: bool,
    /// The window is in the tray or minimized: skip what only the screen needs (hung windows, titles, services, GPU temperature).
    pub hidden: bool,
    cpu_times: Option<sys::CpuTimes>,
    /// Part du temps CPU en DPC et interruptions (pilotes), % sur le dernier tick
    pub dpc_pct: f32,
    pub intr_pct: f32,
    /// Fenêtres bloquées : (PID, titre)
    pub hung: Vec<(u32, String)>,
    watch: alert::Watch,
}

pub fn timestamp() -> String {
    let (y, mo, d, h, mi, _) = sys::local_time();
    format!("{y:04}-{mo:02}-{d:02} {h:02}:{mi:02}")
}

pub fn group_key(name: &str) -> String {
    name.to_lowercase()
}

impl Data {
    pub fn new(cfg: store::Settings) -> Data {
        let is_admin = sys::is_admin();
        let mut d = Data::new_inner(cfg, is_admin);
        d.gpus = gpu::adapters()
            .into_iter()
            .map(|a| GpuState { adapter: a, util: 0.0, ded_used: 0, shr_used: 0, temp: None, series: GpuSeries::default() })
            .collect();
        d
    }

    fn new_inner(cfg: store::Settings, is_admin: bool) -> Data {
        Data {
            sys: System::new().expect("sysinfo : impossible d'ouvrir la lecture système"),
            nets: Networks::new_with_refreshed_list().expect("interfaces réseau : impossible de les lister"),
            procs: vec![],
            ema: HashMap::new(),
            svcs: vec![],
            svc_pids: HashMap::new(),
            startup: vec![],
            hist: vec![],
            series: Series::default(),
            rules: cfg.rules.clone(),
            rule_cnt: HashMap::new(),
            acc: HistAcc::default(),
            cfg,
            perf: perf::Perf::new(),
            sample: perf::Sample::default(),
            sysinfo: perf::static_info(),
            meminfo: perf::MemInfo::default(),
            res: ResCache::new(),
            cpu_total: 0.0,
            mem_pct: 0.0,
            ticks: 0,
            prev: Instant::now(),
            is_admin,
            efficiency: Default::default(),
            suspended: Default::default(),
            disk_total: 0,
            gpus: vec![],
            disks: vec![],
            nics: vec![],
            user_cache: HashMap::new(),
            want_gpu_temp: false,
            hidden: false,
            cpu_times: None,
            dpc_pct: 0.0,
            intr_pct: 0.0,
            hung: vec![],
            watch: Default::default(),
        }
    }

    pub fn load_startup(&mut self) {
        self.startup = startup::list();
    }

    pub fn load_history(&mut self) {
        self.hist = store::read_history(3000);
    }

    /// Un tick de mise à jour. Renvoie les messages des règles (affichés par l'interface).
    pub fn refresh(&mut self) -> Vec<String> {
        let dt = self.prev.elapsed().as_secs_f64().clamp(0.3, 5.0);
        self.prev = Instant::now();
        // seconds this tick stands for: 1 while the window is shown, ~5 in the tray (rules and history count seconds, not ticks)
        let step = dt.round().max(1.0) as u32;
        self.ticks += 1;
        let first = self.ticks == 1; // la première mesure de sysinfo est imprécise : non dessinée
        self.sys.refresh_cpu_usage();
        self.sys.refresh_memory();
        let kind = ProcessRefreshKind::nothing()
            .with_cpu()
            .with_memory()
            .with_disk_usage()
            .with_exe(UpdateKind::OnlyIfNotSet)
            .with_cmd(UpdateKind::OnlyIfNotSet);
        self.sys.refresh_processes_specifics(ProcessesToUpdate::All, true, kind);
        self.nets.refresh(true);
        // the first minutes of the session: what each startup program costs (bootcost.rs), measured whether the window is open or not
        if sysinfo::System::uptime().is_ok_and(|u| u < 600) {
            if self.startup.is_empty() { self.load_startup(); }
            let wanted: std::collections::HashSet<String> = self.startup.iter().filter_map(|s| s.exe_name()).collect();
            crate::bootcost::sample(&self.sys, &wanted);
        }

        self.cpu_total = if first { 0.0 } else { self.sys.global_cpu_usage() };
        let (used, total) = (self.sys.used_memory(), self.sys.total_memory().max(1));
        self.mem_pct = (100.0 * used as f64 / total as f64) as f32;
        let cores = self.sys.cpus().len().max(1) as f32;
        let cur: HashMap<u32, f32> = self.sys.processes().values().map(|p| (p.pid().as_u32(), p.cpu_usage() / cores)).collect();
        self.ema.retain(|k, _| cur.contains_key(k));
        for (k, v) in &cur {
            let e = self.ema.entry(*k).or_insert(*v);
            *e += EMA * (*v - *e);
        }
        self.sample = self.perf.as_mut().map(|p| p.sample()).unwrap_or_default();
        self.meminfo = perf::mem_info();
        crate::boost::auto_purge_tick(self.sys.total_memory(), self.sample.mem_free, self.sample.mem_standby);
        let now = sys::cpu_times();
        if let (Some(a), Some(b)) = (self.cpu_times, now) {
            (self.dpc_pct, self.intr_pct) = sys::dpc_share(a, b);
        }
        self.cpu_times = now;
        if !self.hidden {
            self.hung = sys::hung_windows();
        }
        if (!self.hidden && self.want_gpu_temp) || self.cfg.gpu_temp_always {
            for g in self.gpus.iter_mut() {
                g.temp = gpu::temperature(g.adapter.luid);
            }
        } else {
            for g in self.gpus.iter_mut() {
                g.temp = None;
            }
        }
        if self.ticks % 30 == 1 {
            self.disk_total = disk_capacity();
        }
        if !self.hidden && self.ticks % 5 == 1 {
            self.svcs = sys::services();
            self.svc_pids.clear();
            for s in self.svcs.iter().filter(|s| s.pid != 0) {
                self.svc_pids.entry(s.pid).or_default().push(s.name.clone());
            }
        }
        let titles = if !self.hidden && self.ticks % 2 == 1 { Some(sys::window_titles()) } else { None };

        let old_titles: HashMap<u32, String> = self.procs.iter().filter_map(|p| p.title.clone().map(|t| (p.pid, t))).collect();
        let user_cache = &mut self.user_cache;
        let procs: Vec<Proc> = self
            .sys
            .processes()
            .values()
            .map(|p| {
                let pid = p.pid().as_u32();
                let d = p.disk_usage();
                Proc {
                    pid,
                    ppid: p.parent().map_or(0, |x| x.as_u32()),
                    name: p.name().to_string_lossy().into_owned(),
                    exe: p.exe().map(|e| e.display().to_string()).filter(|e| !e.is_empty()),
                    cpu: cur.get(&pid).copied().unwrap_or(0.0),
                    avg: self.ema.get(&pid).copied().unwrap_or(0.0),
                    mem: p.memory(),
                    disk: if first { 0.0 } else { (d.read_bytes + d.written_bytes) as f64 / dt },
                    gpu: self.sample.gpu_by_pid.get(&pid).copied().unwrap_or(0.0),
                    user: user_cache.entry(pid).or_insert_with(|| sys::process_user(pid).unwrap_or_else(|| "SYSTÈME".into())).clone(),
                    title: match &titles {
                        Some(t) => t.get(&pid).cloned(),
                        None => old_titles.get(&pid).cloned(),
                    },
                }
            })
            .collect();
        self.procs = procs;
        self.user_cache.retain(|k, _| cur.contains_key(k));
        self.efficiency.retain(|p| cur.contains_key(p));
        self.suspended.retain(|p| cur.contains_key(p));

        let (rx, tx) = self.sample.net.as_ref().map_or_else(
            || {
                let r = self.nets.iter().fold((0u64, 0u64), |a, (_, n)| (a.0 + n.received(), a.1 + n.transmitted()));
                (r.0 as f64 / dt, r.1 as f64 / dt)
            },
            |n| (n.rx, n.tx),
        );
        let per_core: Vec<f32> = self.sys.cpus().iter().map(|c| c.usage()).collect();
        if !first {
            let s = &mut self.series;
            push(&mut s.cpu, self.cpu_total);
            push(&mut s.mem, self.mem_pct);
            push(&mut s.disk, self.sample.disk_active);
            push(&mut s.rd, (self.sample.disk_read / 1_048_576.0) as f32);
            push(&mut s.wr, (self.sample.disk_write / 1_048_576.0) as f32);
            push(&mut s.rx, (rx * 8.0 / 1000.0) as f32);
            push(&mut s.tx, (tx * 8.0 / 1000.0) as f32);
            push(&mut s.gpu, self.sample.gpu_total);
            let _ = &s;
            s.cores.resize_with(per_core.len(), VecDeque::new);
            for (q, v) in s.cores.iter_mut().zip(per_core) {
                push(q, v);
            }
        }

        if !first {
            for g in self.gpus.iter_mut() {
                let smp = self.sample.gpus.get(&g.adapter.luid).cloned().unwrap_or_default();
                let ty = |k: &str| smp.types.get(k).copied().unwrap_or(0.0);
                g.util = smp.total;
                g.ded_used = smp.ded;
                g.shr_used = smp.shr;
                let s = &mut g.series;
                push(&mut s.total, smp.total);
                push(&mut s.g3d, ty("3D"));
                push(&mut s.gcopy, ty("Copy"));
                push(&mut s.genc, ty("VideoEncode"));
                push(&mut s.gdec, ty("VideoDecode"));
                push(&mut s.ded, (smp.ded >> 20) as f32);
                push(&mut s.shr, (smp.shr >> 20) as f32);
            }
            for ds in &self.sample.disks {
                let i = match self.disks.iter().position(|d| d.number == ds.number) {
                    Some(i) => i,
                    None => {
                        self.disks.push(DiskState {
                            number: ds.number,
                            letters: ds.letters.clone(),
                            formatted: volumes_total(&ds.letters),
                            active: 0.0,
                            rd: 0.0,
                            wr: 0.0,
                            ms: 0.0,
                            s_active: Default::default(),
                            s_rd: Default::default(),
                            s_wr: Default::default(),
                        });
                        self.disks.len() - 1
                    }
                };
                let d = &mut self.disks[i];
                (d.letters, d.active, d.rd, d.wr, d.ms) = (ds.letters.clone(), ds.active, ds.rd, ds.wr, ds.ms);
                push(&mut d.s_active, ds.active);
                push(&mut d.s_rd, (ds.rd / 1_048_576.0) as f32);
                push(&mut d.s_wr, (ds.wr / 1_048_576.0) as f32);
            }
            self.disks.sort_by_key(|d| d.number);
            for n in &self.sample.nics {
                let i = match self.nics.iter().position(|x| x.name == n.name) {
                    Some(i) => i,
                    None => {
                        self.nics.push(NicState { name: n.name.clone(), rx: 0.0, tx: 0.0, bw: 0.0, s_rx: Default::default(), s_tx: Default::default() });
                        self.nics.len() - 1
                    }
                };
                let x = &mut self.nics[i];
                (x.rx, x.tx, x.bw) = (n.rx, n.tx, n.bw);
                push(&mut x.s_rx, (n.rx * 8.0 / 1000.0) as f32);
                push(&mut x.s_tx, (n.tx * 8.0 / 1000.0) as f32);
            }
            // adaptateurs disparus des compteurs (câble débranché, Wi-Fi coupé) : retirés
            let alive: std::collections::HashSet<&String> = self.sample.nics.iter().map(|n| &n.name).collect();
            self.nics.retain(|n| alive.contains(&n.name));
        }

        let mut notes: Vec<String> = vec![];
        for ri in 0..self.rules.len() {
            let rule = self.rules[ri].clone();
            for p in self.procs.iter().filter(|p| rule.proc == "*" || p.name.to_lowercase() == rule.proc) {
                if p.cpu > rule.cpu && !CRITICAL.contains(&p.name.to_lowercase().as_str()) {
                    let c = self.rule_cnt.entry((ri, p.pid)).or_insert(0);
                    *c += step;
                    if *c >= rule.secs {
                        *c = 0;
                        match rule.act {
                            RuleAct::Lower => {
                                if sys::priority_name(p.pid) != sys::PRIORITIES[1].0 && sys::set_priority(p.pid, sys::PRIORITIES[1].1) {
                                    notes.push(format!("Règle : « {} » (PID {}) a utilisé plus de {:.0} % du CPU — priorité abaissée", p.name, p.pid, rule.cpu));
                                    self.rules[ri].hits += 1;
                                }
                            }
                            RuleAct::Notify => {
                                notes.push(format!("« {} » (PID {}) utilise plus de {:.0} % du CPU depuis {} s", p.name, p.pid, rule.cpu, rule.secs));
                                self.rules[ri].hits += 1;
                            }
                        }
                    }
                } else {
                    self.rule_cnt.remove(&(ri, p.pid));
                }
            }
        }
        self.rule_cnt.retain(|(_, pid), _| cur.contains_key(pid));

        if !first {
            crate::store::refresh_external(&mut self.cfg); // réglé dans l'application Oxyde pendant que ce programme tourne
            let vals = [self.cpu_total, self.sample.gpu_total, self.mem_pct];
            for r in self.watch.feed(Instant::now(), vals, &self.cfg.limits) {
                notes.push(self.alert_text(r, vals[r.idx()]));
            }
        }

        if !first {
            let io = ((self.sample.disk_read + self.sample.disk_write) / 1024.0) as f32;
            let top = if self.acc.n + step >= 60 { self.top_consumer() } else { String::new() };
            let a = &mut self.acc;
            let w = step as f32; // weighted by the seconds the sample covers: the averages stay per second
            (a.n, a.cpu, a.mem, a.disk, a.net) = (a.n + step, a.cpu + self.cpu_total * w, a.mem + self.mem_pct * w, a.disk + io * w, a.net + ((rx + tx) / 1024.0) as f32 * w);
            if a.n >= 60 {
                let n = a.n as f32;
                store::append_history(&format!("{};{:.0};{:.0};{:.0};{:.0};{}", timestamp(), a.cpu / n, a.mem / n, a.disk / n, a.net / n, top));
                self.acc = HistAcc::default();
            }
        }
        notes
    }

    /// Texte de l'alerte, avec le processus le plus gourmand pour la ressource.
    fn alert_text(&self, r: alert::Res, v: f32) -> String {
        let top = match r {
            alert::Res::Cpu => alert::top_by(self.procs.iter().map(|p| (p.name.clone(), p.cpu as f64))).map(|(n, x)| format!("{n} ({x:.0} %)")),
            alert::Res::Gpu => alert::top_by(self.procs.iter().map(|p| (p.name.clone(), p.gpu as f64))).map(|(n, x)| format!("{n} ({x:.0} %)")),
            alert::Res::Ram => alert::top_by(self.procs.iter().map(|p| (p.name.clone(), p.mem as f64))).map(|(n, x)| format!("{n} ({} Go)", crate::model::dec(x / 1_073_741_824.0, 1))),
        };
        let mut t = format!("{} : {v:.0} % depuis plus de {} s.", r.name(), alert::HOLD.as_secs());
        if let Some(top) = top {
            t += &format!(" Processus le plus gourmand : {top}.");
        }
        t
    }

    /// Plus gros consommateur CPU (moyenne 30 s) : « nom (N%) ».
    fn top_consumer(&self) -> String {
        let mut g: HashMap<String, (String, f32)> = HashMap::new();
        for p in &self.procs {
            let e = g.entry(group_key(&p.name)).or_insert((p.name.clone(), 0.0));
            e.1 += p.avg;
        }
        g.into_values().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(String::new(), |(n, v)| format!("{n} ({v:.0}%)"))
    }

    /// Pistes « ce qui ralentit » selon les données actuelles.
    pub fn hints(&self) -> Vec<String> {
        let mut out = vec![];
        let mut groups: HashMap<String, Vec<&Proc>> = HashMap::new();
        for p in &self.procs {
            groups.entry(group_key(&p.name)).or_default().push(p);
        }
        let disp = |g: &[&Proc]| if g.len() > 1 { format!("{} ({} élém.)", g[0].name, g.len()) } else { g[0].name.clone() };
        let avg = |g: &Vec<&Proc>| g.iter().map(|p| p.avg).sum::<f32>();
        let mut gs: Vec<&Vec<&Proc>> = groups.values().collect();
        gs.sort_by(|a, b| avg(b).total_cmp(&avg(a)));
        for g in gs.iter().take(3) {
            let (a, now): (f32, f32) = (avg(g), g.iter().map(|p| p.cpu).sum());
            if a >= 8.0 {
                let mut t = format!("« {} » occupe le processeur\nEn moyenne {a:.0} % sur les 30 dernières secondes (actuellement {now:.0} %).", disp(g));
                if g[0].name.eq_ignore_ascii_case("svchost.exe") {
                    let top = g.iter().max_by(|x, y| x.avg.total_cmp(&y.avg)).unwrap();
                    if let Some(s) = self.svc_pids.get(&top.pid) {
                        t += &format!(" Le svchost le plus actif (PID {}) héberge les services : {}.", top.pid, s.iter().take(5).cloned().collect::<Vec<_>>().join(", "));
                    }
                }
                out.push(t);
            }
        }
        if self.mem_pct >= 80.0 {
            gs.sort_by_key(|g| std::cmp::Reverse(g.iter().map(|p| p.mem).sum::<u64>()));
            let top: Vec<String> = gs.iter().take(3).map(|g| format!("{} — {}", disp(g), crate::ui::fmt_mem(g.iter().map(|p| p.mem).sum()))).collect();
            out.push(format!("La mémoire est utilisée à {:.0} %\nPlus gros consommateurs : {}.", self.mem_pct, top.join("; ")));
        }
        let io = self.sample.disk_read + self.sample.disk_write;
        if io > 150.0 * 1_048_576.0 || self.sample.disk_active > 90.0 {
            out.push(format!("Le disque est très sollicité\nOccupé à {:.0} % (lecture + écriture {:.0} Mo/s).", self.sample.disk_active, io / 1_048_576.0));
        }
        if self.cpu_total > 90.0 {
            out.push("Le processeur est presque saturé\nTriez les processus par CPU pour trouver le responsable.".into());
        }
        for (pid, title) in &self.hung {
            let name = self.procs.iter().find(|p| p.pid == *pid).map_or_else(|| format!("PID {pid}"), |p| p.name.clone());
            out.push(format!("« {title} » ne répond pas\n{name} : la fenêtre est bloquée. Patientez ou terminez la tâche dans la page « Processus »."));
        }
        let drv = self.dpc_pct + self.intr_pct;
        if drv >= 5.0 {
            out.push(format!("Les pilotes ont pris {} % du temps processeur\nDPC {} %, interruptions {} % ; la normale est inférieure à 2 %. C'est le symptôme d'un « pilote qui ralentit le système » : son qui grésille, souris saccadée, images perdues. Les coupables habituels sont les pilotes Wi-Fi/réseau, audio, graphique ou USB : mettez-les à jour ou désactivez-les un par un dans le Gestionnaire de périphériques.", crate::model::dec(drv as f64, 1), crate::model::dec(self.dpc_pct as f64, 1), crate::model::dec(self.intr_pct as f64, 1)));
        }
        if self.sample.disk_ms > 50.0 && self.sample.disk_active > 50.0 {
            out.push(format!("Le disque répond lentement\n{:.0} ms par requête avec {:.0} % d'activité (un SSD répond normalement en quelques ms). Sur un disque dur, les programmes et les jeux se chargent lentement ; sur un SSD, vérifiez son état de santé et l'espace libre.", self.sample.disk_ms, self.sample.disk_active));
        }
        let total = self.sys.total_memory();
        if crate::boost::memory_starved(total, self.sample.mem_free, self.sample.mem_standby) {
            out.push(format!("Presque plus de mémoire libre\nIl reste {} et le cache (standby) occupe {}. Dans les jeux, cela provoque des saccades : activez « Vider le cache mémoire » dans la page « Accélération » (sans risque, automatique).", crate::ui::fmt_mem(self.sample.mem_free), crate::ui::fmt_mem(self.sample.mem_standby)));
        }
        if out.is_empty() {
            out.push("Tout va bien\nAucun processus ne consomme sensiblement plus que d'habitude.".into());
        }
        if self.cpu_times.is_some() && drv < 5.0 {
            out.push(format!("Pilotes normaux\nDPC {} %, interruptions {} % du temps processeur.", crate::model::dec(self.dpc_pct as f64, 1), crate::model::dec(self.intr_pct as f64, 1)));
        }
        out
    }

    /// Démarrage de Windows pour la page « Ce qui ralentit » (le journal n'est lisible qu'en administrateur).
    pub fn boot_view(&self) -> Option<BootView> {
        if self.is_admin { boot_view(crate::startup::boot_log()) } else { None }
    }
}

/// Dernier démarrage de Windows et ce qui l'a ralenti, déjà formaté pour l'affichage (journal Diagnostics-Performance).
#[derive(Debug, PartialEq)]
pub struct BootView {
    /// Durée totale du dernier démarrage, « 41 s ».
    pub total: String,
    /// Date du dernier démarrage, « 2026-11-20 08:15 ».
    pub date: String,
    /// Durée jusqu'au bureau, « 15 s ».
    pub desktop: String,
    /// Démarrages précédents : (date, durée), les plus récents d'abord (4 au plus).
    pub previous: Vec<(String, String)>,
    /// Applications les plus lentes : (nom, secondes ajoutées « +2,1 s »), 5 au plus.
    pub slow: Vec<(String, String)>,
}

pub fn boot_view(log: &crate::startup::BootLog) -> Option<BootView> {
    let s = |ms: u32| format!("{} s", crate::model::dec(ms as f64 / 1000.0, 0));
    let first = log.boots.first()?;
    Some(BootView {
        total: s(first.1),
        date: first.0.clone(),
        desktop: s(first.2),
        previous: log.boots.iter().skip(1).take(4).map(|b| (b.0.clone(), s(b.1))).collect(),
        slow: log.slow.iter().take(5).map(|x| (if x.1.is_empty() { x.0.clone() } else { x.1.clone() }, format!("+{} s", crate::model::dec(x.2 as f64 / 1000.0, 1)))).collect(),
    })
}

#[cfg(test)]
mod boot_tests {
    #[test]
    fn boot_view_is_structured() {
        let mut log = crate::startup::BootLog::default();
        assert_eq!(super::boot_view(&log), None);
        log.boots = vec![("2026-11-20 08:15".into(), 41_000, 15_000), ("2026-11-19 09:00".into(), 52_400, 18_000)];
        log.slow = vec![("onedrive.exe".into(), "Microsoft OneDrive".into(), 2100), ("x.exe".into(), String::new(), 900)];
        let v = super::boot_view(&log).unwrap();
        assert_eq!((v.total.as_str(), v.date.as_str(), v.desktop.as_str()), ("41 s", "2026-11-20 08:15", "15 s"));
        assert_eq!(v.previous, vec![("2026-11-19 09:00".to_string(), "52 s".to_string())]);
        assert_eq!(v.slow, vec![("Microsoft OneDrive".to_string(), "+2,1 s".to_string()), ("x.exe".to_string(), "+0,9 s".to_string())]);
    }
}

/// Taille des volumes formatés par lettre (« C: D: »), en octets.
fn volumes_total(letters: &str) -> u64 {
    use sysinfo::Disks;
    let Ok(disks) = Disks::new_with_refreshed_list() else { return 0 };
    let mut sum = 0;
    for l in letters.split_whitespace() {
        sum += (&disks).into_iter().find(|x| x.mount_point().to_string_lossy().to_uppercase().starts_with(&l.to_uppercase())).map_or(0, |x| x.total_space());
    }
    sum
}

/// Taille du disque système, en octets.
fn disk_capacity() -> u64 {
    use sysinfo::Disks;
    Disks::new_with_refreshed_list()
        .map(|d| (&d).into_iter().find(|x| x.mount_point().to_string_lossy().to_uppercase().starts_with("C:")).map_or(0, |x| x.total_space()))
        .unwrap_or(0)
}

pub fn process_cmd(d: &Data, pid: u32) -> String {
    d.sys.process(Pid::from_u32(pid)).map(|p| p.cmd().iter().map(|a| a.to_string_lossy().into_owned()).collect::<Vec<_>>().join(" ")).unwrap_or_default()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn series_keeps_only_cap_points() {
        let mut q = VecDeque::new();
        for i in 0..(CAP + 30) {
            push(&mut q, i as f32);
        }
        assert_eq!(q.len(), CAP);
        assert_eq!(*q.front().unwrap(), 30.0);
    }

    #[test]
    fn refresh_fills_processes_and_series() {
        let mut d = Data::new(store::Settings::default());
        d.refresh();
        std::thread::sleep(std::time::Duration::from_millis(1200));
        d.refresh();
        assert!(d.procs.len() > 20);
        assert!(d.procs.iter().any(|p| p.pid == std::process::id()));
        assert_eq!(d.series.cpu.len(), 1); // la première mesure est écartée
        assert!(d.meminfo.processes > 0);
        assert!(!d.hints().is_empty());
    }
}

/// Une remarque de « Ce qui ralentit » : (gravité, titre, détail). Le texte de `hints()` est « titre\ndétail ».
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Tone {
    Ok,
    Warn,
}

pub fn split_hint(h: &str) -> (Tone, &str, &str) {
    let (title, detail) = h.split_once('\n').unwrap_or((h, ""));
    let t = title.to_lowercase();
    let tone = if t.starts_with("tout va bien") || t.contains("normaux") {
        Tone::Ok
    } else {
        Tone::Warn
    };
    (tone, title, detail)
}
