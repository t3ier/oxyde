//! Le journal (pages de progression et de résultat).
use super::*;

pub(super) const J_MOD_H: f32 = H_CONTROL as f32;
pub(super) const J_STEP_H: f32 = H_ROW_S as f32;

/// Le mot qui dit où en est une ligne du journal.
pub(super) fn j_verb(i: usize, enable: bool, st: St) -> &'static str {
    let gone = i >= PLUGINS.len(); // Oxyde lui-même et le module retiré sont supprimés, jamais activés
    match (st, gone, enable) {
        (St::Todo, ..) => "En attente",
        (St::Run, true, _) => "Suppression…",
        (St::Run, _, true) => "Installation…",
        (St::Run, _, false) => if PLUGINS[i].module { "Annulation…" } else { "Désinstallation…" },
        (St::Done, true, _) => "Supprimé",
        (St::Done, _, true) => "Installé",
        (St::Done, _, false) => if PLUGINS[i].module { "Annulé" } else { "Désinstallé" },
        (St::Fail, ..) => "Échec",
        (St::Skip, ..) => "",
    }
}

/// Chaque module du travail avec chacune de ses vraies étapes : faite (cochée, avec sa durée), en cours, en attente. `follow`
/// garde l'étape en cours à l'écran ; la page de résultat laisse le défilement à l'utilisateur.
pub(super) unsafe fn draw_journal(ui: &Ui, area: Box4, follow: bool) {
    enum R<'a> {
        Module(&'a ModRec),
        Step(&'a StepRec),
        Err(&'a str),
    }
    let mods = progress::snapshot();
    let w = area[2] - area[0];
    let mut rows: Vec<(f32, f32, R)> = Vec::new();
    let (mut y, mut focus) = (0.0f32, None::<(f32, f32)>);
    for (k, m) in mods.iter().enumerate() {
        if k > 0 {
            y += 8.0;
        }
        if m.st == St::Run {
            focus = Some((y, J_MOD_H));
        }
        rows.push((y, J_MOD_H, R::Module(m)));
        y += J_MOD_H;
        for st in m.steps.iter().filter(|s| s.st != St::Skip) {
            if st.st == St::Run {
                focus = Some((y, J_STEP_H));
            }
            rows.push((y, J_STEP_H, R::Step(st)));
            y += J_STEP_H;
        }
        if let Some(e) = &m.error {
            let h = ui.measure(e, BODY, w - 56.0) + 8.0;
            rows.push((y, h, R::Err(e)));
            y += h;
        }
    }
    let view_h = area[3] - area[1];
    let max = (y - view_h).max(0.0);
    JMAX.set(max);
    let mut sc = JSCROLL.get();
    if JFAIL.replace(false)
        && let Some((fy, ..)) = rows.iter().find(|(_, _, r)| matches!(r, R::Module(m) if m.st == St::Fail)) {
            sc = *fy;
        }
    if let (true, Some((fy, fh))) = (follow, focus) {
        if fy + fh + 16.0 > sc + view_h {
            sc = fy + fh + 16.0 - view_h;
        }
        if fy < sc {
            sc = fy;
        }
    }
    let sc = sc.clamp(0.0, max);
    JSCROLL.set(sc);
    ui.clip(area);
    for (ry, rh, r) in &rows {
        let top = area[1] + ry - sc;
        if top + rh < area[1] || top > area[3] {
            continue;
        }
        match r {
            R::Module(m) => {
                let b = [area[0], top, area[2] - 12.0, top + J_MOD_H];
                ui.round(b, R_CONTROL as f32, oxyde_common::style::card(), design::bord());
                let (glyph, c) = match m.st {
                    St::Todo | St::Skip => (icon::PENDING, design::discret()),
                    St::Run => (icon::PLAY, design::repere()),
                    St::Done => (icon::CHECK, design::succes()),
                    St::Fail => (icon::CLOSE, design::erreur()),
                };
                ui.glyph(glyph, [b[0] + 10.0, b[1], b[0] + 30.0, b[3]], 14, c);
                ui.text(row_name(m.idx), [b[0] + 38.0, b[1], b[2] - 200.0, b[3]], BODY, design::texte(), T_L);
                let wc = match m.st {
                    St::Fail => design::erreur(),
                    St::Done => design::texte(),
                    St::Run => design::texte(),
                    _ => design::atone(),
                };
                ui.text(j_verb(m.idx, m.enable, m.st), [b[2] - 200.0, b[1], b[2] - 84.0, b[3]], BODY, wc, T_R);
                if let Some(d) = m.elapsed() {
                    ui.text(&progress::fmt_duration(d), [b[2] - 80.0, b[1], b[2] - 12.0, b[3]], CAPTION, design::atone(), T_R);
                }
            }
            R::Step(st) => {
                let b = [area[0], top, area[2] - 12.0, top + J_STEP_H];
                let (glyph, c, lc, t) = match st.st {
                    St::Done => (icon::CHECK, design::succes(), design::texte_2(), FILE_TEXT),
                    St::Run => (icon::PLAY, design::repere(), design::texte(), FILE_TEXT),
                    St::Fail => (icon::CLOSE, design::erreur(), design::erreur(), FILE_TEXT),
                    _ => (icon::PENDING, design::discret(), design::atone(), FILE_TEXT),
                };
                ui.glyph(glyph, [b[0] + 24.0, b[1], b[0] + 40.0, b[3]], 12, c);
                ui.text(&st.label, [b[0] + 48.0, b[1], b[2] - 96.0, b[3]], t, lc, T_L);
                let d = st.dur.or_else(|| st.t0.filter(|_| st.st == St::Run).map(|t| t.elapsed()));
                if let Some(d) = d {
                    ui.text(&progress::fmt_duration(d), [b[2] - 80.0, b[1], b[2] - 12.0, b[3]], CAPTION, design::atone(), T_R);
                }
            }
            R::Err(e) => {
                ui.text(e, [area[0] + 48.0, top + 2.0, area[2] - 20.0, top + rh], BODY, design::erreur(), T_WRAP);
            }
        }
    }
    ui.unclip();
    scrollbar(ui, [area[0], area[1], area[2] + 4.0, area[3]], sc, max);
}

pub(super) unsafe fn page_working(f: &mut Frame, x0: f32, x1: f32, w: f32, h: f32) -> f32 {
    let ui = f.ui;
    let _ = w;
    let all = REMOVING_ALL.get();
    let mut y = BAR_H + PAD;
    f.ui.text(if all { "Suppression d'Oxyde" } else { "Modification en cours" }, [x0, y, x1, y + 28.0], design::TITLE, design::texte(), T_L);
    y += 28.0 + 2.0;
    ui.text("Gardez la fenêtre ouverte. L'écran peut clignoter pendant le remplacement.", [x0, y, x1, y + 20.0], BODY, design::texte_2(), T_L);
    y += 20.0 + 20.0;
    let prog = progress::snapshot();
    let n = prog.len();
    let cur = prog.iter().find(|m| m.st == St::Run);
    let done_n = prog.iter().filter(|m| matches!(m.st, St::Done | St::Fail)).count();
    let bar = [x0, y + 28.0, x1, y + 34.0];
    ui.round(bar, design::R_TRACK as f32, design::bord(), design::bord());
    let (now_text, frac) = match cur {
        Some(m) => {
            let live = m.steps.iter().find(|s| s.st == St::Run).map_or("Préparation…", |s| s.label.as_str());
            let total = m.steps.iter().filter(|s| s.st != St::Skip).count().max(1);
            let did = m.steps.iter().filter(|s| s.st == St::Done).count();
            let fr = ((done_n as f32 + (did as f32 + 0.5) / total as f32) / n as f32).min(0.99);
            let verb = if m.idx >= PLUGINS.len() { "Suppression" } else if m.enable { "Installation" } else if PLUGINS[m.idx].module { "Annulation" } else { "Désinstallation" };
            (format!("{verb} de {} : {live}  ({} / {n})", row_name(m.idx), done_n + 1), Some(fr))
        }
        None if n > 0 && done_n == n => ("Terminé".to_string(), Some(1.0)),
        None => {
            // rien d'annoncé encore : un segment parcourt la piste
            let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 1400) as f32 / 1400.0;
            let (a, b) = ((-0.3 + 1.3 * t).max(0.0), (1.3 * t).min(1.0));
            let bw = bar[2] - bar[0];
            ui.round([bar[0] + bw * a, bar[1], bar[0] + bw * b, bar[3]], design::R_TRACK as f32, design::repere(), design::repere());
            (if all { "Rétablissement des éléments d'origine de Windows…".to_string() } else { "Préparation…".to_string() }, None)
        }
    };
    if let Some(fr) = frac {
        ui.round([bar[0], bar[1], bar[0] + (bar[2] - bar[0]) * fr, bar[3]], design::R_TRACK as f32, design::repere(), design::repere());
        ui.text(&format!("{} %", (fr * 100.0) as u32), [x1 - 60.0, y, x1, y + 22.0], BODY, design::texte(), T_R);
    }
    ui.text(&now_text, [x0, y, x1 - 64.0, y + 22.0], BODY, design::texte(), T_L);
    y += 34.0 + 20.0;
    draw_journal(ui, [x0, y, x1 - 4.0, h - PAD], true);
    0.0
}

pub(super) unsafe fn page_done(f: &mut Frame, x0: f32, x1: f32, w: f32, h: f32) -> f32 {
    let ui = f.ui;
    let _ = w;
    let (msg, ok) = MSG.lock_safe().clone();
    let all = REMOVING_ALL.get();
    let y = BAR_H + PAD;
    let c = [x0, y, x0 + 44.0, y + 44.0];
    let (fg, bg) = if ok { (design::succes(), design::succes_doux()) } else { (design::erreur(), design::erreur_doux()) };
    ui.round(c, R_PILL_I, bg, bg);
    ui.glyph(if ok { icon::CHECK } else { icon::CLOSE }, c, 18, fg);
    let head = match (ok, all) {
        (true, true) => "Oxyde a été supprimé",
        (true, false) => "Les modifications sont terminées",
        (false, _) => "Terminé, mais tout n'a pas fonctionné",
    };
    ui.text(head, [c[2] + 14.0, y, x1, y + 26.0], TITLE, design::texte(), T_L);
    let sub = if !ok {
        "L'erreur est dans le journal ci-dessous ; le reste est appliqué."
    } else if all {
        "Windows Search, le Gestionnaire des tâches d'origine et la barre des tâches sont rétablis."
    } else {
        "Les modules sont déjà en cours d'exécution. Aucun redémarrage n'est nécessaire."
    };
    ui.text(sub, [c[2] + 14.0, y + 26.0, x1, y + 46.0], BODY, design::texte_2(), T_L);
    let by = h - PAD - BTN_H;
    let mh = if msg.is_empty() { 0.0 } else { ui.measure(&msg, BODY, x1 - x0).min(60.0) + 12.0 };
    draw_journal(ui, [x0, y + 44.0 + 20.0, x1 - 4.0, by - 12.0 - mh], false);
    if !msg.is_empty() {
        ui.text(&msg, [x0, by - 12.0 - mh + 4.0, x1, by - 12.0], BODY, if ok { design::texte_2() } else { design::erreur() }, T_WRAP | DT_END_ELLIPSIS);
    }
    let wf = f.btn_w("Fermer", false).max(110.0);
    f.button([x1 - wf, by, x1, by + BTN_H], "Fermer", Btn::Primary, false, true, Rc::new(|_| unsafe {
        DestroyWindow(main_hwnd());
    }));
    if !all {
        let wa = f.btn_w("Accueil", false).max(110.0);
        f.button([x1 - wf - 8.0 - wa, by, x1 - wf - 8.0, by + BTN_H], "Accueil", Btn::Secondary, false, true, go_act(Page::Home));
        f.mark_nav();
    }
    0.0
}

pub(super) const R_PILL_I: f32 = 22.0;
