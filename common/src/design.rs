//! La charte graphique d'Oxyde : les jetons (espacements, rayons, typographie, couleurs d'état) et les icônes
//! que **tous** les programmes utilisent. Voir docs/CHARTE.md.
//!
//! Règle unique : aucun programme ne code une taille, un rayon, une police, une couleur d'état ou un glyphe en dur.
//! Il demande ici. Charte = typographie et métriques de Windows 11 (Segoe UI Variable, rampe officielle ;
//! docs/CHARTE.md) : jetons dans `tok`, rôles nommés plus bas.
use crate::style::{mix, rgb, style};

// ---- Espacements (px logiques à 96 dpi ; échelle fermée, ESP-1) ---------------------------------------------

pub const ESP_2: i32 = 2;
pub const ESP_4: i32 = 4;
pub const ESP_6: i32 = 6;
pub const ESP_8: i32 = 8;
pub const ESP_10: i32 = 10;
pub const ESP_12: i32 = 12;
pub const ESP_14: i32 = 14;
pub const ESP_16: i32 = 16;
pub const ESP_20: i32 = 20;
pub const ESP_24: i32 = 24;
pub const ESP_28: i32 = 28;
// alias de l'échelle ci-dessus
pub const SP_1: i32 = ESP_4;
pub const SP_2: i32 = ESP_8;
pub const SP_3: i32 = ESP_12;
pub const SP_4: i32 = ESP_16;
pub const SP_5: i32 = ESP_24;
pub const SP_6: i32 = ESP_28;

// ---- Mélanges de couleurs (MIX) : la part de la 2e couleur dans `Rgb::lerp` / `mix`. Jamais de pourcentage en littéral ------

/// Halo du focus : l'orange sur la surface qui porte le contrôle.
pub const MIX_HALO: f32 = 0.25;
/// Élément actif d'une navigation : de `fond_3` vers `bord`.
pub const MIX_SELECTED: f32 = 0.5;
/// Grille d'un graphique : fond de carte vers bordure.
pub const MIX_GRID: f32 = 0.55;
/// Remplissage sous une courbe : fond de carte vers couleur de la courbe.
pub const MIX_AREA: f32 = 0.12;
/// Élément désactivé : couleur vers fond.
pub const MIX_OFF: f32 = 0.5;
/// Survol d'une cellule d'une colonne ou d'une rangée d'en-tête : vers le texte.
pub const MIX_HOVER: f32 = 0.05;
/// Survol d'une cellule teintée : vers le texte, plus discret.
pub const MIX_HEAT_HOVER: f32 = 0.04;

// ---- Rayons -------------------------------------------------------------------------------------------------------------

/// Boutons, champs, petits éléments d'une carte : 6 (un peu plus arrondi que les 4 de Windows 11, voulu).
pub const R_CONTROL: i32 = 6;
/// Cartes, panneaux, menus déroulants (Windows 11 : 8).
pub const R_CARD: i32 = 8;
/// Fenêtres flottantes (carte de recherche, volets de la barre) : 8 comme Windows 11.
pub const R_WINDOW: i32 = 8;
/// Élément dans une liste ou un menu, action-texte.
pub const R_ITEM: i32 = 6;
/// Piste de progression.
pub const R_TRACK: i32 = 2;
/// Pastilles, interrupteurs, champs de recherche, fil d'Ariane : moitié de la hauteur.
pub const R_PILL: i32 = 999;

// ---- Hauteurs et largeurs (HAU-1) ---------------------------------------------------------------------------------------

/// Barre d'application et rangée du haut de Fichiers (Windows 11 : 48).
pub const H_APPBAR: i32 = 48;
/// Barre de commandes (Windows 11 : 48).
pub const H_COMMANDBAR: i32 = 48;
/// Bouton de fenêtre de Fichiers (Réduire, Agrandir, Fermer) : 46 × 48, sans rayon (les autres fenêtres : `frame`, 46 × 40).
pub const W_WINDOW_BTN: i32 = 46;
pub const H_WINDOW_BTN: i32 = H_APPBAR;
/// Contrôle : bouton, champ, liste, onglet, fil d'Ariane, ligne du menu latéral.
pub const H_CONTROL: i32 = 32;
/// Petit contrôle : petit bouton, ligne de liste ou de panneau.
pub const H_CONTROL_S: i32 = 28;
pub const H_BUTTON: i32 = H_CONTROL;
pub const H_FIELD: i32 = H_CONTROL;
/// Ligne de liste : 40 comme les listes de Windows 11 (28 pour la version dense).
pub const H_ROW: i32 = 40;
pub const H_ROW_S: i32 = 28;
/// En-tête de colonne d'un tableau.
pub const H_HEADER: i32 = 32;
/// Pastille, touche de raccourci.
pub const H_PILL: i32 = 20;
/// Menu latéral des programmes d'outil (explorateur, gestionnaire des tâches).
pub const W_SIDEBAR: i32 = 216;
/// Menu latéral de l'application Oxyde : 232, parce que « Gestionnaire des tâches » (14/600, ~170 px) doit tenir sans « … »
/// entre l'icône (36 px) et les marges (6 + 17 px). Ajouter un module au libellé plus long : mesurer, puis élargir ici.
pub const W_SIDEBAR_APP: i32 = 232;
/// Interrupteur : piste en pilule.
pub const SWITCH_W: i32 = 40;
pub const SWITCH_H: i32 = 20;
/// Ombre forte (ce qui flotte seulement) : décalage vertical et flou, en px logiques ; opacité par `shadow_alpha()`.
pub const SHADOW_Y: i32 = 12;
pub const SHADOW_BLUR: i32 = 32;
/// Taille des icônes : listes et barres d'outils / navigation / en-têtes.
pub const ICON_S: i32 = 16;
pub const ICON_M: i32 = 20;
pub const ICON_L: i32 = 24;
/// Icône d'un état vide (24 à 36 px).
pub const ICON_XL: i32 = 36;

// ---- Typographie : rampe officielle de Windows 11 (Segoe UI Variable ; graisses 400 et 600 seulement) --------------------

/// Un cran de l'échelle typographique : taille (px logiques), graisse GDI. La face (Small / Text / Display) suit la taille.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct Type {
    pub px: i32,
    pub weight: i32,
    pub display: bool,
}

/// Caption 12/400 : aide, note, valeur secondaire, pastille.
pub const CAPTION: Type = Type { px: 12, weight: 400, display: false };
/// 12/600 : pastille, libellé de champ, petit bouton.
pub const CAPTION_STRONG: Type = Type { px: 12, weight: 600, display: false };
/// En-têtes de colonnes : 12/400 + `atone()`, sans capitales ni espacement (l'Explorateur de Windows 11 les écrit en normal).
pub const COLUMN_HEAD: Type = CAPTION;
/// Texte des listes de fichiers et du volet de navigation : 12/400, mesuré sur l'Explorateur de Windows 11 (13 px pour le fil
/// d'Ariane et la barre de commandes).
pub const FILE_TEXT: Type = CAPTION;
/// 13/400 : texte courant, cellule, bouton, champ.
pub const BODY: Type = Type { px: 13, weight: 400, display: false };
/// 13/600 : rare, nom par défaut d'un menu ; jamais un libellé ni un bouton.
pub const BODY_STRONG: Type = Type { px: 13, weight: 600, display: false };
/// 13/400 : titre de section et de carte (le gras est réservé aux titres de page et de boîte de dialogue).
pub const SECTION: Type = Type { px: 13, weight: 400, display: false };
/// 12/600 : nom de l'application dans la rangée du haut.
pub const APPNAME: Type = Type { px: 12, weight: 600, display: false };
/// 14/400 : texte d'introduction, intitulé d'un groupe de cartes.
pub const BODY_LARGE: Type = Type { px: 14, weight: 400, display: false };
/// 14/600 : titre d'un état vide ou d'une popup.
pub const HEADING: Type = Type { px: 14, weight: 600, display: false };
/// 16/600 : titre de fiche, de fenêtre d'outil.
pub const SUBTITLE: Type = Type { px: 16, weight: 600, display: false };
/// Même cran que `SUBTITLE` : titre de fenêtre d'outil.
pub const TITLE: Type = SUBTITLE;
/// 20/600 : réservé (trop épais à côté de Fichiers pour un titre de page).
pub const TITLE_LARGE: Type = DISPLAY;
/// Grand chiffre : 20/600.
pub const DISPLAY: Type = Type { px: 20, weight: 600, display: true };
/// 68/600 : chiffre héros (rare).
pub const DISPLAY_XL: Type = Type { px: 68, weight: 600, display: true };

impl Type {
    /// La famille de ce cran : Manrope (embarquée) pour toutes les tailles ; repli Segoe UI.
    pub fn face(self) -> &'static str {
        use crate::style::{display_sans_face, small_sans_face};
        if self.px >= 20 {
            display_sans_face()
        } else if self.px <= 12 {
            small_sans_face()
        } else {
            crate::style::sans_face()
        }
    }
}

fn font_file(name: &str) -> bool {
    std::env::var_os("WINDIR").is_some_and(|w| std::path::PathBuf::from(w).join("Fonts").join(name).is_file())
}

/// Police à chasse fixe : Cascadia Mono (Windows 11) sinon Consolas.
pub fn mono_face() -> &'static str {
    static F: std::sync::OnceLock<&str> = std::sync::OnceLock::new();
    F.get_or_init(|| if font_file("CascadiaMono.ttf") || font_file("CascadiaMonoPL.ttf") { "Cascadia Mono" } else { "Consolas" })
}

// ---- Jetons de couleur (source unique, clair et sombre) -----------------------------

/// Les jetons de la charte, un jeu par thème. Seul endroit où figurent des valeurs de couleur de la charte.
pub mod tok {
    /// `0xRRGGBB` -> COLORREF (0x00BBGGRR).
    pub const fn hex(c: u32) -> u32 {
        (c >> 16 & 255) | (c & 0xFF00) | (c & 255) << 16
    }

    pub struct Tokens {
        pub anthracite: u32,
        pub anthracite_2: u32,
        pub sur_anthracite: u32,
        pub texte: u32,
        pub texte_2: u32,
        pub atone: u32,
        pub discret: u32,
        pub fond: u32,
        pub fond_2: u32,
        pub fond_3: u32,
        pub bord: u32,
        pub succes: u32,
        pub succes_doux: u32,
        pub alerte: u32,
        pub alerte_doux: u32,
        pub erreur: u32,
        pub erreur_doux: u32,
        pub info: u32,
        pub info_doux: u32,
        pub barre: u32,
        pub sur_barre: u32,
        pub voile: u32,
    }

    /// L'orange ne change jamais : focus clavier et progression seulement (COU-5).
    pub const ORANGE: u32 = hex(0xF18F07);
    /// Opacité du voile (0..255) : 0,45 en clair, 0,6 en sombre.
    pub const VOILE_ALPHA: [u8; 2] = [115, 153];

    pub const LIGHT: Tokens = Tokens {
        anthracite: hex(0x2B2F36),
        anthracite_2: hex(0x3A3F47),
        sur_anthracite: hex(0xFFFFFF),
        texte: hex(0x2B2F36),
        texte_2: hex(0x555B63),
        atone: hex(0x666D74),
        discret: hex(0x9AA1A9),
        fond: hex(0xFFFFFF),
        fond_2: hex(0xF7F8FA),
        fond_3: hex(0xF2F4F7),
        bord: hex(0xE4E7EC),
        succes: hex(0x1A7741),
        succes_doux: hex(0xE8F5EE),
        alerte: hex(0x8F6400),
        alerte_doux: hex(0xFFF6D6),
        erreur: hex(0xC0392B),
        erreur_doux: hex(0xFBECEA),
        info: hex(0x1C6D9E),
        info_doux: hex(0xEAF2F8),
        barre: hex(0x2B2F36),
        sur_barre: hex(0xFFFFFF),
        voile: hex(0x1E2228),
    };

    pub const DARK: Tokens = Tokens {
        anthracite: hex(0xE6E8EB),
        anthracite_2: hex(0xC3C8CE),
        sur_anthracite: hex(0x1E2228),
        texte: hex(0xE6E8EB),
        texte_2: hex(0xC3C8CE),
        atone: hex(0x9AA1A9),
        discret: hex(0x7A828B),
        fond: hex(0x1E2228),
        fond_2: hex(0x252A31),
        fond_3: hex(0x2C323A),
        bord: hex(0x363C45),
        succes: hex(0x5CC98A),
        succes_doux: hex(0x163024),
        alerte: hex(0xF2CB4E),
        alerte_doux: hex(0x372E0A),
        erreur: hex(0xF08A7E),
        erreur_doux: hex(0x3A1F1C),
        info: hex(0x6DB3E0),
        info_doux: hex(0x16293A),
        barre: hex(0x252A31),
        sur_barre: hex(0xE6E8EB),
        voile: hex(0x000000),
    };
}

/// Les jetons du thème courant (clair ou sombre).
fn tokens() -> &'static tok::Tokens {
    if style().light() { &tok::LIGHT } else { &tok::DARK }
}

// ---- Rôles de la charte (CHARTE.md § Couleurs) ----------------------------------------------------------------------------

/// Anthracite : bouton primaire, sélection, élément actif (clair #2B2F36, sombre #E6E8EB). Jamais du texte courant.
pub fn anthracite() -> u32 {
    tokens().anthracite
}
/// Survol / appui de l'anthracite.
pub fn anthracite_2() -> u32 {
    tokens().anthracite_2
}
/// Texte et glyphes posés sur l'anthracite.
pub fn sur_anthracite() -> u32 {
    tokens().sur_anthracite
}
/// Orange `#F18F07` : focus clavier et progression, rien d'autre (COU-5).
pub fn orange() -> u32 {
    tok::ORANGE
}
/// Halo du focus : l'orange sur la surface qui porte le contrôle.
pub fn focus_halo() -> u32 {
    mix(card(), tok::ORANGE, MIX_HALO)
}
/// Texte courant.
pub fn texte() -> u32 {
    tokens().texte
}
/// Valeur secondaire.
pub fn texte_2() -> u32 {
    tokens().texte_2
}
/// Numéros, en-têtes de colonnes, aides (jamais un texte long).
pub fn atone() -> u32 {
    tokens().atone
}
/// Bordure au survol, icône d'état vide, séparateur du fil. **Jamais du texte.**
pub fn discret() -> u32 {
    tokens().discret
}
/// Fond des cartes et des pages (blanc en clair, #1E2228 en sombre).
pub fn fond() -> u32 {
    tokens().fond
}
/// Fond général de la fenêtre en clair (#F7F8FA), carte en sombre.
pub fn fond_2() -> u32 {
    tokens().fond_2
}
/// Survol, élément actif, piste.
pub fn fond_3() -> u32 {
    tokens().fond_3
}
/// Toute bordure de 1 px ; fond d'une pastille neutre.
pub fn bord() -> u32 {
    tokens().bord
}
/// Réussi, prêt, en cours. Les quatre couleurs d'état ne servent qu'à dire un état (jamais la sélection ni la décoration).
pub fn succes() -> u32 {
    tokens().succes
}
/// Partiel, en attente, à vérifier : ambre jaune (#8F6400 / #F2CB4E), distinct de l'orange du focus (#F18F07).
pub fn alerte() -> u32 {
    tokens().alerte
}
/// Échec, retard, suppression.
pub fn erreur() -> u32 {
    tokens().erreur
}
/// État normal à connaître.
pub fn info() -> u32 {
    tokens().info
}
pub fn succes_doux() -> u32 {
    tokens().succes_doux
}
pub fn alerte_doux() -> u32 {
    tokens().alerte_doux
}
pub fn erreur_doux() -> u32 {
    tokens().erreur_doux
}
pub fn info_doux() -> u32 {
    tokens().info_doux
}
/// Barre d'application : TOUJOURS sombre (#2B2F36 en clair, #252A31 en sombre).
pub fn barre() -> u32 {
    tokens().barre
}
/// Texte et icônes sur la barre.
pub fn sur_barre() -> u32 {
    tokens().sur_barre
}
/// Barre de titre des fenêtres (Fichiers, gestionnaire des tâches, Oxyde, Photos) : suit le thème comme la rangée d'onglets de
/// l'application Fichiers (`fond_2` en clair, `fond` en sombre). `barre()` ne sert qu'à la barre des tâches d'Oxyde.
pub fn titre() -> u32 {
    pal().bg
}
/// Texte et boutons sur la barre de titre.
pub fn sur_titre() -> u32 {
    texte()
}
/// Voile derrière une fenêtre modale : couleur ; l'opacité est `voile_alpha()`.
pub fn voile() -> u32 {
    tokens().voile
}
pub fn voile_alpha() -> u8 {
    tok::VOILE_ALPHA[(!style().light()) as usize]
}
/// Ombre forte (ce qui flotte) : couleur et opacité 0..255 (0,18 en clair, 0,55 en sombre).
pub fn shadow_color() -> u32 {
    if style().light() { rgb(43, 47, 54) } else { rgb(0, 0, 0) }
}
pub fn shadow_alpha() -> u8 {
    if style().light() { 46 } else { 140 }
}

// ---- Palette de graphiques (CHARTE.md § Graphiques) -------------------------------------------------------------------------

/// Série `i` d'un graphique (modulo 5) : 0 = texte (anthracite), 1 bleu, 2 vert-teal, 3 violet, 4 ambre. Teintes sobres,
/// distinguables aussi par luminance et lisibles en clair comme en sombre. Toujours doubler d'un libellé ou d'un motif.
pub fn chart_series(i: usize) -> u32 {
    const LIGHT: [u32; 5] = [tok::hex(0x2B2F36), tok::hex(0x2F6DB5), tok::hex(0x1F8A70), tok::hex(0x7B5EA7), tok::hex(0xB7791F)];
    const DARK: [u32; 5] = [tok::hex(0xE6E8EB), tok::hex(0x6DA8E8), tok::hex(0x4FC3A1), tok::hex(0xB39DDB), tok::hex(0xE0A84A)];
    if i.is_multiple_of(5) {
        return texte();
    }
    if style().light() { LIGHT[i % 5] } else { DARK[i % 5] }
}

// ---- Noms de rôle d'interface (alias de la palette) ---------------------------------------------------------------------------

use crate::style::{card, pal};

/// Volet latéral : `fond` (blanc en clair), bordure droite `bord`.
pub fn side() -> u32 {
    fond()
}
/// Séparateur d'un pixel.
pub fn divider() -> u32 {
    bord()
}
/// Ligne de liste survolée : `fond_3`.
pub fn row_hover() -> u32 {
    fond_3()
}
/// Élément actif d'une navigation, ligne choisie : fond discret + texte plein. La sélection forte est `anthracite()`.
pub fn selected() -> u32 {
    mix(fond_3(), bord(), MIX_SELECTED) // NAV-2 : un cran sous `bord()`, au-dessus du survol
}
/// Piste d'un curseur ou d'une jauge à l'arrêt, interrupteur éteint : `fond_3` (cerné de `bord()`).
pub fn track_off() -> u32 {
    fond_3()
}
/// Bouton secondaire : fond carte (cerné de `bord()`).
pub fn button() -> u32 {
    card()
}
/// Bouton primaire survolé / enfoncé : `anthracite_2()`.
pub fn accent_hover() -> u32 {
    anthracite_2()
}
/// Interrupteur éteint : piste `fond_3`, bordure `bord`, pastille `discret`.
pub fn switch_off_thumb() -> u32 {
    discret()
}

/// Ouvre `hwnd` à la charte : coins arrondis, mode sombre immersif selon le thème, rangée du haut `titre()`, texte `sur_titre()`,
/// bordure `divider()`, sans Mica. Seule fonction de ce genre.
///
/// # Safety
/// `hwnd` doit être une fenêtre valide du processus.
pub unsafe fn theme_window(hwnd: windows_sys::Win32::Foundation::HWND) {
    use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
    let set = |attr: u32, v: i32| unsafe { DwmSetWindowAttribute(hwnd, attr, &v as *const i32 as *const _, 4) };
    set(20, !style().light() as i32); // DWMWA_USE_IMMERSIVE_DARK_MODE : suit le thème
    set(33, 2); // DWMWA_WINDOW_CORNER_PREFERENCE = DWMWCP_ROUND
    set(38, 1); // DWMWA_SYSTEMBACKDROP_TYPE = aucun (pas de Mica : la couleur de barre est franche)
    set(35, titre() as i32); // DWMWA_CAPTION_COLOR
    set(36, sur_titre() as i32); // DWMWA_TEXT_COLOR
    set(34, divider() as i32); // DWMWA_BORDER_COLOR
    // ni titre ni icône dans la barre (PRI-2) ; le titre de la fenêtre reste posé pour la barre des tâches
    use windows_sys::Win32::UI::Controls::{SetWindowThemeAttribute, WTA_NONCLIENT, WTA_OPTIONS, WTNCA_NODRAWCAPTION, WTNCA_NODRAWICON};
    let o = WTA_OPTIONS { dwFlags: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON, dwMask: WTNCA_NODRAWCAPTION | WTNCA_NODRAWICON };
    unsafe { SetWindowThemeAttribute(hwnd, WTA_NONCLIENT, &o as *const _ as *const _, size_of::<WTA_OPTIONS>() as u32) };
}

// ---- Teintes d'icônes ------------------------------------------------------------------------------------------------------

/// Les teintes **décoratives** des icônes (jamais du texte, jamais un état : les états restent `succes/alerte/erreur/info`). Elles
/// aident à repérer un lieu ou une action d'un coup d'œil (dossier jaune, téléchargements verts, corbeille rouge). Posées sur la
/// carte ou le fond, jamais sur un fond coloré ; sans effet sur la sélection, qui reste anthracite.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Teinte {
    Jaune,
    Bleu,
    Vert,
    Rouge,
    Violet,
    Orange,
    Turquoise,
}

/// La couleur d'une teinte, assortie au thème clair ou sombre (contraste ≥ 3:1 sur `fond()` et `carte`).
pub fn teinte(t: Teinte) -> u32 {
    let l = style().light();
    let (c, d) = match t {
        Teinte::Jaune => (rgb(176, 120, 0), rgb(255, 200, 61)),
        Teinte::Bleu => (rgb(0, 103, 192), rgb(96, 176, 255)),
        Teinte::Vert => (rgb(16, 124, 16), rgb(108, 203, 95)),
        Teinte::Rouge => (rgb(196, 43, 28), rgb(255, 122, 133)),
        Teinte::Violet => (rgb(120, 70, 190), rgb(190, 150, 245)),
        Teinte::Orange => (rgb(194, 76, 0), rgb(255, 150, 66)),
        Teinte::Turquoise => (rgb(0, 122, 135), rgb(76, 205, 220)),
    };
    if l { c } else { d }
}

/// La teinte de chaque glyphe qui en a une (la même dans toutes les applis), `None` : couleur de texte habituelle.
pub fn glyphe_teinte(glyph: &str) -> Option<u32> {
    use icon as i;
    let t = match glyph {
        g if g == i::FAVORITE || g == i::FOLDER || g == i::FOLDER_OPEN => Teinte::Jaune,
        g if g == i::DISPLAY || g == i::DRIVE || g == i::TM_PROCESSES || g == i::INFO || g == i::PASTE => Teinte::Bleu,
        g if g == i::DOWNLOAD || g == i::TM_PERFORMANCE || g == i::ADD => Teinte::Vert,
        g if g == i::DELETE => Teinte::Rouge,
        g if g == i::PICTURE || g == i::USER => Teinte::Violet,
        g if g == i::VIDEO || g == i::TM_STARTUP || g == i::WARNING || g == i::BOOST => Teinte::Orange,
        g if g == i::NETWORK_DRIVE || g == i::CLOUD || g == i::HISTORY || g == i::TM_SERVICES || g == i::PHONE => Teinte::Turquoise,
        g if g == i::MUSIC => Teinte::Rouge,
        // actions des menus contextuels (COL-1)
        g if g == i::NEW_FOLDER => Teinte::Jaune,
        g if g == i::COPY || g == i::EDIT || g == i::RENAME || g == i::NEW_WINDOW || g == i::VIEW || g == i::ADMIN || g == i::APPS => Teinte::Bleu,
        g if g == i::REFRESH || g == i::PLAY || g == i::CODE || g == i::FILE => Teinte::Vert,
        g if g == i::PIN || g == i::UNPIN => Teinte::Rouge,
        g if g == i::CUT || g == i::LOCK || g == i::CLEAR || g == i::PRINT => Teinte::Orange,
        g if g == i::SHARE || g == i::PERSONALIZE => Teinte::Violet,
        g if g == i::LINK || g == i::SEND || g == i::ARCHIVE || g == i::TERMINAL => Teinte::Turquoise,
        _ => return None,
    };
    Some(teinte(t))
}

// ---- Icônes ----------------------------------------------------------------------------------------------------------

/// Les glyphes de **Segoe Fluent Icons** (repli Segoe MDL2 Assets, mêmes points de code) : le seul jeu d'icônes d'Oxyde.
/// Toujours dessinés avec `style::icon_face()`, jamais avec la police de texte, jamais d'émoji ni de caractère typographique
/// (✕ ▶ ● ▾) à la place. Un nouveau besoin : ajouter la constante ici, puis l'utiliser.
pub mod icon {
    // navigation et fenêtre
    pub const CLOSE: &str = "\u{E711}";
    pub const SAVE: &str = "\u{E74E}";
    pub const CAMERA: &str = "\u{E722}";
    pub const MINIMIZE: &str = "\u{E921}";
    pub const MAXIMIZE: &str = "\u{E922}";
    pub const RESTORE: &str = "\u{E923}";
    pub const BACK: &str = "\u{E72B}";
    pub const FORWARD: &str = "\u{E72A}";
    pub const UP: &str = "\u{E74A}";
    pub const CHEVRON_DOWN: &str = "\u{E70D}";
    pub const CHEVRON_UP: &str = "\u{E70E}";
    pub const CHEVRON_RIGHT: &str = "\u{E76C}";
    pub const CHEVRON_LEFT: &str = "\u{E76B}";
    pub const MORE: &str = "\u{E712}";
    pub const MENU: &str = "\u{E700}";
    pub const HOME: &str = "\u{E80F}";
    // actions
    pub const ADD: &str = "\u{E710}";
    pub const REMOVE: &str = "\u{E738}";
    pub const PLAY: &str = "\u{E768}";
    pub const PENDING: &str = "\u{E915}";
    pub const DIAGNOSTIC: &str = "\u{E9D9}";
    pub const SHIELD: &str = "\u{EA18}";
    pub const CHECK: &str = "\u{E73E}";
    pub const DELETE: &str = "\u{E74D}";
    pub const REFRESH: &str = "\u{E72C}";
    pub const SEARCH: &str = "\u{E721}";
    pub const SETTINGS: &str = "\u{E713}";
    pub const COPY: &str = "\u{E8C8}";
    pub const CUT: &str = "\u{E8C6}";
    pub const PASTE: &str = "\u{E77F}";
    pub const PIN: &str = "\u{E718}";
    pub const FAVORITE: &str = "\u{E734}"; // FavoriteStar
    pub const POWER: &str = "\u{E7E8}";
    pub const LOCK: &str = "\u{E72E}";
    pub const INFO: &str = "\u{E946}";
    pub const WARNING: &str = "\u{E7BA}";
    // fichiers
    pub const FOLDER: &str = "\u{E8B7}";
    pub const FOLDER_OPEN: &str = "\u{E838}";
    pub const FILE: &str = "\u{E8A5}";
    pub const DRIVE: &str = "\u{EDA2}";
    pub const CLOUD: &str = "\u{E753}";
    // système
    pub const DISPLAY: &str = "\u{E7F4}";
    pub const APPS: &str = "\u{E71D}";
    pub const PERSONALIZE: &str = "\u{E771}";
    // explorateur de fichiers
    pub const DOWN: &str = "\u{E74B}";
    pub const NEW_FOLDER: &str = "\u{E8F4}";
    pub const TERMINAL: &str = "\u{E756}";
    pub const ADMIN: &str = "\u{E7EF}";
    pub const CODE: &str = "\u{E943}";
    pub const SORT_NAME: &str = "\u{E8D2}";
    pub const CALENDAR: &str = "\u{E787}";
    pub const PAGE: &str = "\u{E7C3}";
    pub const SIZE: &str = "\u{E9D9}";
    pub const VIEW: &str = "\u{E7B3}";
    pub const HISTORY: &str = "\u{E81C}";
    pub const GRID: &str = "\u{E80A}";
    pub const LIST: &str = "\u{E8FD}";
    pub const RENAME: &str = "\u{E8AC}";
    pub const UNDO: &str = "\u{E7A7}";
    pub const REDO: &str = "\u{E7A6}";
    pub const RESTORE_ALL: &str = "\u{E777}";
    pub const CLEAR: &str = "\u{E894}";
    pub const DOWNLOAD: &str = "\u{E896}";
    pub const PICTURE: &str = "\u{E91B}";
    pub const MUSIC: &str = "\u{E8D6}";
    pub const VIDEO: &str = "\u{E714}";
    pub const NETWORK_DRIVE: &str = "\u{E8CE}";
    pub const NETWORK_PLACE: &str = "\u{E839}";
    pub const PHONE: &str = "\u{E8EA}";
    // barre : réglages rapides, démarrer, réglages
    pub const USB: &str = "\u{E88E}";
    pub const UNPIN: &str = "\u{E77A}";
    pub const NEW_WINDOW: &str = "\u{E8A7}";
    pub const THEME: &str = "\u{E790}";
    // carte de recherche
    pub const CALCULATOR: &str = "\u{E8EF}";
    pub const ENTER: &str = "\u{E751}";
    // gestionnaire des tâches
    pub const TM_PROCESSES: &str = "\u{E9D9}";
    pub const TM_PERFORMANCE: &str = "\u{E9D2}";
    pub const TM_STARTUP: &str = "\u{EC4A}";
    pub const TM_DETAILS: &str = "\u{EA37}";
    pub const TM_SERVICES: &str = "\u{E9F5}";
    pub const USER: &str = "\u{E77B}";
    pub const PRINT: &str = "\u{E749}";
    pub const EDIT: &str = "\u{E70F}";
    pub const SHARE: &str = "\u{E72D}";
    pub const LINK: &str = "\u{E71B}";
    pub const SEND: &str = "\u{E724}";
    pub const ARCHIVE: &str = "\u{F012}";
    pub const STOP: &str = "\u{E71A}";
    pub const BOOST: &str = "\u{E945}";
    // visionneuse d'images
    pub const ROTATE: &str = "\u{E7AD}";
    pub const FULLSCREEN: &str = "\u{E740}";
    pub const ZOOM_IN: &str = "\u{E8A3}";
    pub const ZOOM_OUT: &str = "\u{E71F}";
}

/// Mélange de deux couleurs (réexporté pour que les modules n'importent qu'un chemin).
pub use crate::style::mix as blend;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tokens_are_colorref_and_charter_values() {
        assert_eq!(tok::hex(0xF18F07), rgb(0xF1, 0x8F, 0x07));
        assert_eq!(tok::LIGHT.anthracite, rgb(0x2B, 0x2F, 0x36));
        assert_eq!(tok::DARK.sur_anthracite, rgb(0x1E, 0x22, 0x28));
        assert_eq!(orange(), tok::ORANGE);
    }

    #[test]
    fn type_scale_has_only_regular_and_semibold() {
        for t in [CAPTION, CAPTION_STRONG, BODY, BODY_STRONG, SECTION, APPNAME, BODY_LARGE, HEADING, SUBTITLE, TITLE, TITLE_LARGE, DISPLAY, DISPLAY_XL] {
            assert!(t.weight == 400 || t.weight == 600);
            assert!([12, 13, 14, 16, 20, 68].contains(&t.px));
        }
    }
}

// ---- Gabarits (GAB) : les tailles de mise en page, nommées ----------------------------------------------------------------

/// `G<n>` = n pixels logiques. Toute taille de mise en page s'écrit `sc(G12)`, jamais `sc(12)` (test `no_literal_sizes`). La liste est celle de
/// `docs/CHARTE.md` § Gabarits ; une valeur nouvelle s'ajoute ici et dans la charte.
pub mod gab {
    pub const G1: i32 = 1;
    pub const G2: i32 = 2;
    pub const G3: i32 = 3;
    pub const G4: i32 = 4;
    pub const G5: i32 = 5;
    pub const G6: i32 = 6;
    pub const G8: i32 = 8;
    pub const G10: i32 = 10;
    pub const G12: i32 = 12;
    pub const G14: i32 = 14;
    pub const G16: i32 = 16;
    pub const G18: i32 = 18;
    pub const G20: i32 = 20;
    pub const G22: i32 = 22;
    pub const G24: i32 = 24;
    pub const G28: i32 = 28;
    pub const G30: i32 = 30;
    pub const G32: i32 = 32;
    pub const G36: i32 = 36;
    pub const G40: i32 = 40;
    pub const G42: i32 = 42;
    pub const G44: i32 = 44;
    pub const G46: i32 = 46;
    pub const G48: i32 = 48;
    pub const G52: i32 = 52;
    pub const G56: i32 = 56;
    pub const G60: i32 = 60;
    pub const G64: i32 = 64;
    pub const G68: i32 = 68;
    pub const G72: i32 = 72;
    pub const G76: i32 = 76;
    pub const G80: i32 = 80;
    pub const G84: i32 = 84;
    pub const G90: i32 = 90;
    pub const G100: i32 = 100;
    pub const G104: i32 = 104;
    pub const G110: i32 = 110;
    pub const G140: i32 = 140;
    pub const G150: i32 = 150;
    pub const G160: i32 = 160;
    pub const G170: i32 = 170;
    pub const G180: i32 = 180;
    pub const G190: i32 = 190;
    pub const G200: i32 = 200;
    pub const G230: i32 = 230;
    pub const G268: i32 = 268;
    pub const G320: i32 = 320;
    pub const G360: i32 = 360;
    pub const G380: i32 = 380;
    pub const G400: i32 = 400;
    pub const G420: i32 = 420;
    pub const G430: i32 = 430;
    pub const G440: i32 = 440;
    pub const G520: i32 = 520;
    pub const G600: i32 = 600;
    pub const G640: i32 = 640;
    pub const G660: i32 = 660;
    pub const G760: i32 = 760;
    pub const G820: i32 = 820;
    pub const G900: i32 = 900;
    pub const G1000: i32 = 1000;
    pub const G1040: i32 = 1040;
    pub const G1100: i32 = 1100;
}
