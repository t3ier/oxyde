//! Les pages : accueil, module, réglages d'Oxyde, installation.
use super::*;

pub(super) unsafe fn page_home(f: &mut Frame, x0: f32, x1: f32, mut y: f32) -> f32 {
    y = msg_banner(f, x0, x1, y);
    for (title, module) in [("Modules", true), ("Applications", false)] {
        f.ui.text(title, [x0, y, x1, y + 20.0], BODY_STRONG, design::texte_2(), T_L);
        y = module_grid(f, x0, x1, y + 28.0, &listed(module)) + 20.0;
    }
    y - 20.0
}

pub(super) const ROW_H: f32 = 68.0; // une ligne par module ou application : pastille d'icône, nom, description, action

/// Une carte par ligne : pastille d'icône, nom, description ; à droite un chevron (module : ses réglages sont dans sa page) ou
/// le bouton « Installer » / « Désinstaller » (application). Cliquer la ligne ouvre la page.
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
        let chip = [x0 + 20.0, cy + (ROW_H - 32.0) / 2.0, x0 + 52.0, cy + (ROW_H + 32.0) / 2.0];
        if p.module {
            ui.round(chip, R_CONTROL as f32, design::fond_2(), design::bord());
            ui.glyph(p.glyph, [chip[0] + 6.0, chip[1] + 6.0, chip[2] - 6.0, chip[3] - 6.0], 16, design::texte());
        } else {
            ui.app_icon(p.icon, chip[0], chip[1], 32.0);
        }
        let right = if p.module {
            ui.glyph(icon::CHEVRON_RIGHT, [x1 - 36.0, cy, x1 - 16.0, cy + ROW_H], 12, design::atone());
            x1 - 36.0
        } else {
            app_buttons(f, x1 - 16.0, cy + (ROW_H - BTN_H) / 2.0, i)
        };
        let tx = x0 + 72.0;
        ui.text(p.label, [tx, cy + 13.0, right - 16.0, cy + 34.0], BODY_STRONG, design::texte(), T_L);
        ui.text(p.desc, [tx, cy + 36.0, right - 16.0, cy + 54.0], CAPTION, design::texte_2(), T_L | DT_END_ELLIPSIS);
    }
    y - 8.0
}

// ---------- page d'un module ----------

pub(super) unsafe fn page_module(f: &mut Frame, i: usize, x0: f32, x1: f32, mut y: f32) -> f32 {
    let p = &PLUGINS[i];
    y = msg_banner(f, x0, x1, y);
    y = state_card(f, x0, x1, y, i);
    if p.name == "acceleration" && SCANNING.load(Relaxed) && debloat_ui::DB_ITEMS.lock_safe().is_empty() {
        return scan_bar(f.ui, x0, x1, y, "Analyse du PC en cours…");
    }
    if !p.module && !INSTALLED[i].load(Relaxed) {
        y = banner(f, x0, x1, y, "L'application n'est pas installée : ces réglages s'appliqueront dès son installation.", Tone::Neutral);
    }
    if p.name == "debloat" {
        y = debloat_ui::page(f, x0, x1, y);
    }
    if p.name == "rust-cleanup" {
        y = nettoyage_ui::page(f, x0, x1, y);
    }
    for (title, rows) in module_cards(p.name) {
        y = card(f, x0, x1, y, &title, rows);
    }
    y - 12.0
}

/// La carte de présentation : ce que ça fait, en puces ; pour une application, son bouton « Installer » / « Désinstaller ».
/// Les boutons d'une application, alignés à droite de `right` : « Installer », ou « Ouvrir » puis
/// « Désinstaller ». Renvoie le bord gauche occupé.
unsafe fn app_buttons(f: &mut Frame, right: f32, by: f32, i: usize) -> f32 {
    let idle = !BUSY.load(Relaxed);
    let on = INSTALLED[i].load(Relaxed);
    let (label, kind) = if on { ("Désinstaller", Btn::Secondary) } else { ("Installer", Btn::Primary) };
    let mut left = right - f.btn_w(label, false).max(104.0);
    f.button([left, by, right, by + BTN_H], label, kind, false, idle, Rc::new(move |_| toggle_module(i)));
    if on {
        let end = left - 8.0;
        left = end - f.btn_w("Ouvrir", false).max(104.0);
        f.button([left, by, end, by + BTN_H], "Ouvrir", Btn::Primary, false, idle, Rc::new(move |_| open_app(i)));
    }
    left
}

/// Lance l'application avec le jeton du bureau (Oxyde, lui, est élevé).
fn open_app(i: usize) {
    let p = &PLUGINS[i];
    let (exe, arg) = match p.name {
        // déjà en mémoire près de l'horloge : l'ouvrir, c'est lancer une capture de zone
        "rust-capture" => (crate::install::cap_dir().join(oxyde_common::contract::CAPTURE_EXE), " --region"),
        "rust-projets" => (crate::install::pj_dir().join(oxyde_common::contract::PROJECTS_EXE), ""),
        "diagrammes" => (crate::install::diagrammes_dir().join(oxyde_common::contract::DIAGRAMS_EXE), ""),
        "documents" => (crate::install::documents_dir().join(oxyde_common::contract::DOCUMENTS_EXE), ""),
        _ => (crate::install::photos_exe(), ""),
    };
    let line = format!("\"{}\"{arg}", exe.display());
    let _ = oxyde_common::guard::spawn("oxyde", "ouvrir", move || {
        if !oxyde_common::launch::command_line(&line) {
            oxyde_common::dialog::alert(null_mut(), p.label, "L'application n'a pas pu être lancée.");
        }
    });
}

pub(super) unsafe fn state_card(f: &mut Frame, x0: f32, x1: f32, y: f32, i: usize) -> f32 {
    let ui = f.ui;
    let p = &PLUGINS[i];
    let tw = x1 - x0 - 2.0 * CARD_PAD - 2.0 * 12.0;
    let mut bullets: Vec<(String, bool)> = p.info.brings.iter().map(|b| (b.to_string(), false)).collect();
    bullets.extend(p.info.replaces.iter().map(|r| (r.trim_end_matches('.').to_string(), true)));
    let hs: Vec<f32> = bullets.iter().map(|(t, soft)| ui.measure(t, if *soft { CAPTION } else { BODY }, tw - 16.0).max(16.0)).collect();
    let h = CARD_HEAD + hs.iter().map(|h| h + 6.0).sum::<f32>() + 6.0;
    if y + h >= f.vp[1] && y <= f.vp[3] {
        f.card_bg([x0, y, x1, y + h]);
        let mut right = x1 - CARD_PAD;
        if !p.module {
            right = app_buttons(f, right, y + (CARD_HEAD - BTN_H) / 2.0 + 2.0, i) - 8.0;
        }
        let mut left = x0 + CARD_PAD;
        if !p.module {
            ui.app_icon(p.icon, left, y + (CARD_HEAD - 20.0) / 2.0 + 2.0, 20.0);
            left += 28.0;
        }
        ui.text("Présentation", [left, y + 8.0, right, y + CARD_HEAD - 4.0], SECTION, design::texte_2(), T_L);
        let mut by = y + CARD_HEAD;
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
    let mode = THEME.get();
    let segs: Vec<String> = ["Système", "Clair", "Sombre"].map(String::from).to_vec();
    let cur = [ThemeMode::System, ThemeMode::Light, ThemeMode::Dark].iter().position(|&m| m == mode);
    let can_off = listed(true).into_iter().any(|i| INSTALLED[i].load(Relaxed));
    y = card(f, x0, x1, y, "Apparence", vec![Row::new("Thème d'affichage", Ctl::Seg(segs, cur), |i| set_theme(i as usize)).hint("« Système » suit Windows. Tous les programmes Oxyde suivent ce choix.")]);
    y = card(
        f,
        x0,
        x1,
        y,
        "Retour à Windows",
        vec![Row::button("Annuler tous les réglages", "Tout annuler", Btn::Secondary, all_off).hint("Les valeurs d'origine de Windows reviennent. Les applications restent installées.").enabled(can_off)],
    );
    y = card(
        f,
        x0,
        x1,
        y,
        "Données",
        vec![Row::button("Repartir de zéro", "Effacer les anciennes données", Btn::Danger, dialog_erase_data).hint("Réglages et historique des programmes Oxyde. Les applications installées restent.")],
    );
    y = card(
        f,
        x0,
        x1,
        y,
        "Suppression",
        vec![Row::button("Supprimer Oxyde", "Supprimer Oxyde", Btn::Danger, dialog_remove).hint("Annule les réglages, désinstalle les applications, puis retire Oxyde.")],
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

/// Les modules dont les réglages se défont : leur programme est retiré avec, et revient à la prochaine ouverture de leur page.
pub(super) fn all_off() {
    sync_selection();
    listed(true).into_iter().filter(|&i| PLUGINS[i].name != "rust-cleanup").for_each(|i| SELECTED[i].store(false, Relaxed));
    if diff() == (vec![], vec![]) {
        *MSG.lock_safe() = ("Aucun réglage à annuler.".to_string(), true);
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
                    Group::card(Sec::Replaces, &["Toutes les applications installées", "Tous les réglages des modules"]),
                    Group::card(Sec::Back, &["Les valeurs d'origine de Windows"]),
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
                    Group::card(Sec::Replaces, &["Les anciennes données des programmes retirés", "Le style, le thème et le compte des lancements"]),
                    Group::card(Sec::Back, &["Les applications installées, les réglages des modules et leurs journaux"]),
                ],
                ok: "Effacer".into(),
                danger: true,
                act: Act2::EraseData,
            },
        )
    }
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
            "Rien n'est installé ni modifié dans Windows avant votre choix.".to_string(),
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
                "Les applications installées sont mises à jour. Tous vos réglages sont conservés.".to_string(),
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
                ui.round([bar[0], bar[1], bar[0] + bw * shown, bar[3]], design::R_TRACK as f32, design::repere(), design::repere());
            }
            None => {
                let t = (std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_millis()) % 1400) as f32 / 1400.0;
                ui.round([bar[0] + bw * (-0.3 + 1.3 * t).max(0.0), bar[1], bar[0] + bw * (1.3 * t).min(1.0), bar[3]], design::R_TRACK as f32, design::repere(), design::repere());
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
                        Group::card(Sec::Caution, &["Les applications installées seront remplacées par leurs versions plus anciennes"]),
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
