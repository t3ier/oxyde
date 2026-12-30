//! Export PDF : une page de PDF par page du diagramme, en tracés et texte (rien en image).
use std::sync::Arc;

use krilla::geom::Size;
use krilla::page::PageSettings;
use krilla::Document;
use krilla_svg::{SurfaceExt, SvgSettings};

/// Une page : son SVG et sa taille en pixels (96 par pouce, soit 0,75 point).
#[derive(serde::Deserialize)]
pub struct PageSvg {
    pub svg: String,
    pub l: f32,
    pub h: f32,
}

pub fn pdf(pages: &[PageSvg]) -> Result<Vec<u8>, String> {
    let mut options = usvg::Options::default();
    let polices = Arc::make_mut(&mut options.fontdb);
    polices.load_system_fonts();
    let mut document = Document::new();
    for p in pages {
        let arbre = usvg::Tree::from_str(&p.svg, &options).map_err(|e| format!("Page illisible : {e}"))?;
        let taille = Size::from_wh((p.l * 0.75).max(1.0), (p.h * 0.75).max(1.0)).ok_or("Taille de page impossible")?;
        let reglages = PageSettings::from_wh(taille.width(), taille.height()).ok_or("Taille de page impossible")?;
        let mut page = document.start_page_with(reglages);
        let mut surface = page.surface();
        surface.draw_svg(&arbre, taille, SvgSettings::default()).ok_or("Dessin de la page impossible")?;
        surface.finish();
        page.finish();
    }
    document.finish().map_err(|e| format!("PDF impossible : {e:?}"))
}
