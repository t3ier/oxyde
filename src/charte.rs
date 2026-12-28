//! Tests de charte : ce que `docs/CHARTE.md` interdit est vérifié dans les sources (voir « Tests de charte » dans la charte).
#![cfg(test)]
use std::{fs, path::Path};

fn sources(dir: &Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(rd) = fs::read_dir(dir) else { return };
    for e in rd.flatten() {
        let p = e.path();
        let n = e.file_name().to_string_lossy().into_owned();
        if p.is_dir() {
            if !matches!(n.as_str(), "target" | "payload" | ".git" | "tests") { sources(&p, out); }
        } else if p.extension().is_some_and(|x| x == "rs") {
            out.push(p);
        }
    }
}

fn all() -> Vec<(String, String)> {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let mut v = vec![];
    sources(root, &mut v);
    v.into_iter().filter(|p| !p.ends_with("src/charte.rs")).filter_map(|p| Some((p.display().to_string(), fs::read_to_string(&p).ok()?))).collect()
}

/// COM-12 : plus de boîte de message système (elle ignore le thème, la police, les coins) ; `oxyde_common::dialog`.
#[test]
fn no_system_message_box() {
    for (f, s) in all() {
        for (i, l) in s.lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            assert!(!code.contains("MessageBoxW("), "{f}:{}: MessageBoxW interdit, utiliser oxyde_common::dialog", i + 1);
        }
    }
}

/// TYP-1 / TYP-2 : la rampe entière est celle de la charte : tailles 12 / 13 / 14 / 16 / 20 / 68, graisses 400 et 600 seulement.
#[test]
fn type_scale_matches_charter() {
    use oxyde_common::design::*;
    for t in [CAPTION, CAPTION_STRONG, COLUMN_HEAD, FILE_TEXT, BODY, BODY_STRONG, SECTION, APPNAME, BODY_LARGE, HEADING, SUBTITLE, TITLE, TITLE_LARGE, DISPLAY, DISPLAY_XL] {
        assert!(t.weight == 400 || t.weight == 600, "graisse {} hors charte", t.weight);
        assert!([12, 13, 14, 16, 20, 68].contains(&t.px), "taille {} hors charte", t.px);
    }
    assert_eq!((FILE_TEXT.px, BODY.px, TITLE.px, TITLE_LARGE.px), (12, 13, 16, 20));
    assert_eq!(R_CONTROL, 6);
}

fn luminance(c: u32) -> f64 {
    let ch = |v: u32| {
        let v = v as f64 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * ch(c & 255) + 0.7152 * ch(c >> 8 & 255) + 0.0722 * ch(c >> 16 & 255)
}

fn contrast(a: u32, b: u32) -> f64 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

/// COU-7 : tout texte atteint 4,5:1 sur les fonds où la charte le pose, dans les deux thèmes (`discret` et `bord` ne sont pas du texte).
#[test]
fn text_contrast_is_at_least_4_5() {
    use oxyde_common::design::tok::{DARK, LIGHT, Tokens};
    let mut bad = vec![];
    let mut check = |theme: &str, name: &str, fg: u32, bg: u32| {
        let r = contrast(fg, bg);
        if r < 4.5 { bad.push(format!("{theme} {name} : {r:.2}")); }
    };
    for (theme, t) in [("clair", &LIGHT as &Tokens), ("sombre", &DARK)] {
        for (fname, fg) in [("texte", t.texte), ("texte_2", t.texte_2), ("atone", t.atone)] {
            for (bname, bg) in [("fond", t.fond), ("fond_2", t.fond_2), ("fond_3", t.fond_3)] {
                check(theme, &format!("{fname} sur {bname}"), fg, bg);
            }
        }
        check(theme, "texte_2 sur bord", t.texte_2, t.bord);
        check(theme, "sur_anthracite sur anthracite", t.sur_anthracite, t.anthracite);
        check(theme, "sur_anthracite sur anthracite_2", t.sur_anthracite, t.anthracite_2);
        check(theme, "sur_barre sur barre", t.sur_barre, t.barre);
        for (n, fg, bg) in [("succes", t.succes, t.succes_doux), ("alerte", t.alerte, t.alerte_doux), ("erreur", t.erreur, t.erreur_doux), ("info", t.info, t.info_doux)] {
            check(theme, &format!("{n} sur {n}_doux"), fg, bg);
            check(theme, &format!("{n} sur fond"), fg, t.fond);
        }
    }
    assert!(bad.is_empty(), "contraste insuffisant (COU-7) :\n{}", bad.join("\n"));
}

/// COU-1 : les valeurs de couleur de `design::tok` sont celles de la charte (une couleur changée dans le code sans la charte, ou
/// l'inverse, est refusée).
#[test]
fn colour_tokens_match_the_charter() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let design = fs::read_to_string(root.join("common/src/design.rs")).unwrap();
    let charte = fs::read_to_string(root.join("docs/CHARTE.md")).unwrap().to_uppercase();
    let mut missing = vec![];
    for l in design.lines().filter(|l| !l.trim_start().starts_with("//")) {
        let mut rest = l;
        while let Some(k) = rest.find("hex(0x") {
            let h: String = rest[k + 6..].chars().take(6).collect();
            if h.len() == 6 && !charte.contains(&format!("#{}", h.to_uppercase())) { missing.push(h); }
            rest = &rest[k + 6..];
        }
    }
    missing.sort();
    missing.dedup();
    assert!(missing.is_empty(), "couleurs de design.rs absentes de la charte : {missing:?}");
}

/// COU-1 : aucune couleur en dur (`rgb(r, g, b)`) hors `design.rs` / `style.rs`, hors tests.
#[test]
fn no_hardcoded_colours() {
    let mut bad = vec![];
    for (f, s) in all() {
        let f = f.replace('\\', "/");
        if f.ends_with("common/src/design.rs") || f.ends_with("common/src/style.rs") { continue; }
        let code_end = s.find("#[cfg(test)]").unwrap_or(s.len());
        for (i, l) in s[..code_end].lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            let hard = code.match_indices("rgb(").any(|(k, _)| {
                let word = code[..k].ends_with(|c: char| c.is_alphanumeric() || c == '_');
                let literal = code[k + 4..].starts_with(|c: char| c.is_ascii_digit());
                !word && literal
            });
            if hard { bad.push(format!("{f}:{}", i + 1)); }
        }
    }
    assert!(bad.is_empty(), "couleurs en dur (COU-1) : {bad:?}");
}

/// MIX-1 : un mélange de couleurs ne s'écrit jamais avec un pourcentage en littéral : `lerp(x, ds::MIX_GRID)`, pas `lerp(x, 0.55)`.
/// Les jetons `MIX_*` sont dans `common/src/design.rs` et dans `docs/CHARTE.md` § Mélanges.
#[test]
fn no_literal_mixes() {
    let mut bad = vec![];
    for (f, s) in all() {
        if f.contains("charte.rs") { continue; }
        let code_lines = s.find("#[cfg(test)]").map_or(usize::MAX, |p| s[..p].lines().count());
        for (i, l) in s.lines().enumerate().take(code_lines) {
            let code = l.split("//").next().unwrap_or("");
            let mut from = 0;
            while let Some(k) = code[from..].find(".lerp(") {
                let at = from + k + ".lerp(".len();
                from = at;
                let arg = code[at..].rsplit_once(',').map_or("", |x| x.1).trim_start();
                if arg.starts_with(|c: char| c.is_ascii_digit()) {
                    bad.push(format!("{f}:{}: mélange en littéral", i + 1));
                }
            }
        }
    }
    assert!(bad.is_empty(), "mélanges en littéral (MIX-1) :\n{}", bad.join("\n"));
}

/// GAB-1 : aucune taille de mise en page en littéral. `sc(12)`, `g.sp(8)`, `px(320.0)`, `sc(a, 6 + 2)` sont refusés : on écrit `sc(G12)`,
/// `g.sp(G8)`, `px(G320 as f64)` (les gabarits `G<n>` de `design::gab`, documentés dans `docs/CHARTE.md` § Gabarits).
#[test]
fn no_literal_sizes() {
    let calls = ["sc(", "g.sp(", "sp(", "g.px(", "px(", "sc(a, ", "sc(s, "];
    let mut bad = vec![];
    for (f, s) in all() {
        if f.ends_with("imgview.rs") || f.contains("charte.rs") { continue; }
        for (i, l) in s.lines().enumerate() {
            let code = l.split("//").next().unwrap_or("");
            let b = code.as_bytes();
            for pat in calls {
                let mut from = 0;
                while let Some(k) = code[from..].find(pat) {
                    let at = from + k;
                    from = at + pat.len();
                    if at > 0 && (b[at - 1].is_ascii_alphanumeric() || b[at - 1] == b'_' || (b[at - 1] == b'.' && !pat.contains('.'))) { continue; }
                    // contenu jusqu'à la parenthèse fermante
                    let (mut depth, mut end) = (1, from);
                    while end < b.len() && depth > 0 {
                        match b[end] { b'(' => depth += 1, b')' => depth -= 1, _ => {} }
                        end += 1;
                    }
                    let inner = &code[from..end.saturating_sub(1).max(from)];
                    let ib = inner.as_bytes();
                    let mut j = 0;
                    while j < ib.len() {
                        if ib[j].is_ascii_digit() && (j == 0 || !(ib[j - 1].is_ascii_alphanumeric() || ib[j - 1] == b'_' || ib[j - 1] == b'.')) {
                            let mut e = j;
                            while e < ib.len() && (ib[e].is_ascii_digit() || ib[e] == b'.') { e += 1; }
                            let lit = &inner[j..e];
                            if (lit.trim_end_matches(".0").trim_end_matches('.').parse::<u64>() != Ok(0)) && !inner[e..].starts_with(|c: char| c.is_alphabetic() || c == '_') {
                                bad.push(format!("{f}:{}: {lit} dans {pat}…)", i + 1));
                            }
                            j = e;
                        } else { j += 1; }
                    }
                }
            }
        }
    }
    assert!(bad.is_empty(), "tailles en littéral (GAB-1) :\n{}", bad.join("\n"));
}

/// GAB-1 : chaque gabarit `G<n>` de `design::gab` est dans la liste de la charte.
#[test]
fn every_gabarit_is_in_the_charter() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let design = fs::read_to_string(root.join("common/src/design.rs")).unwrap();
    let charte = fs::read_to_string(root.join("docs/CHARTE.md")).unwrap();
    let words: std::collections::HashSet<&str> = charte.split(|c: char| !c.is_alphanumeric() && c != '_').collect();
    let mut missing = vec![];
    for l in design.lines() {
        if let Some(r) = l.trim().strip_prefix("pub const G") {
            let n: String = r.chars().take_while(|c| c.is_ascii_digit()).collect();
            if !n.is_empty() && !words.contains(format!("G{n}").as_str()) { missing.push(format!("G{n}")); }
        }
    }
    assert!(missing.is_empty(), "gabarits absents de la charte : {}", missing.join(", "));
}

/// Icônes nettes : toutes les tailles d'icône de la charte sont des multiples de 4 (16, 20, 24, 36 restent entières à 100 %, 125 %,
/// 150 % et 200 %), et aucun menu ne redessine l'image d'un élément sans la rééchantillonner à la taille de l'écran (`draw_bitmap`).
#[test]
fn icons_stay_sharp() {
    use oxyde_common::design::{ICON_L, ICON_M, ICON_S, ICON_XL};
    for px in [ICON_S, ICON_M, ICON_L, ICON_XL] {
        assert_eq!(px % 4, 0, "taille d'icône {px} : multiple de 4 requis");
    }
    let menu = fs::read_to_string(Path::new(env!("CARGO_MANIFEST_DIR")).join("common/src/cmenu.rs")).unwrap_or_default();
    assert!(menu.contains("fn monitor_scale") && menu.contains("draw_bitmap"), "le menu contextuel suit le DPI de l'écran et rééchantillonne les images");
}

/// COL-1 à COL-4 : les icônes de lieu et d'action gardent leur teinte légère (une refonte « monochrome » la leur avait retirée).
/// Les écrans qui les dessinent passent par `glyphe_teinte`, la table couvre les actions du clic droit, et la charte garde la liste.
#[test]
fn icons_keep_their_tint() {
    use oxyde_common::design::{glyphe_teinte, icon as i};
    for (name, g) in [("FOLDER", i::FOLDER), ("FAVORITE", i::FAVORITE), ("DELETE", i::DELETE), ("COPY", i::COPY), ("CUT", i::CUT), ("PASTE", i::PASTE), ("RENAME", i::RENAME), ("SHARE", i::SHARE), ("PIN", i::PIN), ("REFRESH", i::REFRESH), ("ARCHIVE", i::ARCHIVE), ("TERMINAL", i::TERMINAL), ("CODE", i::CODE), ("NEW_FOLDER", i::NEW_FOLDER), ("PICTURE", i::PICTURE), ("DOWNLOAD", i::DOWNLOAD), ("CLOUD", i::CLOUD)] {
        assert!(glyphe_teinte(g).is_some(), "icon::{name} n'a plus de teinte (COL-2)");
    }
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    for f in ["common/src/cmenu.rs", "plugins/rtaskmgr-win32/src/draw/paint.rs"] {
        let s = fs::read_to_string(root.join(f)).unwrap_or_default();
        assert!(s.contains("glyphe_teinte"), "{f} ne teinte plus ses icônes (COL-1 : éléments clés colorés)");
    }
    let charter = fs::read_to_string(root.join("docs/CHARTE.md")).unwrap_or_default();
    for k in ["COL-1", "COL-2", "COL-3", "COL-4", "glyphe_teinte"] {
        assert!(charter.contains(k), "docs/CHARTE.md ne dit plus {k} : la liste des éléments clés colorés est protégée");
    }
}

/// FRM-9 : chaque programme qui ouvre une fenêtre de premier niveau pose l'icône de l'exe en grande ET petite taille ; la petite sert à
/// l'aperçu de la barre des tâches. `dangling::<u16>()` valait 2, pas la ressource 1 : l'icône n'était jamais trouvée.
#[test]
fn windows_carry_both_icons() {
    let programs = |f: &str| -> String {
        let f = f.replace('\\', "/");
        let rest = f.rsplit_once("/plugins/").map(|(_, r)| r);
        rest.and_then(|r| r.split('/').next()).map_or(String::new(), |p| format!("plugins/{p}"))
    };
    let mut top_level: std::collections::BTreeSet<String> = Default::default();
    let mut set: std::collections::BTreeSet<String> = Default::default();
    for (f, s) in all() {
        let code: String = s.lines().filter(|l| !l.trim_start().starts_with("//")).collect::<Vec<_>>().join("\n");
        assert!(!code.contains("dangling::<u16>"), "{f} : `dangling::<u16>()` vaut 2, pas la ressource 1 : oxyde_common::win::app_icon");
        assert!(!code.contains("IMAGE_ICON, 16, 16"), "{f} : une icône à 16 px fixes est floue sur un écran à l'échelle > 100 % : oxyde_common::win::tray_icon / app_icon");
        if f.ends_with("tests.rs") { continue; }
        if code.contains("WS_OVERLAPPEDWINDOW") || code.contains("WindowFlags::MAIN_WINDOW") { top_level.insert(programs(&f)); }
        if code.contains("set_window_icons") { set.insert(programs(&f)); }
    }
    for p in &top_level {
        assert!(set.contains(p), "le programme « {} » ouvre une fenêtre sans oxyde_common::win::set_window_icons (FRM-9)", if p.is_empty() { "oxyde" } else { p });
    }
}

/// L'icône du module Capture d'écran est la sienne (assets/brand/generer-ico-capture.py) : elle ne redevient jamais une copie de celle
/// d'Oxyde, que la distribution de app.ico vers les plugins recopierait sinon.
#[test]
fn capture_icon_is_its_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| fs::read(root.join(p)).unwrap_or_default();
    let capture = read("plugins/rust-capture/app.ico");
    assert!(!capture.is_empty(), "plugins/rust-capture/app.ico manque");
    assert_ne!(capture, read("assets/brand/app.ico"), "l'icône de Capture est une copie de celle d'Oxyde");
    assert_eq!(capture, read("assets/brand/app-capture.ico"), "plugins/rust-capture/app.ico doit être assets/brand/app-capture.ico (python assets/brand/generer-ico-capture.py)");
}

/// L'icône de la gestion de projets est la sienne (assets/brand/generer-ico-projets.py).
#[test]
fn projects_icon_is_its_own() {
    let root = Path::new(env!("CARGO_MANIFEST_DIR"));
    let read = |p: &str| fs::read(root.join(p)).unwrap_or_default();
    let own = read("plugins/rust-projets/app.ico");
    assert!(!own.is_empty() && own != read("assets/brand/app.ico"), "l'icône de la gestion de projets est la sienne");
    assert_eq!(own, read("assets/brand/app-projets.ico"), "plugins/rust-projets/app.ico doit être assets/brand/app-projets.ico");
}

/// Maintenance : aucun fichier source du dépôt ne dépasse 800 lignes, sans exception (on découpe par responsabilité).
#[test]
fn no_source_file_is_longer_than_800_lines() {
    let mut long = vec![];
    for (f, text) in all() {
        let f = f.replace('\\', "/");
        let n = text.lines().count();
        if n > 800 { long.push(format!("{f} ({n} lignes)")); }
    }
    assert!(long.is_empty(), "fichiers trop longs, à découper en modules : {long:?}");
}

/// Deux messages de la fenêtre ne partagent jamais le même numéro : le second serait pris pour le premier (la proposition de mise à
/// jour, en `WM_APP + 4` comme l'icône de notification, n'apparaissait jamais).
#[test]
fn window_messages_are_unique() {
    let mut seen: Vec<(String, String)> = vec![];
    for (f, text) in all() {
        if !Path::new(&f).starts_with(Path::new(env!("CARGO_MANIFEST_DIR")).join("src")) { continue; } // les modules ont leurs propres fenêtres
        for l in text.lines().filter(|l| l.contains("u32 = WM_APP + ")) {
            let n = l.split("WM_APP + ").nth(1).and_then(|r| r.split(|c: char| !c.is_ascii_digit()).next()).unwrap_or("").to_string();
            let name = l.split("const ").nth(1).and_then(|r| r.split(':').next()).unwrap_or("").to_string();
            if let Some((other, _)) = seen.iter().find(|(_, m)| *m == n) { panic!("{name} et {other} ont le même numéro WM_APP + {n}"); }
            seen.push((name, n));
        }
    }
    assert!(seen.len() >= 3, "le test ne lit plus les messages");
}

/// Maintenance : les pratiques remplacées par des helpers de `common` ne reviennent pas (voir « Code propre » dans CLAUDE.md).
#[test]
fn shared_helpers_are_used() {
    let mut bad = vec![];
    for (f, text) in all() {
        let f = f.replace('\\', "/");
        let own = |name: &str| f.ends_with(name);
        let non_test = text.split("#[cfg(test)]").next().unwrap_or("");
        if !own("common/src/guard.rs") && non_test.contains(".lock().unwrap()") { bad.push(format!("{f} : lock().unwrap() -> lock_safe()")); }
        if !own("common/src/exec.rs") && text.contains("creation_flags(0x0800_0000") { bad.push(format!("{f} : creation_flags(0x0800_0000) -> exec::CREATE_NO_WINDOW")); }
        if !own("common/src/wstr.rs") && text.contains("s.encode_utf16().chain([0]).collect()") { bad.push(format!("{f} : copie de wstr::wide")); }
        if !own("common/src/exec.rs") && !f.ends_with("tests.rs") && non_test.contains("Command::new(") { bad.push(format!("{f} : Command::new -> exec::command (console) ou exec::gui_command (fenêtre)")); }
        if !own("common/src/win.rs") && non_test.contains("RegisterClassW(") { bad.push(format!("{f} : RegisterClassW -> win::Class")); }
        if !own("common/src/ui_post.rs") && (non_test.contains("Box::into_raw(") || non_test.contains("Box::from_raw(wp") || non_test.contains("Box::from_raw(lp")) { bad.push(format!("{f} : Box::into_raw / from_raw vers un message -> ui_post")); }
        if !own("common/src/paths.rs") && (non_test.contains("var_os(\"APPDATA\")") || non_test.contains("var_os(\"LOCALAPPDATA\")")) { bad.push(format!("{f} : %APPDATA% -> paths::appdata")); }
    }
    assert!(bad.is_empty(), "{bad:#?}");
}

/// TYP-11 : tout texte GDI est créé en ClearType (qualité 5), sauf les fichiers qui dessinent sur de l'alpha ou dans l'image d'une capture.
#[test]
fn text_is_always_cleartype() {
    let allowed = ["common/src/popup.rs", "plugins/rust-capture/src/edit.rs", "plugins/rust-capture/src/overlay.rs"];
    let mut bad = vec![];
    for (f, text) in all() {
        let f = f.replace('\\', "/");
        if allowed.iter().any(|a| f.ends_with(a)) || f.ends_with("src/charte.rs") { continue; }
        for (i, l) in text.lines().enumerate() {
            if l.contains("CreateFontW(") && !l.contains("0, 0, 5,") && !l.contains("CLEARTYPE_QUALITY") {
                bad.push(format!("{f}:{}", i + 1));
            }
        }
    }
    assert!(bad.is_empty(), "police hors ClearType : {bad:?}");
}
