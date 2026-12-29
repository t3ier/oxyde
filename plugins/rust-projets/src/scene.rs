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
    Add,
    NewProject,
    NewTask,
    StateMenu,
    Toggle(State),
    Open(u64),
    Rename,
    SetState(State),
    AddLink,
    ToggleTasks,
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
    Fill { color: u32, radius: i32, border: Option<u32> },
    Text { s: String, t: Type, color: u32, flags: u32 },
    Glyph { g: &'static str, px: i32, color: u32 },
    /// L'icône mise en cache d'un site, sinon le symbole de lien.
    SiteIcon(PathBuf),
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

    /// Un champ encadré pleine largeur à la position courante ; `y` avance.
    pub fn field(&mut self, x: i32, w: i32, key: &'static str, hint: &'static str, initial: &str) {
        let h = self.sc(design::H_FIELD);
        let r = rect(x, self.y, w, h);
        self.push(r, Draw::Fill { color: oxyde_common::style::card(), radius: design::R_CONTROL, border: Some(design::bord()) });
        let inner = rect(x + self.sc(G10), self.y + self.sc(G6), w - self.sc(G20), h - self.sc(G12));
        self.scene.fields.push(Field { key, r: inner, hint, initial: initial.to_string(), scroll: self.scroll });
    }
}
