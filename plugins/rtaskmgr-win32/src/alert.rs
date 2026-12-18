//! Alertes de saturation : CPU, GPU ou mémoire au-dessus d'un seuil pendant une durée soutenue.
//! La logique ne lit jamais l'horloge elle-même : l'instant est passé en paramètre (tests déterministes).
use std::time::{Duration, Instant};

pub const HOLD: Duration = Duration::from_secs(10);
pub const COOLDOWN: Duration = Duration::from_secs(300); // antirebond : pas de nouvelle alerte avant 5 min
pub const DEFAULT_PCT: u8 = 90;

/// Détecteur d'une ressource : vrai une fois quand la valeur reste >= au seuil pendant `hold`, puis se tait `cooldown`.
#[derive(Default)]
pub struct Sustained {
    since: Option<Instant>,
    last: Option<Instant>,
}

impl Sustained {
    pub fn feed(&mut self, now: Instant, value: f32, threshold: f32, hold: Duration, cooldown: Duration) -> bool {
        if value < threshold {
            self.since = None;
            return false;
        }
        let since = *self.since.get_or_insert(now);
        if now.saturating_duration_since(since) < hold {
            return false;
        }
        if self.last.is_some_and(|l| now.saturating_duration_since(l) < cooldown) {
            return false;
        }
        self.last = Some(now);
        true
    }

    /// Ressource désactivée : on oublie la montée en cours (l'antirebond reste).
    pub fn reset(&mut self) {
        self.since = None;
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Res {
    Cpu,
    Gpu,
    Ram,
}

impl Res {
    pub const ALL: [Res; 3] = [Res::Cpu, Res::Gpu, Res::Ram];
    pub fn idx(self) -> usize {
        self as usize
    }
    pub fn name(self) -> &'static str {
        match self {
            Res::Cpu => "Le processeur est saturé",
            Res::Gpu => "Le processeur graphique est saturé",
            Res::Ram => "La mémoire est saturée",
        }
    }
}

/// Réglages d'une ressource : interrupteur et seuil en %.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct Limit {
    pub on: bool,
    pub pct: u8,
}

impl Default for Limit {
    fn default() -> Self {
        Limit { on: false, pct: DEFAULT_PCT }
    }
}

pub fn clamp_pct(p: i32) -> u8 {
    p.clamp(50, 100) as u8
}

#[derive(Default)]
pub struct Watch {
    det: [Sustained; 3],
}

impl Watch {
    /// Une mesure par ressource ; renvoie celles qui doivent être signalées maintenant.
    pub fn feed(&mut self, now: Instant, values: [f32; 3], limits: &[Limit; 3]) -> Vec<Res> {
        let mut out = vec![];
        for r in Res::ALL {
            let (rule, i) = (limits[r.idx()], r.idx());
            if !rule.on {
                self.det[i].reset();
            } else if self.det[i].feed(now, values[i], rule.pct as f32, HOLD, COOLDOWN) {
                out.push(r);
            }
        }
        out
    }
}

/// Le processus qui pèse le plus, tous exemplaires du même nom additionnés : (nom, valeur).
pub fn top_by(items: impl Iterator<Item = (String, f64)>) -> Option<(String, f64)> {
    let mut sum: std::collections::HashMap<String, (String, f64)> = Default::default();
    for (name, v) in items {
        sum.entry(name.to_lowercase()).or_insert((name, 0.0)).1 += v;
    }
    sum.into_values().filter(|x| x.1 > 0.0).max_by(|a, b| a.1.total_cmp(&b.1))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(base: Instant, s: u64) -> Instant {
        base + Duration::from_secs(s)
    }

    #[test]
    fn fires_only_after_the_sustained_duration() {
        let t0 = Instant::now();
        let mut d = Sustained::default();
        assert!(!d.feed(t0, 95.0, 90.0, HOLD, COOLDOWN));
        assert!(!d.feed(at(t0, 9), 95.0, 90.0, HOLD, COOLDOWN));
        assert!(d.feed(at(t0, 10), 95.0, 90.0, HOLD, COOLDOWN));
    }

    #[test]
    fn a_dip_below_the_threshold_restarts_the_count() {
        let t0 = Instant::now();
        let mut d = Sustained::default();
        d.feed(t0, 99.0, 90.0, HOLD, COOLDOWN);
        assert!(!d.feed(at(t0, 8), 50.0, 90.0, HOLD, COOLDOWN));
        assert!(!d.feed(at(t0, 12), 99.0, 90.0, HOLD, COOLDOWN));
        assert!(!d.feed(at(t0, 21), 99.0, 90.0, HOLD, COOLDOWN));
        assert!(d.feed(at(t0, 22), 99.0, 90.0, HOLD, COOLDOWN));
    }

    #[test]
    fn debounce_silences_then_allows_again() {
        let t0 = Instant::now();
        let mut d = Sustained::default();
        d.feed(t0, 99.0, 90.0, HOLD, COOLDOWN);
        assert!(d.feed(at(t0, 10), 99.0, 90.0, HOLD, COOLDOWN));
        for s in (11..310).step_by(7) {
            assert!(!d.feed(at(t0, s), 99.0, 90.0, HOLD, COOLDOWN), "silence à {s} s");
        }
        assert!(d.feed(at(t0, 311), 99.0, 90.0, HOLD, COOLDOWN));
    }

    #[test]
    fn threshold_is_inclusive_and_disabled_limits_never_fire() {
        let t0 = Instant::now();
        let mut w = Watch::default();
        let mut limits = [Limit::default(); 3];
        limits[Res::Ram.idx()].on = true;
        let v = [100.0, 100.0, 90.0];
        assert!(w.feed(t0, v, &limits).is_empty());
        assert_eq!(w.feed(at(t0, 10), v, &limits), vec![Res::Ram]);
    }

    #[test]
    fn disabling_forgets_the_ramp() {
        let t0 = Instant::now();
        let mut w = Watch::default();
        let mut limits = [Limit { on: true, pct: 90 }; 3];
        w.feed(t0, [95.0; 3], &limits);
        limits[0].on = false;
        w.feed(at(t0, 5), [95.0; 3], &limits);
        limits[0].on = true;
        assert!(!w.feed(at(t0, 10), [95.0; 3], &limits).contains(&Res::Cpu));
        assert!(w.feed(at(t0, 20), [95.0; 3], &limits).contains(&Res::Cpu));
    }

    #[test]
    fn top_sums_same_name_and_ignores_zero() {
        let items = vec![("a.exe".to_string(), 10.0), ("B.exe".to_string(), 12.0), ("b.exe".to_string(), 5.0), ("z.exe".into(), 0.0)];
        assert_eq!(top_by(items.into_iter()).unwrap().0, "B.exe");
        assert!(top_by(vec![("a".to_string(), 0.0)].into_iter()).is_none());
    }

    #[test]
    fn clamps_threshold() {
        assert_eq!((clamp_pct(10), clamp_pct(75), clamp_pct(300)), (50, 75, 100));
    }
}
