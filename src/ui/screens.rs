//! Les pages : accueil, module, réglages d'Oxyde, installation.
use super::*;

pub(super) unsafe fn page_home(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    let ui = f.ui;
    y = msg_banner(f, x0, x1, y);
    title_row(f, x0, x1 - 340.0, y, "Accueil");
    let can_on = ready().any(|i| !INSTALLED[i].load(Relaxed));
    let can_off = rows().any(|i| INSTALLED[i].load(Relaxed));
    let (wo, wf) = (f.btn_w("Tout activer", false), f.btn_w("Tout désactiver", false));
    let by = y - 3.0;
    f.button([x1 - wo, by, x1, by + BTN_H], "Tout activer", Btn::Primary, false, can_on, Rc::new(|_| all_on()));
    f.button([x1 - wo - 8.0 - wf, by, x1 - wo - 8.0, by + BTN_H], "Tout désactiver", Btn::Secondary, false, can_off, Rc::new(|_| all_off()));
    y += 34.0;
    let (n_on, n_all) = (rows().filter(|&i| INSTALLED[i].load(Relaxed)).count(), rows().count());
    ui.text(&format!("{n_on} module{} activé{} sur {n_all}.", if n_on > 1 { "s" } else { "" }, if n_on > 1 { "s" } else { "" }), [x0, y, x1, y + 20.0], BODY, design::texte_2(), T_L);
    y += 20.0 + 20.0;
    let cols = menu();
    let (bulk, extra): (Vec<usize>, Vec<usize>) = cols.into_iter().partition(|&i| PLUGINS[i].bulk);
    ui.text("Modules", [x0, y, x1, y + 20.0], BODY_LARGE, design::texte(), T_L);
    y += 28.0;
    y = module_grid(f, x0, x1, y, &bulk);
    if !extra.is_empty() {
        y += 12.0;
        ui.text("Sur demande", [x0, y, x1, y + 20.0], BODY_LARGE, design::texte(), T_L);
        ui.text("Jamais inclus dans « Tout activer »", [x0, y, x1, y + 20.0], CAPTION, design::atone(), T_R);
        y += 28.0;
        y = module_grid(f, x0, x1, y, &extra);
    }
    y
}

pub(super) const ROW_H: f32 = 68.0; // un module par ligne : pastille d'icône, nom, description sur une ligne, état, interrupteur

/// Les modules, un par ligne (une carte chacune) : pastille d'icône teintée, nom, description, état et interrupteur.
/// Cliquer la ligne ouvre la page du module ; l'interrupteur l'active ou le désactive sans quitter l'accueil.
pub(super) unsafe fn module_grid(f: &mut Frame, x0: f32, x1: f32, y0: f32, list: &[usize]) -> f32 {
    let ui = f.ui;
    let mut y = y0;
    for &i in list {
        let cy = y;
        y += ROW_H + 8.0;
        if cy + ROW_H < f.vp[1] || cy > f.vp[3] {
            continue;
        }
        let b = [x0, cy, x1, cy + ROW_H];
        let hot = f.over(b) && intersect(b, f.vp)[2] > 0.0;
        f.add(b, R_CARD as f32, go_act(Page::Module(i)));
        f.mark_nav();
        ui.round(b, R_CARD as f32, if hot { design::row_hover() } else { f.surface() }, if hot { design::discret() } else { design::bord() });
        let p = &PLUGINS[i];
        let on = INSTALLED[i].load(Relaxed);
        // pastille d'icône : l'icône est en texte plein quand le module est activé, en gris sinon
        let chip = [x0 + 16.0, cy + (ROW_H - 40.0) / 2.0, x0 + 56.0, cy + (ROW_H + 40.0) / 2.0];
        ui.round(chip, R_CONTROL as f32, design::fond_2(), design::bord());
        let tint = if on { design::texte() } else { design::atone() };
        ui.glyph(p.glyph, [chip[0] + 8.0, chip[1] + 8.0, chip[2] - 8.0, chip[3] - 8.0], 20, tint);
        // à droite : interrupteur, puis l'état à sa gauche
        let sw_x = x1 - 16.0 - SWITCH_W as f32;
        let (word, tone) = state_tone(on);
        let pw = f.pill_w(word);
        let px = sw_x - 16.0 - pw;
        f.pill(px, cy + ROW_H / 2.0, word, tone);
        f.switch(sw_x, cy + ROW_H / 2.0, on, !BUSY.load(Relaxed), Rc::new(move |_| toggle_module(i)));
        let tx = x0 + 72.0;
        ui.text(p.label, [tx, cy + 13.0, px - 16.0, cy + 34.0], BODY, design::texte(), T_L);
        ui.text(p.desc, [tx, cy + 36.0, px - 16.0, cy + 54.0], CAPTION, design::texte_2(), T_L | DT_END_ELLIPSIS);
    }
    y - 8.0
}

// ---------- page d'un module ----------

pub(super) unsafe fn page_module(f: &mut Frame, i: usize, x0: f32, x1: f32, mut y: f32) -> f32 {
    let p = &PLUGINS[i];
    y = msg_banner(f, x0, x1, y);
    y = breadcrumb(f, x0, y, p.label, go_act(Page::Home)) + 16.0;
    title_row(f, x0, x1, y, p.label);
    y += 28.0 + 16.0;
    y = state_card(f, x0, x1, y, i);
    let on = INSTALLED[i].load(Relaxed);
    if let Some(pb) = PROBLEMS.lock_safe().get(i).cloned().flatten().filter(|_| on) {
        let rows = vec![Row::button(pb, "Réparer", Btn::Primary, move || repair_module(i)).hint("Remet le module en état de marche : ses fichiers et ses associations sont redéployés.").enabled(!BUSY.load(Relaxed))];
        y = card(f, x0, x1, y, "À réparer", rows);
    }
    if p.name == "debloat" && !on && !PREVIEW.load(Relaxed) {
        let rows = vec![Row::new("Activez le module pour lire ses groupes", Ctl::None, |_| {}).hint("Chaque groupe s'applique et s'annule séparément, ici.")];
        return card(f, x0, x1, y, "Groupes", rows);
    }
    if p.name == "rust-cleanup" && !on && !PREVIEW.load(Relaxed) {
        let rows = vec![Row::new("Activez le module pour analyser le PC", Ctl::None, |_| {}).hint("Rien n'est supprimé avant que vous ayez coché des éléments et confirmé.")];
        return card(f, x0, x1, y, "Éléments à nettoyer", rows);
    }
    if !on && p.name != "debloat" {
        y = banner(f, x0, x1, y, "Le module est désactivé : ces réglages s'appliqueront dès son activation.", Tone::Neutral);
    }
    if p.name == "debloat" {
        y = debloat_ui::page(f, x0, x1, y);
    }
    if p.name == "rust-cleanup" {
        y = nettoyage_ui::page(f, x0, x1, y);
    }
    let s = cfg_snap();
    if let Some(note) = crate::pages::module_note(p.name) {
        y = banner(f, x0, x1, y, note, Tone::Neutral);
    }
    for (title, rows) in module_cards(&s, p.name) {
        y = card(f, x0, x1, y, &title, rows);
    }
    y - 12.0
}

/// La carte « État » d'un module : sa description en puces, l'interrupteur Activer / Désactiver (confirmation structurée).
pub(super) unsafe fn state_card(f: &mut Frame, x0: f32, x1: f32, y: f32, i: usize) -> f32 {
    let ui = f.ui;
    let p = &PLUGINS[i];
    let on = INSTALLED[i].load(Relaxed);
    let w = x1 - x0;
    let tw = w - 2.0 * CARD_PAD - 2.0 * 12.0;
    let mut bullets: Vec<(String, bool)> = p.info.brings.iter().map(|b| (b.to_string(), false)).collect();
    bullets.extend(p.info.replaces.iter().map(|r| (r.trim_end_matches('.').to_string(), true)));
    let hs: Vec<f32> = bullets.iter().map(|(t, soft)| ui.measure(t, if *soft { CAPTION } else { BODY }, tw - 16.0).max(16.0)).collect();
    let toggle_h = 8.0 + 16.0 + 8.0;
    let h = CARD_HEAD + toggle_h + 1.0 + 12.0 + hs.iter().map(|h| h + 6.0).sum::<f32>() + 6.0;
    if y + h >= f.vp[1] && y <= f.vp[3] {
        let b = [x0, y, x1, y + h];
        f.card_bg(b);
        ui.text("État", [x0 + CARD_PAD, y + 8.0, x1 - 200.0, y + CARD_HEAD - 4.0], SECTION, design::texte(), T_L);
        let (word, tone) = state_tone(on);
        let pw = f.pill_w(word);
        f.pill(x1 - CARD_PAD - pw, y + CARD_HEAD / 2.0, word, tone);
        let ry = y + CARD_HEAD;
        let mid = ry + toggle_h / 2.0;
        let (top, lw) = (ry + 8.0, x1 - CARD_PAD - SWITCH_W as f32 - 16.0);
        ui.text(if on { "Désactiver le module" } else { "Activer le module" }, [x0 + CARD_PAD, top, lw, top + 16.0], BODY, design::texte(), T_L);
        f.switch(x1 - CARD_PAD - SWITCH_W as f32, mid, on, !BUSY.load(Relaxed), Rc::new(move |_| toggle_module(i)));
        ui.hair(x0 + CARD_PAD, x1 - CARD_PAD, ry + toggle_h, design::bord());
        let mut by = ry + toggle_h + 1.0 + 12.0;
        for ((t, soft), bh) in bullets.iter().zip(&hs) {
            bullet(f, x0 + CARD_PAD + 12.0, by, tw, t, if *soft { CAPTION } else { BODY }, design::discret(), if *soft { design::atone() } else { design::texte() });
            by += bh + 6.0;
        }
    }
    y + h + 12.0
}

// ---------- réglages d'Oxyde ----------

pub(super) unsafe fn page_settings(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    y = msg_banner(f, x0, x1, y);
    y = breadcrumb(f, x0, y, "Réglages", go_act(Page::Home)) + 16.0;
    title_row(f, x0, x1, y, "Réglages");
    y += 28.0 + 16.0;
    let mode = THEME.get();
    let segs: Vec<String> = ["Système", "Clair", "Sombre"].map(String::from).to_vec();
    let cur = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark].iter().position(|&m| m == mode);
    let can_off = rows().any(|i| INSTALLED[i].load(Relaxed));
    y = card(f, x0, x1, y, "Apparence", vec![Row::new("Thème d'affichage", Ctl::Seg(segs, cur), |i| set_theme(i as usize)).hint("« Système » suit Windows. Tous les programmes Oxyde suivent ce choix.")]);
    for (titre, l) in crate::raccourcis::GROUPES {
        y = crate::widgets::list_card(f, x0, x1, y, titre, l);
    }
    y = card(
        f,
        x0,
        x1,
        y,
        "Retour à Windows",
        vec![Row::button("Désactiver tous les modules", "Tout désactiver", Btn::Secondary, all_off_from_settings).hint("Les éléments d'origine de Windows reviennent. Oxyde reste installé.").enabled(can_off)],
    );
    y = card(
        f,
        x0,
        x1,
        y,
        "Données",
        vec![Row::button("Repartir de zéro", "Effacer les anciennes données", Btn::Danger, dialog_erase_data).hint("Épingles, ordre, réglages et historique des programmes Oxyde. Les modules activés ne changent pas.")],
    );
    y = card(
        f,
        x0,
        x1,
        y,
        "Suppression",
        vec![Row::button("Supprimer Oxyde", "Supprimer Oxyde", Btn::Danger, dialog_remove).hint("Désactive tous les modules, rejoue leurs journaux, puis retire Oxyde.")],
    );
    y = card(
        f,
        x0,
        x1,
        y,
        "Mises à jour",
        vec![
            Row::new("Rechercher au démarrage", Ctl::Switch(update_ui::check_on()), |_| update_ui::toggle_check()).hint("Une fenêtre propose la dernière version publiée sur GitHub."),
            Row::button("Dernière version", "Rechercher maintenant", Btn::Secondary, update_ui::check_now),
        ],
    );
    y = card(f, x0, x1, y, "À propos", vec![Row::info("Version", current().to_string())]);
    y - 12.0
}

pub(super) fn set_theme(k: usize) {
    let m = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark][k.min(2)];
    THEME.set(m);
    oxyde_common::style::set_theme_mode(m); // enregistré, puis annoncé à tous les programmes Oxyde
    oxyde_common::style::reload();
    unsafe { theme_window(main_hwnd()) };
    invalidate();
}

pub(super) fn all_on() {
    sync_selection();
    ready().for_each(|i| SELECTED[i].store(true, Relaxed));
    unsafe { ask_plan(main_hwnd()) };
}
pub(super) fn all_off() {
    sync_selection();
    rows().for_each(|i| SELECTED[i].store(false, Relaxed));
    unsafe { ask_plan(main_hwnd()) };
}
pub(super) fn all_off_from_settings() {
    sync_selection();
    rows().for_each(|i| SELECTED[i].store(false, Relaxed));
    if diff() == (vec![], vec![]) {
        *MSG.lock_safe() = ("Aucun module n'est activé.".to_string(), true);
        invalidate();
    } else {
        unsafe { ask_plan(main_hwnd()) };
    }
}
pub(super) fn toggle_module(i: usize) {
    sync_selection();
    let on = !INSTALLED[i].load(Relaxed);
    SELECTED[i].store(on, Relaxed);
    unsafe { ask_plan(main_hwnd()) };
}

pub(crate) fn dialog_remove() {
    unsafe {
        ask(
            main_hwnd(),
            Dialog {
                title: "Supprimer Oxyde ?".into(),
                sub: String::new(),
                groups: vec![
                    Group::card(Sec::Replaces, &["Tous les modules activés", "Les groupes de débloat appliqués"]),
                    Group::card(Sec::Back, &["Le Gestionnaire des tâches d'origine", "La barre des tâches et l'Explorateur habituel"]),
                    Group::card(Sec::Alert, &["Oxyde lui-même est ensuite supprimé : dossier Program Files et raccourci du menu Démarrer", "Les journaux de chaque module sont rejoués avant"]),
                ],
                ok: "Supprimer Oxyde".into(),
                danger: true,
                act: Act2::Rollback,
            },
        )
    }
}

pub(crate) fn dialog_erase_data() {
    unsafe {
        ask(
            main_hwnd(),
            Dialog {
                title: "Effacer les anciennes données ?".into(),
                sub: String::new(),
                groups: vec![
                    Group::card(Sec::Replaces, &["Les épingles, l'ordre des boutons et les icônes de la zone de notification", "Les réglages de l'Explorateur, du Gestionnaire des tâches et de la barre", "Le style, le thème et le compte des lancements"]),
                    Group::card(Sec::Back, &["Les modules activés et leurs journaux ne sont pas touchés"]),
                ],
                ok: "Effacer".into(),
                danger: true,
                act: Act2::EraseData,
            },
        )
    }
}

/// Le débloat : la confirmation d'un groupe (appliquer ou annuler).
pub(crate) fn open_debloat_group(k: usize) {
    let Some(DbGroup { name, on, desc, warns, .. }) = DB_GROUPS.lock_safe().get(k).cloned() else { return };
    let label = db_label(&name);
    let risky = db_risky(&name);
    let (title, groups, ok) = if on {
        (format!("Annuler « {label} » ?"), vec![Group::card(Sec::Back, &["Les anciennes valeurs enregistrées seront rétablies"])], "Annuler le groupe")
    } else {
        let mut g = vec![Group::Para(format!("{}.", desc.trim_end_matches('.'))), Group::card(Sec::Undo, &["Les anciennes valeurs sont enregistrées", "Annulable à tout moment, ici ou avec « Supprimer Oxyde »"])];
        if risky {
            g.insert(1, Group::card(Sec::Alert, &["Ce groupe abaisse la sécurité de Windows", "Ne l'appliquez que si vous savez ce que vous faites"]));
        } else if !warns.is_empty() {
            g.insert(1, Group::Card { sec: Sec::Caution, title: Sec::Caution.title().to_string(), items: warns });
        }
        (format!("Appliquer « {label} » ?"), g, "Appliquer")
    };
    unsafe { ask(main_hwnd(), Dialog { title, sub: String::new(), groups, ok: ok.into(), danger: risky && !on, act: Act2::Debloat(k, !on) }) };
}

// ---------- installation (hors de Program Files) ----------

pub(super) unsafe fn page_setup(f: &mut Frame, w: f32, h: f32) -> f32 {
    let ui = f.ui;
    let cx = w / 2.0;
    let top = BAR_H + ((h - BAR_H - 330.0) / 2.0).max(32.0);
    ui.logo(cx - 36.0, top, 72.0, !oxyde_common::style::style().light());
    ui.text("Oxyde", [0.0, top + 88.0, w, top + 120.0], TITLE, design::texte(), T_C);
    let (head, detail, busy, label) = match OFFER.get() {
        Offer::Install => (
            "Oxyde installe tous ses modules ; aucun n'est activé avant votre choix.".to_string(),
            format!("Oxyde sera copié dans {}, avec un raccourci dans le menu Démarrer.", home_dir(&program_files()).display()),
            "Installation d'Oxyde…",
            "Installer Oxyde",
        ),
        Offer::Update(rel) => {
            let old = OLD_VERSION.with_borrow(|v| v.clone());
            let old = if old.is_empty() { "version inconnue".to_string() } else { format!("version {old}") };
            (
                match rel {
                    Relation::Same => format!("Oxyde est déjà installé ({old}) : cette copie est de la même version ({}).", current()),
                    Relation::Older => format!("Oxyde est installé ({old}) ; cette copie ({}) est plus ancienne.", current()),
                    _ => format!("Oxyde est installé ({old}) ; cette copie est la version {}.", current()),
                },
                "Les modules activés sont mis à jour ; les modules désactivés restent désactivés. Tous vos réglages sont conservés.".to_string(),
                "Mise à jour d'Oxyde…",
                "Mettre à jour Oxyde",
            )
        }
    };
    let col = 480.0;
    let hy = top + 136.0;
    let hh = ui.measure(&head, BODY, col).max(18.0);
    ui.text(&head, [cx - col / 2.0, hy, cx + col / 2.0, hy + hh], BODY, design::texte(), T_WRAP_C);
    let dh = ui.measure(&detail, CAPTION, col).max(15.0);
    ui.text(&detail, [cx - col / 2.0, hy + hh + 8.0, cx + col / 2.0, hy + hh + 8.0 + dh], CAPTION, design::atone(), T_WRAP_C);
    let by = hy + hh + 8.0 + dh + 28.0;
    if BUSY.load(Relaxed) {
        // l'avancement : les modules à mettre à jour sont annoncés d'avance ; sinon (première installation) un segment parcourt la piste
        let prog = progress::snapshot();
        let n = prog.len();
        let (line, frac) = match prog.iter().find(|m| m.st == St::Run) {
            Some(m) => {
                let done_n = prog.iter().filter(|m| matches!(m.st, St::Done | St::Fail)).count();
                let live = m.steps.iter().find(|s| s.st == St::Run).map_or("Préparation…", |s| s.label.as_str());
                let total = m.steps.iter().filter(|s| s.st != St::Skip).count().max(1);
                let did = m.steps.iter().filter(|s| s.st == St::Done).count();
                (format!("{} : {live}  ({} / {n})", row_name(m.idx), done_n + 1), Some(((done_n as f32 + (did as f32 + 0.5) / total as f32) / n as f32).min(0.99)))
            }
            None => (busy.to_string(), None),
        };
        ui.text(&line, [cx - col / 2.0, by, cx + col / 2.0, by + 22.0], BODY, design::texte(), T_C);
        let bar = [cx - col / 2.0, by + 32.0, cx + col / 2.0, by + 38.0];
        ui.round(bar, design::R_TRACK as f32, design::bord(), design::bord());
        let bw = bar[2] - bar[0];
        match frac {
            Some(fr) => {
                let shown = ease_fraction(SHOWN_FRAC.get(), fr);
                SHOWN_FRAC.set(shown);
                ui.round([bar[0], bar[1], bar[0] + bw * shown, bar[3]], design::R_TRACK as f32, design::orange(), design::orange());
            }
            None => {
                let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 1400) as f32 / 1400.0;
                ui.round([bar[0] + bw * (-0.3 + 1.3 * t).max(0.0), bar[1], bar[0] + bw * (1.3 * t).min(1.0), bar[3]], design::R_TRACK as f32, design::orange(), design::orange());
            }
        }
    } else {
        let (wi, wq) = (f.btn_w(label, false).max(168.0), 120.0);
        let x0 = cx - (wi + 8.0 + wq) / 2.0;
        f.button([x0, by, x0 + wi, by + BTN_H], label, Btn::Primary, false, true, Rc::new(|_| setup_clicked()));
        f.button([x0 + wi + 8.0, by, x0 + wi + 8.0 + wq, by + BTN_H], "Quitter", Btn::Secondary, false, true, Rc::new(|_| unsafe {
            DestroyWindow(main_hwnd());
        }));
        let (m, ok) = MSG.lock_safe().clone();
        if !m.is_empty() {
            banner(f, cx - 300.0, cx + 300.0, by + BTN_H + 20.0, &m, if ok { Tone::Info } else { Tone::Erreur });
        }
    }
    ui.text(current(), [PAD, h - 40.0, 300.0, h - 16.0], CAPTION, design::atone(), T_L);
    0.0
}

pub(super) fn setup_clicked() {
    let hwnd = main_hwnd();
    unsafe {
        if OFFER.get().needs_confirmation() {
            ask(
                hwnd,
                Dialog {
                    title: "Installer une version plus ancienne ?".into(),
                    sub: String::new(),
                    groups: vec![
                        Group::Para(format!("Oxyde {} est installé ; cette copie est la version {}, plus ancienne.", OLD_VERSION.with_borrow(|v| v.clone()), current())),
                        Group::card(Sec::Caution, &["Les modules activés seront remplacés par leurs versions plus anciennes"]),
                        Group::card(Sec::Undo, &["Vos réglages sont conservés", "Une version plus récente peut être réinstallée à tout moment"]),
                    ],
                    ok: "Revenir à cette version".into(),
                    danger: true,
                    act: Act2::SetupOlder,
                },
            );
        } else {
            setup_job(hwnd, false);
        }
    }
}
