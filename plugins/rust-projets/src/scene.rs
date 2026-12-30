//! Ce qu'un écran montre : une liste d'éléments positionnés, chacun éventuellement cliquable. La mise en page la construit, le
//! dessin et la souris la relisent.
use crate::{model::State, status::Mark};
use oxyde_common::design::{self, Type, gab::*};
use std::path::PathBuf;
use windows_sys::Win32::Foundation::RECT;

#[derive(Clone, PartialEq, Debug)]
pub enum Act {
    Pin,
    Back,
    Menu,
    CloseMenu,
    /// Une surface qui ne fait rien (le fond du menu).
    Inert,
    /// Une ligne qui n'agit que par ses boutons.
    Row,
    Show(Page),
    AddPiece,
    Restore(u64),
    Purge(u64),
    EmptyTrash,
    ClearSearch,
    /// Le bouton « Annuler » du bandeau.
    Undo,
    NewProject,
    NewTask,
    /// Un rappel hors de tout projet.
    NewReminder,
    ToggleReminder(u64),
    /// Le bouton « + » de l'accueil : une tâche, un rappel ou un projet.
    AddMenu,
    StateMenu,
    /// Plier ou déplier le groupe d'une page.
    Toggle(Page, Mark),
    Open(u64),
    Rename,
    SetState(State),
    AddLink,
    ToggleTask(u64),
    OpenLink(u64),
    OpenAll,
    ToggleCheck(u64),
    /// Plier ou déplier une section de la fiche.
    Fold(&'static str),
    AddCheck,
    AddNote,
    OpenNote(u64),
    Format(Format),
    AddReminder,
    EditReminder(u64),
    Month(i32),
    PickDay(String),
    OpenPiece(String),
    Validate,
    Cancel,
}

/// Les pages du menu de gauche.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    List,
    Tasks,
    Reminders,
    Home,
    Trash,
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Format {
    Bold,
    Italic,
    Underline,
    Strike,
    Bullets,
}

pub enum Draw {
    Nothing,
    /// Le voile posé sur la page quand le menu est ouvert.
    Scrim,
    Fill { color: u32, radius: i32, border: Option<u32> },
    Text { s: String, t: Type, color: u32, flags: u32 },
    Glyph { g: &'static str, px: i32, color: u32 },
    /// L'icône mise en cache d'un site, sinon le symbole de lien.
    SiteIcon(PathBuf),
    /// La barre du bandeau « Annuler », remplie selon le temps écoulé depuis cet instant.
    Countdown(std::time::Instant),
    /// Une pastille d'état ou de tâche, centrée.
    Mark(Mark),
}

pub struct Item {
    pub r: RECT,
    pub draw: Draw,
    pub act: Option<Act>,
    /// Fond au survol (élément cliquable).
    pub hover: Option<u32>,
    /// Défile avec le corps de la page.
    pub scroll: bool,
}

/// Un champ de saisie attendu à cet endroit ; la fenêtre crée, déplace ou détruit les contrôles d'après la liste.
pub struct Field {
    pub key: &'static str,
    pub r: RECT,
    /// Le cadre dessiné autour du champ (bordure de focus).
    pub outer: RECT,
    pub hint: &'static str,
    pub initial: String,
    pub scroll: bool,
}

#[derive(Default)]
pub struct Scene {
    pub items: Vec<Item>,
    pub fields: Vec<Field>,
    pub height: i32,
    /// Infobulles : l'action de l'élément survolé et le texte à montrer.
    pub tips: Vec<(Act, String)>,
    /// La place de l'éditeur de note, en coordonnées de la page.
    pub editor: Option<RECT>,
}

impl Scene {
    /// L'élément `n` est-il éclairé quand la souris est sur `hover` ? Une ligne le reste sous ses propres boutons.
    pub fn lit(&self, n: usize, hover: Option<usize>) -> bool {
        let Some(h) = hover else { return false };
        let (row, over) = (&self.items[n], &self.items[h].r);
        h == n || (row.act == Some(Act::Row) && over.left >= row.r.left && over.right <= row.r.right && over.top >= row.r.top && over.bottom <= row.r.bottom)
    }
}

/// Construction : coordonnées en pixels réels, `y` descend au fil des ajouts.
pub struct Builder {
    pub scene: Scene,
    pub dpi: i32,
    pub x: i32,
    pub w: i32,
    pub y: i32,
    pub scroll: bool,
}

#[derive(Clone, Copy, PartialEq)]
pub enum Kind {
    Primary,
    Secondary,
    Quiet,
    Selected,
}

pub fn rect(x: i32, y: i32, w: i32, h: i32) -> RECT {
    RECT { left: x, top: y, right: x + w, bottom: y + h }
}

impl Builder {
    pub fn sc(&self, v: i32) -> i32 {
        v * self.dpi / 96
    }

    pub fn push(&mut self, r: RECT, draw: Draw) {
        self.scene.items.push(Item { r, draw, act: None, hover: None, scroll: self.scroll });
    }

    /// Une zone cliquable ; `color` est son fond (aucun si `None`).
    pub fn hit(&mut self, r: RECT, act: Act, color: Option<u32>, border: Option<u32>, hover: u32) {
        let draw = color.map_or(Draw::Nothing, |color| Draw::Fill { color, radius: design::R_CONTROL, border });
        self.scene.items.push(Item { r, draw, act: Some(act), hover: Some(hover), scroll: self.scroll });
    }

    pub fn text(&mut self, r: RECT, s: impl Into<String>, t: Type, color: u32, flags: u32) {
        self.push(r, Draw::Text { s: s.into(), t, color, flags });
    }

    pub fn glyph(&mut self, r: RECT, g: &'static str, color: u32) {
        self.push(r, Draw::Glyph { g, px: design::ICON_S, color });
    }

    /// Bouton : icône facultative et libellé facultatif.
    pub fn button(&mut self, r: RECT, glyph: Option<&'static str>, label: &str, kind: Kind, act: Act) {
        let (fill, border, color, hover) = match kind {
            Kind::Primary => (Some(design::principal()), None, design::sur_principal(), design::principal_2()),
            Kind::Selected => (Some(design::principal()), None, design::sur_principal(), design::principal()),
            Kind::Secondary => (Some(oxyde_common::style::card()), Some(design::bord()), design::texte(), design::fond_3()),
            Kind::Quiet => (None, None, design::texte(), design::fond_3()),
        };
        self.hit(r, act, fill, border, hover);
        match glyph {
            Some(g) if label.is_empty() => self.glyph(r, g, color),
            Some(g) => {
                self.glyph(rect(r.left + self.sc(G8), r.top, self.sc(G16), r.bottom - r.top), g, color);
                self.text(RECT { left: r.left + self.sc(G30), right: r.right - self.sc(G8), ..r }, label, design::BODY_STRONG, color, crate::canvas::LEFT);
            }
            None => self.text(r, label, design::BODY_STRONG, color, crate::canvas::CENTER),
        }
    }

    /// Ouvre une carte à la position courante ; `close_card` lui donne sa hauteur.
    pub fn open_card(&mut self) -> usize {
        let at = self.scene.items.len();
        self.push(rect(self.x, self.y, self.w, 0), Draw::Fill { color: oxyde_common::style::card(), radius: design::R_CARD, border: Some(design::bord()) });
        at
    }

    pub fn close_card(&mut self, at: usize) {
        self.scene.items[at].r.bottom = self.y;
        self.y += self.sc(G8);
    }

    /// Un bouton à icône seule : toujours avec son infobulle.
    pub fn icon_button(&mut self, r: RECT, glyph: &'static str, act: Act, tip: &str) {
        self.scene.tips.push((act.clone(), tip.to_string()));
        self.button(r, Some(glyph), "", Kind::Quiet, act);
    }

    /// Le même sur une ligne éclairée : son survol est un cran plus marqué.
    pub fn row_button(&mut self, r: RECT, glyph: &'static str, act: Act, tip: &str) {
        self.scene.tips.push((act.clone(), tip.to_string()));
        self.hit(r, act, None, None, design::selected());
        self.glyph(r, glyph, design::texte());
    }

    /// Un champ encadré à la position courante ; `y` ne bouge pas.
    pub fn field(&mut self, x: i32, w: i32, key: &'static str, hint: &'static str, initial: &str) {
        let pad = self.sc(G10);
        self.field_padded(x, w, key, hint, initial, pad, pad);
    }

    #[allow(clippy::too_many_arguments)]
    pub fn field_padded(&mut self, x: i32, w: i32, key: &'static str, hint: &'static str, initial: &str, left: i32, right: i32) {
        let h = self.sc(design::H_FIELD);
        let r = rect(x, self.y, w, h);
        self.push(r, Draw::Fill { color: oxyde_common::style::card(), radius: design::R_CONTROL, border: Some(design::bord()) });
        // le champ de Windows écrit en haut de sa zone : on la centre dans le cadre
        let line = self.sc(G18);
        let inner = rect(x + left, self.y + (h - line) / 2, w - left - right, line);
        self.scene.fields.push(Field { key, r: inner, outer: r, hint, initial: initial.to_string(), scroll: self.scroll });
    }
}
