//! La boîte de confirmation.
use super::*;

pub(super) const DLG_W: f32 = 520.0;
pub(super) const DLG_CHROME: f32 = 146.0; // l'en-tête au-dessus du contenu, les boutons dessous
pub(super) const DCARD_PAD: f32 = 12.0;
pub(super) const ITEM_X: f32 = DCARD_PAD + 20.0; // la colonne des puces, puis le texte

pub(super) fn group_gap(prev: Option<&Group>, g: &Group) -> f32 {
    match (prev, g) {
        (None, _) => 0.0,
        (_, Group::Module(..)) => 16.0,
        _ => 8.0,
    }
}

pub(super) unsafe fn group_h(ui: &Ui, g: &Group, cw: f32) -> f32 {
    match g {
        Group::Module(..) => 44.0,
        Group::Para(t) => ui.measure(t, BODY, cw).max(18.0),
        Group::Card { items, .. } => {
            let text: f32 = items.iter().map(|t| ui.measure(t, BODY, cw - ITEM_X - DCARD_PAD).max(18.0)).sum();
            DCARD_PAD + 20.0 + 6.0 + text + 6.0 * items.len().saturating_sub(1) as f32 + DCARD_PAD
        }
    }
}

pub(crate) fn dialog_boxes(w: f32, h: f32) -> (Box4, Box4, Box4) {
    let (dw, dh) = (DLG_W, DH.get());
    let (l, t) = ((w - dw) / 2.0, (h - dh) / 2.0 + BAR_H / 2.0);
    let (bt, r) = (t + dh - 20.0 - BTN_H, l + dw - 20.0);
    ([l, t, l + dw, t + dh], [r - 120.0 - 8.0 - 130.0, bt, r - 120.0 - 8.0, bt + BTN_H], [r - 120.0, bt, r, bt + BTN_H])
}

pub(super) unsafe fn draw_dialog(f: &mut Frame, w: f32, h: f32, d: &Dialog) {
    let ui = f.ui;
    // la boîte est aussi haute que son contenu (jusqu'à h - 60) : on mesure d'abord, puis on la place
    let cw = DLG_W - 48.0;
    let mut y = 0.0f32;
    let mut laid: Vec<(f32, f32)> = Vec::new();
    for (k, g) in d.groups.iter().enumerate() {
        y += group_gap(k.checked_sub(1).map(|p| &d.groups[p]), g);
        let gh = group_h(ui, g, cw);
        laid.push((y, gh));
        y += gh;
    }
    DH.set((y + DLG_CHROME).clamp(240.0, h - 60.0));
    f.begin_modal();
    ui.shape([0.0, 0.0, w, h], 0.0, argb(design::voile(), design::voile_alpha()));
    f.block([0.0, 0.0, w, h]);
    let (db, cancel, okb) = dialog_boxes(w, h);
    ui.shadow(db, R_WINDOW as f32);
    ui.round(db, R_WINDOW as f32, f.surface(), design::bord());
    ui.text(&d.title, [db[0] + 24.0, db[1] + 20.0, db[2] - 24.0, db[1] + 46.0], HEADING, design::texte(), T_L);
    if !d.sub.is_empty() {
        ui.text(&d.sub, [db[0] + 24.0, db[1] + 46.0, db[2] - 24.0, db[1] + 66.0], CAPTION, design::atone(), T_L);
    }
    let view = [db[0] + 24.0, db[1] + 74.0, db[2] - 24.0, cancel[1] - 16.0];
    let max = (y - (view[3] - view[1])).max(0.0);
    DMAX.set(max);
    let sc = DSCROLL.get().clamp(0.0, max);
    DSCROLL.set(sc);
    ui.clip(view);
    for (g, &(gy, gh)) in d.groups.iter().zip(&laid) {
        let top = view[1] + gy - sc;
        if top + gh < view[1] || top > view[3] {
            continue;
        }
        let x = view[0];
        match g {
            Group::Module(i, enable) => {
                ui.glyph(PLUGINS[*i].glyph, [x, top + 2.0, x + 24.0, top + 26.0], 20, design::texte_2());
                ui.text(PLUGINS[*i].label, [x + 34.0, top, x + cw - 110.0, top + 24.0], SECTION, design::texte(), T_L);
                let (word, tone) = if *enable { ("Activation", Tone::Succes) } else { ("Désactivation", Tone::Neutral) };
                let pw = f.pill_w(word);
                f.pill(x + cw - pw, top + 12.0, word, tone);
                ui.text(PLUGINS[*i].desc, [x + 34.0, top + 24.0, x + cw, top + 44.0], CAPTION, design::atone(), T_L);
            }
            Group::Para(t) => ui.text(t, [x, top, x + cw, top + gh], BODY, design::texte_2(), T_WRAP),
            Group::Card { sec, title, items } => {
                ui.round([x, top, x + cw, top + gh], R_CARD as f32, design::fond_3(), design::bord());
                let c = sec.color();
                ui.glyph(sec.glyph(), [x + DCARD_PAD, top + DCARD_PAD, x + DCARD_PAD + 16.0, top + DCARD_PAD + 20.0], 14, c);
                ui.text(title, [x + ITEM_X, top + DCARD_PAD, x + cw - DCARD_PAD, top + DCARD_PAD + 20.0], SECTION, design::texte(), T_L);
                let mut iy = top + DCARD_PAD + 20.0 + 6.0;
                for t in items {
                    let ih = ui.measure(t, BODY, cw - ITEM_X - DCARD_PAD).max(18.0);
                    ui.disc(x + ITEM_X - 8.0, iy + 9.0, 2.0, c); // la puce
                    ui.text(t, [x + ITEM_X, iy, x + cw - DCARD_PAD, iy + ih], BODY, design::texte(), T_WRAP);
                    iy += ih + 6.0;
                }
            }
        }
    }
    ui.unclip();
    scrollbar(ui, [view[0], view[1], view[2] + 16.0, view[3]], sc, max);
    if !matches!(d.act, Act2::Info) {
        f.button(cancel, "Annuler", Btn::Secondary, false, true, Rc::new(|_| unsafe { close_dialog(main_hwnd(), false) }));
        f.mark_nav();
    }
    f.button(okb, &d.ok, if d.danger { Btn::Danger } else { Btn::Primary }, false, true, Rc::new(|_| unsafe { close_dialog(main_hwnd(), true) })); // en aperçu, close_dialog n'agit pas
    f.mark_nav();
}
