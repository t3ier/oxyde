//! Images importées dans un document, avec le modèle neutre livré.

use std::path::{Path, PathBuf};

use documents_donnees::embarque;
use documents_rendu::{image_lisible, Charge, Moteur, Ressources};
use serde_json::json;

/// Ce que Blueprint exporte : texte accentué, police du système, tirets, contour de texte.
const SVG: &str = r##"<svg xmlns="http://www.w3.org/2000/svg" viewBox="-10 -10 400 200" width="400" height="200"><rect x="-10" y="-10" width="400" height="200" fill="#f5f6f8"/><g font-family="'Segoe UI', Arial, sans-serif"><path d="M0 0L100 50" stroke="#3b55e6" stroke-dasharray="6 5" fill="none"/><text x="50" y="40" font-size="13" font-weight="600" paint-order="stroke" stroke="#fff">Pare-feu &amp; été</text></g></svg>"##;

fn png(largeur: u32, hauteur: u32) -> Vec<u8> {
    let mut octets = std::io::Cursor::new(Vec::new());
    image::RgbImage::from_pixel(largeur, hauteur, image::Rgb([10, 120, 200])).write_to(&mut octets, image::ImageFormat::Png).expect("png");
    octets.into_inner()
}

fn moteur() -> Moteur {
    embarque::charger(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../documents/modele-neutre")).expect("modèle neutre");
    let m = embarque::modele();
    Moteur::nouveau(Ressources { gabarit: m.gabarit, charte: m.charte, polices: m.polices })
}

fn charge(columns: u32, width: u32, fichiers: &[&str]) -> Charge {
    let items: Vec<_> = fichiers.iter().map(|f| json!({ "file": f, "caption": "Légende" })).collect();
    serde_json::from_value(json!({ "charts": [], "data": {
        "title": "Essai", "date": "", "client": { "name": "Client", "address": "", "logo": null }, "author": { "company": "", "address": "" },
        "brand": { "cover": null, "coverWidth": 0, "inner": "charte/logo-groupe.png" }, "options": { "toc": false },
        "recos": { "securite": [], "technique": [], "liste": [] }, "recosChart": null, "plan": [], "followUp": [], "evolution": [],
        "docControl": { "diffusion": [], "history": [] }, "synthese": null,
        "chapters": [{ "id": "c", "title": "Chapitre", "level": 1, "kind": "normal", "blocks": [{ "type": "images", "columns": columns, "width": width, "items": items }] }]
    } }))
    .expect("charge")
}

fn dossier(nom: &str) -> PathBuf {
    let dossier = std::env::temp_dir().join(format!("oxyde-rendu-{nom}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dossier);
    std::fs::create_dir_all(dossier.join("images")).expect("dossier");
    dossier
}

/// Hauteurs, en points, des images dessinées dans une page SVG.
fn hauteurs(svg: &str) -> Vec<f64> {
    svg.split("<image ").skip(1).filter_map(|i| i.split(" height=\"").nth(1)?.split('"').next()?.parse().ok()).collect()
}

#[test]
fn une_image_que_typst_refuserait_est_reconnue() {
    assert!(image_lisible("svg", SVG.as_bytes()));
    assert!(image_lisible("png", &png(4, 4)));
    let complet = png(200, 200);
    for (ext, octets) in [("svg", &b"<svg"[..]), ("svg", b"<html></html>"), ("png", &complet[..40]), ("png", b"\xff\xd8\xff\xe0"), ("gif", b"GIF89a")] {
        assert!(!image_lisible(ext, octets), "{ext} {octets:?}");
    }
}

#[test]
fn png_et_svg_de_blueprint_passent_dans_l_apercu_et_le_pdf() {
    let (dossier, moteur) = (dossier("blueprint"), moteur());
    std::fs::write(dossier.join("images/a.svg"), SVG).expect("svg");
    std::fs::write(dossier.join("images/b.png"), png(1200, 600)).expect("png");
    let charge = charge(2, 80, &["images/a.svg", "images/b.png"]);
    let apercu = moteur.apercu(&dossier, charge.clone(), Vec::new()).expect("aperçu");
    assert_eq!(hauteurs(apercu.pages[1].svg.as_deref().expect("page")).len(), 2);
    assert!(moteur.pdf(&dossier, charge).expect("pdf").starts_with(b"%PDF"));
    let _ = std::fs::remove_dir_all(&dossier);
}

#[test]
fn une_image_haute_tient_dans_la_page() {
    let (dossier, moteur) = (dossier("haute"), moteur());
    std::fs::write(dossier.join("images/h.png"), png(400, 1600)).expect("png");
    std::fs::write(dossier.join("images/l.png"), png(400, 100)).expect("png");
    let page = |largeur, fichier| {
        let apercu = moteur.apercu(&dossier, charge(1, largeur, &[fichier]), Vec::new()).expect("aperçu");
        hauteurs(apercu.pages.last().and_then(|p| p.svg.as_deref()).expect("page"))[0]
    };
    let haute = page(100, "images/h.png");
    assert!((560.0..568.0).contains(&haute), "20 cm attendus : {haute}");
    // une image large garde la largeur demandée : 16,6 cm × 50 %, au quart de hauteur
    let large = page(50, "images/l.png");
    assert!((58.0..60.0).contains(&large), "{large}");
    let _ = std::fs::remove_dir_all(&dossier);
}
