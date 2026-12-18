//! Dessin des pages : volet latéral, bandeau, tableaux, « Performances », « Ce qui ralentit », « Paramètres ».
//! Tout vient de la charte (docs/CHARTE.md) : couleurs `Theme`, crans `design::Type`, jetons `ESP_*` / `R_*` / `H_*`.
use oxyde_common::design::gab::*;
use crate::{app::*, data::*, model::*, ui::*};
use oxyde_common::design::{self as ds, ESP_2, H_ROW_S, ICON_S, R_CARD, R_CONTROL, R_ITEM, R_PILL, SP_1, SP_2, SP_3, SP_4, SP_5, icon};
use std::collections::{HashMap, VecDeque};

/// Ligne de liste : 28 comme l'application Fichiers (TYP-9), texte 12/400, aucun filet entre les lignes.
pub const ROW_H: f64 = H_ROW_S as f64;
pub const NAV_W: f64 = 48.0;
pub const NAV_W_OPEN: f64 = ds::W_SIDEBAR as f64;
/// En-tête du tableau des processus : titre 12/600 sous un pourcentage 20/600 (le tableau des autres pages : `H_HEADER` 32).
pub const H_HEADER_METRICS: i32 = 56;
pub const BAND_H: f64 = ds::H_COMMANDBAR as f64;

/// Série principale d'un graphique sans couleur propre : le texte (anthracite) ; la secondaire est en `atone`, plus fine. Les graphiques de ressources prennent `chart_series(i)`.
pub fn series_main(th: &Theme) -> Rgb {
    th.text
}
pub fn series_second(th: &Theme) -> Rgb {
    th.dim
}

thread_local! {
    /// Where the pointer is (client pixels), for the hover marker of the graphs; set by the window on every move.
    pub static GMOUSE: std::cell::Cell<(i32, i32)> = const { std::cell::Cell::new((-1, -1)) };
    /// The hover tooltip of the graph under the pointer, drawn last by `draw_overlay` so nothing covers it: (text, anchor point).
    static GTIP: std::cell::RefCell<Option<(String, (i32, i32))>> = const { std::cell::RefCell::new(None) };
}

/// The unit that follows the number in a graph's top-right label ("100 %" -> "%", "12 Mo/s" -> "Mo/s").
pub fn unit_of(right: &str) -> &str {
    right.split_once(' ').map_or("", |x| x.1)
}

/// Graphique : cadre arrondi, grille, remplissage doux sous le trait ; la valeur la plus récente est à droite.
/// Le premier trait est épais, les suivants fins.
pub fn draw_graph(g: &G, r: R, series: &[(&VecDeque<f32>, Rgb)], ymax: f32, grid: bool, unit: Option<&str>) {
    let th = g.th;
    let radius = if r.h() < g.sp(G80) { R_ITEM } else { R_CONTROL };
    g.round(r, g.sp(radius), Some(th.panel), Some(th.border));
    g.clip_round(r.inset(1), radius);
    if grid {
        let (cols, rows) = (20, 10);
        let gc = th.panel.lerp(th.border, ds::MIX_GRID);
        for i in 1..cols {
            g.vline(r.l + r.w() * i / cols, r.t, r.b, gc);
        }
        for i in 1..rows {
            g.hline(r.l, r.r, r.t + r.h() * i / rows, gc);
        }
    }
    for (k, (data, color)) in series.iter().enumerate() {
        let n = data.len();
        if n < 2 {
            continue;
        }
        // coordonnées décimales : sur une miniature de 72 px, des pixels entiers faisaient une courbe en escalier
        let pt = |i: usize, v: f32| {
            (
                r.r as f32 - (n - 1 - i) as f32 * r.w() as f32 / (CAP as f32 - 1.0),
                (r.b - 1) as f32 - (v / ymax.max(0.001)).clamp(0.0, 1.0) * (r.h() - 2) as f32,
            )
        };
        let pts: Vec<(f32, f32)> = data.iter().enumerate().map(|(i, &v)| pt(i, v)).collect();
        if k == 0 {
            let mut poly = pts.clone();
            poly.push((pts[n - 1].0, r.b as f32));
            poly.push((pts[0].0, r.b as f32));
            g.polygon_f(&poly, th.panel.lerp(*color, ds::MIX_AREA));
        }
        g.polyline_f(&pts, *color, if k == 0 { g.px(G2 as f64).max(1) as f32 } else { g.px(G1 as f64).max(1) as f32 });
    }
    // under the pointer: a marker on each curve at that second, and a tooltip with the values
    let (mx, my) = GMOUSE.get();
    if let Some(unit) = unit.filter(|_| mx >= r.l && mx <= r.r && my >= r.t && my <= r.b) {
        let n = series.first().map_or(0, |s| s.0.len());
        if n >= 2 {
            // sample index nearest to the pointer (the newest is at the right edge)
            let back = (((r.r - mx) as f32 * (CAP as f32 - 1.0) / r.w().max(1) as f32).round() as usize).min(n - 1);
            let i = n - 1 - back;
            let x = r.r - (back as i32) * r.w() / (CAP as i32 - 1);
            g.vline(x, r.t, r.b, th.border);
            let mut parts = vec![];
            for (data, color) in series.iter() {
                if let Some(&v) = data.get(i.min(data.len().saturating_sub(1))) {
                    let y = r.b - 1 - ((v / ymax.max(0.001)).clamp(0.0, 1.0) * (r.h() - 2) as f32) as i32;
                    g.dot(x, y, g.px(G3 as f64), *color, th.panel);
                    parts.push(if v >= 100.0 { format!("{v:.0} {unit}") } else { format!("{v:.1} {unit}") });
                }
            }
            let ago = back as u32;
            let when = if ago == 0 { "maintenant".to_string() } else { format!("il y a {ago} s") };
            GTIP.with_borrow_mut(|t| *t = Some((format!("{}  ·  {when}", parts.join(" / ")), (x, r.t))));
        }
    }
    g.unclip();
    g.round(r, g.sp(radius), None, Some(th.border)); // la bordure reprend par-dessus la découpe
}

/// Les trois poids de bouton de la charte (34 px) : primaire, secondaire, danger.
#[derive(Clone, Copy, PartialEq)]
pub enum BtnKind {
    Primary,
    Secondary,
}

pub fn btn_kind(b: Btn) -> BtnKind {
    match b {
        Btn::RunTask => BtnKind::Primary,
        _ => BtnKind::Secondary,
    }
}

/// Dessine un bouton ; le glyphe et le libellé suivent le poids (`kind`), l'état (`enabled`, `hover`).
pub fn draw_button(g: &G, r: R, label: &str, glyph: &str, kind: BtnKind, enabled: bool, hover: bool) {
    let th = g.th;
    let (fill, border, fg) = match kind {
        BtnKind::Primary => (if hover { Rgb::from_c(ds::accent_hover()) } else { th.accent }, th.accent, th.on_accent),
        BtnKind::Secondary => (if hover { th.bg_hover } else { th.panel }, th.border, th.text),
    };
    let off = |c: Rgb| c.lerp(th.bg, ds::MIX_OFF); // désactivé : couleurs mélangées à moitié avec le fond
    let (fill, border, fg) = if enabled { (fill, border, fg) } else { (off(fill), off(border), off(fg)) };
    g.round(r, g.sp(R_CONTROL), Some(fill), Some(border));
    let gr = if label.is_empty() { r } else { R::new(r.l + g.sp(SP_3), r.t, r.l + g.sp(SP_3 + ICON_S), r.b) };
    g.glyph(gr, glyph, fg, true);
    if !label.is_empty() {
        g.text(R::new(r.l + g.sp(SP_3 + ICON_S + SP_2), r.t, r.r - g.sp(SP_3), r.b), label, Font::Semibold, fg);
    }
}

const BOOT_NOTE: &str = "Vous pouvez désactiver ces applications dans la page « Démarrage » (colonne « Ralentit le démarrage »).";

/// Hauteur de la carte « Démarrage de Windows » pour une largeur `w` : en-tête, deux lignes, puis les groupes présents.
pub fn boot_card_h(g: &G, v: &BootView, w: i32) -> i32 {
    let mut h = g.sp(SP_3 + G32 + SP_2 + G24 + G24);
    if !v.previous.is_empty() {
        h += g.sp(G28) + v.previous.len() as i32 * g.sp(G24);
    }
    if !v.slow.is_empty() {
        h += g.sp(G28) + v.slow.len() as i32 * g.sp(G24) + g.sp(SP_2) + g.wrap_h(BOOT_NOTE, Font::Small, w - g.sp(SP_4 * G2));
    }
    h + g.sp(SP_3)
}

/// Carte « Démarrage de Windows » : titre et durée totale, lignes étiquette/valeur, démarrages précédents, applications les plus lentes.
pub fn draw_boot_card(g: &G, v: &BootView, r: R) {
    let th = g.th;
    g.round(r, g.sp(R_CARD), Some(th.panel), Some(th.border));
    let (l, rr) = (r.l + g.sp(SP_4), r.r - g.sp(SP_4));
    let top = r.t + g.sp(SP_3);
    let badge = R::new(l, top, l + g.sp(G32), top + g.sp(G32));
    g.round(badge, g.sp(R_PILL), Some(th.hover), None);
    g.glyph(badge, icon::POWER, th.dim, false);
    let head = R::new(badge.r + g.sp(SP_3), top, rr, top + g.sp(G32));
    g.text(head, "Démarrage de Windows", Font::Heading, th.text);
    g.text_right(head, &v.total, Font::Title, th.text);
    let mut y = badge.b + g.sp(SP_2);
    let row = |y: &mut i32, k: &str, val: &str, vc: Rgb| {
        let rw = R::new(l, *y, rr, *y + g.sp(G24));
        g.text(rw, k, Font::Ui, th.dim);
        g.text_right(rw, val, Font::Ui, vc);
        *y += g.sp(G24);
    };
    let group = |y: &mut i32, title: &str| {
        g.hline(l, rr, *y, th.border);
        g.text(R::new(l, *y, rr, *y + g.sp(G28)), title, Font::Semibold, th.text);
        *y += g.sp(G28);
    };
    row(&mut y, "Dernier démarrage", &v.date, th.text);
    row(&mut y, "Jusqu'au bureau", &v.desktop, th.text);
    if !v.previous.is_empty() {
        group(&mut y, "Démarrages précédents");
        for (date, dur) in &v.previous {
            row(&mut y, date, dur, th.text);
        }
    }
    if !v.slow.is_empty() {
        group(&mut y, "Applications les plus lentes");
        for (name, add) in &v.slow {
            row(&mut y, name, add, th.warn);
        }
        y += g.sp(SP_2);
        g.text_wrapped(R::new(l, y, rr, r.b - g.sp(SP_3)), BOOT_NOTE, Font::Small, th.dim);
    }
}

// ---------- sous-modules (voir le titre de chacun) ----------
#[path = "draw/paint.rs"]
mod paint;
#[path = "draw/perf_view.rs"]
mod perf_view;
pub use perf_view::*;

#[cfg(test)]
mod tests {
    use super::*;

    fn nic(name: &str) -> NicState {
        NicState { name: name.into(), rx: 0.0, tx: 0.0, bw: 1e9, s_rx: Default::default(), s_tx: Default::default() }
    }

    fn disk(number: u32, letters: &str) -> DiskState {
        DiskState {
            number,
            letters: letters.into(),
            formatted: 1 << 40,
            active: 0.0,
            rd: 0.0,
            wr: 0.0,
            ms: 0.0,
            s_active: Default::default(),
            s_rd: Default::default(),
            s_wr: Default::default(),
        }
    }

    fn gpu(name: &str, vendor: u32) -> GpuState {
        GpuState {
            adapter: crate::gpu::Adapter { name: name.into(), vendor, luid: (vendor, 0), dedicated: 4 << 30, shared: 8 << 30, dx: "DirectX 12 (FL 12_1)".into(), location: "Bus PCI 0, périphérique 2, fonction 0".into() },
            util: 0.0,
            ded_used: 0,
            shr_used: 0,
            temp: Some(55.0),
            series: Default::default(),
        }
    }

    #[test]
    fn core_grid_fits_or_scrolls() {
        // 4 cœurs : tout tient, sans défilement
        let g = grid_dims(4, 500, 220, 8, 104, 56);
        assert!(g.cols * g.rows >= 4 && g.rows * g.ch + (g.rows - 1) * 8 <= 220 && g.cw >= 104);
        // 16 et 32 cœurs : tiennent encore dans une zone large
        for n in [16, 32] {
            let g = grid_dims(n, 520, 300, 8, 104, 56);
            assert!(g.cols * g.rows >= n as i32 && g.cw >= 104 && g.ch >= 56, "{n}");
        }
        // 64 cœurs dans une zone basse : cellules minimales, la grille déborde et défile
        let g = grid_dims(64, 520, 200, 8, 104, 56);
        assert_eq!(g.ch, 56);
        assert!(g.cols * g.rows >= 64 && g.rows * g.ch > 200);
        // 1 cœur ou zone minuscule : jamais de division par zéro
        let _ = grid_dims(1, 50, 20, 8, 104, 56);
        let _ = grid_dims(0, 0, 0, 8, 104, 56);
    }

    #[test]
    fn several_disks_adapters_and_gpus_get_their_own_items() {
        let mut d = Data::new(crate::store::Settings::default());
        d.disks = vec![disk(0, "C:"), disk(1, "D: E:")];
        d.nics = vec![nic("Intel Wi-Fi 6 AX200"), nic("Realtek PCIe GbE Family Controller"), nic("Qualcomm Wireless 802.11ac")];
        d.gpus = vec![gpu("Intel UHD Graphics", 0x8086), gpu("AMD Radeon RX", 0x1002)];
        let items = perf_items(&d);
        let titles: Vec<&str> = items.iter().map(|i| i.title.as_str()).collect();
        assert_eq!(titles, ["CPU", "Mémoire", "Disque 0 (C:)", "Disque 1 (D: E:)", "Wi-Fi", "Ethernet", "Wi-Fi 2", "GPU 0", "GPU 1"]);
        assert_eq!(perf_kinds(&d).len(), items.len());
        // chaque GPU a ses infos : DirectX, emplacement, température (y compris non NVIDIA)
        let g1 = items.last().unwrap();
        assert!(g1.facts.iter().any(|f| f.0.contains("DirectX") && f.1.contains("12")));
        assert!(g1.facts.iter().any(|f| f.0.contains("mplacement") && f.1.contains("PCI")));
        assert!(g1.line2.contains("55 °C"));
        // le second disque n'est pas le disque système
        let d1 = &items[3];
        assert!(d1.facts.iter().any(|f| f.0.contains("système") && f.1 == "Non"));
        assert_eq!(conn_name("Bluetooth Device (Personal Area Network)"), "Bluetooth");
    }
}
