//! La fiche d'un projet : titre, état, puis ses rubriques repliables.
use super::{begin_form, card_row, check_card, end_form, group_head, identity};
use crate::{app::{App, Form}, canvas::{self, CENTER, LEFT, WRAP}, model::{self, Day}, scene::*, status::Mark, store, web};
use oxyde_common::design::{self, gab::*, icon as ic};
use windows_sys::Win32::Foundation::RECT;

pub(super) fn page(b: &mut Builder, app: &App, id: u64) {
    let Some(p) = app.data.project(id) else { return };
    if app.form == Some(Form::Rename) {
        let form = begin_form(b, "Modifier le projet");
        identity(b, p.client(), &p.name);
        end_form(b, form, "Enregistrer");
    } else {
        title(b, p);
    }
    state(b, p);
    links(b, app, p);
    checks(b, app, p);
    notes(b, app, p);
    reminders(b, app, p);
    pieces(b, app, id);
}

/// Le client puis le titre, en entier ; un clic les modifie.
fn title(b: &mut Builder, p: &model::Project) {
    let th = canvas::text_height(&p.name, design::SUBTITLE, b.dpi, b.w);
    let ch = if p.client().is_empty() { 0 } else { b.sc(G18) };
    b.hit(rect(b.x - b.sc(G6), b.y - b.sc(G4), b.w + b.sc(G12), ch + th + b.sc(G8)), Act::Rename, None, None, design::fond_3());
    b.scene.tips.push((Act::Rename, "Modifier le client et le titre".into()));
    if ch > 0 {
        b.text(rect(b.x, b.y, b.w, ch), p.client(), design::BODY, design::atone(), LEFT);
    }
    b.text(rect(b.x, b.y + ch, b.w, th), p.name.as_str(), design::SUBTITLE, design::texte(), WRAP);
    b.y += ch + th + b.sc(G12);
}

/// Un seul bouton : l'état courant (au clic, la liste de tous les états) ; à côté, sa date s'il en a une.
fn state(b: &mut Builder, p: &model::Project) {
    let h = b.sc(design::H_BUTTON);
    let r = rect(b.x, b.y, b.sc(G150), h);
    b.hit(r, Act::StateMenu, Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
    b.push(rect(r.left + b.sc(G10), r.top, b.sc(G20), h), Draw::Mark(Mark::State(p.state)));
    b.text(RECT { left: r.left + b.sc(G36), right: r.right - b.sc(G24), ..r }, p.state.label(), design::BODY_STRONG, design::texte(), LEFT);
    b.glyph(rect(r.right - b.sc(G24), r.top, b.sc(G20), h), ic::CHEVRON_DOWN, design::atone());
    if let Some(label) = p.state.date_label() {
        let x = r.right + b.sc(G10);
        let lw = b.sc(G80);
        b.text(rect(x, b.y, lw, h), label, design::CAPTION, design::atone(), LEFT);
        let value = Day::parse_iso(&p.date).map_or(String::new(), Day::fr);
        let pad = b.sc(G6);
        b.field_padded(x + lw, (b.x + b.w - x - lw).min(b.sc(G110)), "date", "JJ/MM/AAAA", &value, pad, pad);
    }
    b.y += h + b.sc(G12);
}

/// L'en-tête d'une rubrique avec ses boutons à droite ; `true` si elle est dépliée.
fn section(b: &mut Builder, app: &App, title: &'static str, count: usize, add: Option<(Act, &str)>, open_all: Option<Act>) -> bool {
    let open = !app.folded.contains(title);
    let side = b.sc(design::H_CONTROL_S);
    b.y += b.sc(G4);
    let head = group_head(b, None, title, count, open, Act::Fold(title), 2 * side + b.sc(G4));
    let mut right = head.right;
    if let Some((act, tip)) = add {
        right -= side;
        b.icon_button(rect(right, head.top, side, side), ic::ADD, act, tip);
    }
    if let Some(act) = open_all {
        b.icon_button(rect(right - side - b.sc(G4), head.top, side, side), ic::NEW_WINDOW, act, "Tout ouvrir");
    }
    open
}

fn links(b: &mut Builder, app: &App, p: &model::Project) {
    let all = (p.links.len() > 1).then_some(Act::OpenAll);
    if !section(b, app, "Liens", p.links.len(), Some((Act::AddLink, "Ajouter un lien")), all) {
        return;
    }
    // les icônes côte à côte, à la ligne quand la place manque ; le titre est en infobulle
    let (cell, icon, gap) = (b.sc(G40), b.sc(G20), b.sc(G6));
    let per_row = ((b.w + gap) / (cell + gap)).max(1);
    for (i, l) in p.links.iter().enumerate() {
        let (col, line) = (i as i32 % per_row, i as i32 / per_row);
        let r = rect(b.x + col * (cell + gap), b.y + line * (cell + gap), cell, cell);
        b.hit(r, Act::OpenLink(l.id), Some(oxyde_common::style::card()), Some(design::bord()), design::fond_3());
        b.push(rect(r.left + (cell - icon) / 2, r.top + (cell - icon) / 2, icon, icon), Draw::SiteIcon(web::icon_path(&app.dir, &l.url)));
        let name = if l.name.is_empty() { model::host_of(&l.url) } else { &l.name };
        b.scene.tips.push((Act::OpenLink(l.id), name.to_string()));
    }
    b.y += (p.links.len() as i32 + per_row - 1) / per_row * (cell + gap);
    if let Some(Form::Link(edit)) = app.form {
        let old = edit.and_then(|i| p.links.iter().find(|l| l.id == i));
        let form = begin_form(b, if old.is_some() { "Modifier le lien" } else { "Nouveau lien" });
        b.field(b.x, b.w, "link_name", "Nom du lien (facultatif)", old.map_or("", |l| &l.name));
        b.y += b.sc(design::H_FIELD + G8);
        b.field(b.x, b.w, "link_url", "Adresse (https://…)", old.map_or("", |l| &l.url));
        b.y += b.sc(design::H_FIELD + G8);
        end_form(b, form, "Enregistrer");
    }
}

fn checks(b: &mut Builder, app: &App, p: &model::Project) {
    if !section(b, app, "Tâches", p.checks.iter().filter(|c| !c.done).count(), Some((Act::AddCheck, "Ajouter une tâche")), None) {
        return;
    }
    let items: Vec<&model::Check> = p.checks.iter().collect();
    check_card(b, app, &items, Act::ToggleCheck, Form::Check, "check_edit");
    if app.form == Some(Form::NewCheck) {
        b.field(b.x, b.w, "check", "Nouvelle tâche, puis Entrée", "");
        b.y += b.sc(design::H_FIELD + G8);
    }
}

/// La note s'écrit dans la page ; avec plusieurs notes, des onglets choisissent celle montrée. Sa hauteur suit son texte.
fn notes(b: &mut Builder, app: &App, p: &model::Project) {
    let count = if p.notes.len() > 1 { p.notes.len() } else { 0 };
    if !section(b, app, "Notes", count, Some((Act::AddNote, "Nouvelle note")), None) {
        return;
    }
    if p.notes.len() > 1 {
        let gap = b.sc(G4);
        let n = p.notes.len() as i32;
        let w = ((b.w - (n - 1) * gap) / n).min(b.sc(G140));
        for (i, note) in p.notes.iter().enumerate() {
            let first: String = note.text.split_whitespace().take(3).collect::<Vec<_>>().join(" ");
            let label = [note.title.as_str(), first.as_str(), "Note vide"].into_iter().find(|s| !s.is_empty()).unwrap_or_default();
            let r = rect(b.x + i as i32 * (w + gap), b.y, w, b.sc(design::H_CONTROL_S));
            let (fill, text) = if app.note == Some(note.id) { (design::selected(), design::BODY_STRONG) } else { (oxyde_common::style::card(), design::BODY) };
            b.hit(r, Act::OpenNote(note.id), Some(fill), Some(design::bord()), design::fond_3());
            b.text(RECT { left: r.left + b.sc(G8), right: r.right - b.sc(G8), ..r }, label, text, design::texte(), LEFT);
        }
        b.y += b.sc(design::H_CONTROL_S + G6);
    }
    let pad = b.sc(G10);
    let shown = p.notes.iter().find(|n| Some(n.id) == app.note).map_or(String::new(), |n| n.text.replace("\r\n", "\n").replace('\r', "\n"));
    // une ligne d'avance pour écrire, entre un minimum et un maximum
    let body = (canvas::text_height(&shown, design::BODY, b.dpi, b.w - 2 * pad) + b.sc(G40)).clamp(b.sc(G100), b.sc(G320));
    let bar = b.sc(G36);
    let card = b.open_card();
    let tools = [(ic::BOLD, Format::Bold, "Gras (Ctrl+B)"), (ic::ITALIC, Format::Italic, "Italique (Ctrl+I)"), (ic::UNDERLINE, Format::Underline, "Souligné (Ctrl+U)"), (ic::STRIKETHROUGH, Format::Strike, "Barré"), (ic::BULLETS, Format::Bullets, "Liste à puces")];
    for (i, (g, f, tip)) in tools.into_iter().enumerate() {
        b.icon_button(rect(b.x + b.sc(G4) + i as i32 * b.sc(G32), b.y + b.sc(G4), b.sc(G28), b.sc(G28)), g, Act::Format(f), tip);
    }
    b.push(rect(b.x + 1, b.y + bar, b.w - 2, 1), Draw::Fill { color: design::divider(), radius: 0, border: None });
    b.scene.editor = Some(rect(b.x + pad, b.y + bar + b.sc(G8), b.w - 2 * pad, body));
    b.y += bar + body + b.sc(G16);
    b.close_card(card);
}

fn reminders(b: &mut Builder, app: &App, p: &model::Project) {
    let waiting = p.reminders.iter().filter(|r| !r.notified).count();
    if !section(b, app, "Rappels", waiting, Some((Act::AddReminder, "Nouveau rappel")), None) {
        return;
    }
    let mut sorted: Vec<&model::Reminder> = p.reminders.iter().collect();
    sorted.sort_by(|a, b| (a.notified, &a.at).cmp(&(b.notified, &b.at)));
    if !sorted.is_empty() {
        let card = b.open_card();
        for (i, r) in sorted.iter().enumerate() {
            let (g, color, text) = if r.notified { (ic::CHECK, design::discret(), design::atone()) } else { (ic::BELL, design::principal(), design::texte()) };
            let sub = (model::when_fr(&r.at), design::atone());
            card_row(b, i == 0, Act::EditReminder(r.id), Draw::Glyph { g, px: design::ICON_S, color }, &r.text, text, Some(sub), 0);
        }
        b.close_card(card);
    }
    if let Some(Form::Reminder(edit)) = app.form {
        reminder_form(b, app, edit.and_then(|i| p.reminders.iter().find(|r| r.id == i)));
    }
}

/// La saisie d'un rappel, de projet ou de l'accueil.
pub(super) fn reminder_form(b: &mut Builder, app: &App, old: Option<&model::Reminder>) {
    let form = begin_form(b, if old.is_some() { "Modifier le rappel" } else { "Nouveau rappel" });
    b.field(b.x, b.w, "rem_text", "Texte du rappel", old.map_or("", |r| &r.text));
    b.y += b.sc(design::H_FIELD + G8);
    let half = (b.w - b.sc(G8)) / 2;
    let time = old.and_then(|r| r.at.get(11..)).unwrap_or("09:00");
    b.field(b.x, half, "rem_date", "JJ/MM/AAAA", &app.picked.map_or(String::new(), Day::fr));
    b.field(b.x + half + b.sc(G8), half, "rem_time", "HH:MM", time);
    b.y += b.sc(design::H_FIELD + G8);
    calendar(b, app);
    end_form(b, form, "Enregistrer");
}

fn calendar(b: &mut Builder, app: &App) {
    const MONTHS: [&str; 12] = ["Janvier", "Février", "Mars", "Avril", "Mai", "Juin", "Juillet", "Août", "Septembre", "Octobre", "Novembre", "Décembre"];
    let month = app.month;
    let h = b.sc(design::H_CONTROL_S);
    b.icon_button(rect(b.x, b.y, h, h), ic::CHEVRON_LEFT, Act::Month(-1), "Mois précédent");
    b.text(rect(b.x, b.y, b.w, h), format!("{} {}", MONTHS[(month.m - 1) as usize], month.y), design::BODY_STRONG, design::texte(), CENTER);
    b.icon_button(rect(b.x + b.w - h, b.y, h, h), ic::CHEVRON_RIGHT, Act::Month(1), "Mois suivant");
    b.y += h;
    let cell = b.w / 7;
    for (i, d) in ["Lu", "Ma", "Me", "Je", "Ve", "Sa", "Di"].iter().enumerate() {
        b.text(rect(b.x + i as i32 * cell, b.y, cell, h), *d, design::CAPTION, design::atone(), CENTER);
    }
    b.y += h;
    let first = Day { d: 1, ..month }.weekday() as i32;
    for d in 1..=month.month_len() {
        let at = first + d as i32 - 1;
        let day = Day { d, ..month };
        let r = rect(b.x + (at % 7) * cell, b.y + (at / 7) * h, cell, h);
        let chosen = app.picked == Some(day);
        let fill = if chosen { Some(design::principal()) } else { (day == app.today).then(design::selected) };
        b.hit(r, Act::PickDay(day.iso()), fill, None, if chosen { design::principal() } else { design::fond_3() });
        b.text(r, d.to_string(), design::CAPTION, if chosen { design::sur_principal() } else if day < app.today { design::atone() } else { design::texte() }, CENTER);
    }
    b.y += (first + month.month_len() as i32 + 6) / 7 * h + b.sc(G4);
}

/// Le symbole d'une pièce jointe d'après son extension.
fn file_glyph(name: &str) -> &'static str {
    let ext = name.rsplit('.').next().unwrap_or("").to_ascii_lowercase();
    match ext.as_str() {
        "png" | "jpg" | "jpeg" | "gif" | "bmp" | "webp" | "heic" => ic::PICTURE,
        "zip" | "7z" | "rar" => ic::ARCHIVE,
        "mp4" | "mov" | "avi" | "mkv" => ic::VIDEO,
        "mp3" | "wav" | "flac" => ic::MUSIC,
        _ => ic::FILE,
    }
}

fn pieces(b: &mut Builder, app: &App, id: u64) {
    let files = store::pieces(&app.dir, id);
    if !section(b, app, "Pièces jointes", files.len(), Some((Act::AddPiece, "Joindre un fichier")), None) {
        return;
    }
    if !files.is_empty() {
        let card = b.open_card();
        for (i, (name, size)) in files.iter().enumerate() {
            let shown = if *size >= 1 << 20 { format!("{:.1} Mo", *size as f64 / (1 << 20) as f64).replace('.', ",") } else { format!("{} Ko", size.div_ceil(1024).max(1)) };
            let glyph = file_glyph(name);
            let color = design::glyphe_teinte(glyph).unwrap_or_else(design::atone);
            card_row(b, i == 0, Act::OpenPiece(name.clone()), Draw::Glyph { g: glyph, px: design::ICON_S, color }, name, design::texte(), Some((shown, design::atone())), 0);
        }
        b.close_card(card);
    }
    b.text(rect(b.x, b.y, b.w, b.sc(G20)), "Aussi : Ctrl+V ou glisser-déposer. 50 Mo au plus.", design::CAPTION, design::atone(), LEFT);
    b.y += b.sc(G20);
}

