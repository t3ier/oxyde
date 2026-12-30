//! Résultat de l'aperçu.

use std::collections::{HashMap, HashSet};
use std::hash::{Hash, Hasher};

use serde::Serialize;
use typst::foundations::{Label, Selector};
use typst::introspection::MetadataElem;
use typst::layout::{Frame, FrameItem, Page, PagedDocument};
use typst::model::Destination;
use typst::utils::{hash128, PicoStr};

use crate::Json;

/// `PreviewResult`.
#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct Apercu {
    /// Une entrée par page, dans l'ordre du document.
    pub pages: Vec<PageApercu>,
    /// Valeurs des métadonnées `<chap>` du gabarit, telles quelles :
    /// `{ id, level, page (à partir de 1), y (points depuis le haut de la page) }`.
    /// `[]` si la requête échoue — l'aperçu, lui, n'échoue pas pour autant.
    pub marks: Vec<Json>,
    /// Nombre de pages du document.
    pub count: usize,
}

#[derive(Debug, Clone, PartialEq, Serialize)]
pub struct PageApercu {
    /// Empreinte du contenu de la page : chaîne opaque, stable d'une compilation à l'autre pour
    /// une page inchangée (sinon toutes les pages seraient renvoyées à chaque frappe, risque R1).
    pub tid: String,
    /// Largeur en points, arrondie au point entier supérieur comme le moteur d'origine
    /// (A4 : 596 ; voir [`taille_annoncee`]).
    pub w: f64,
    /// Hauteur en points, arrondie de même (A4 : 842).
    pub h: f64,
    /// Document SVG autonome de la page (glyphes en tracés, images en `data:`), `viewBox` de
    /// `w` × `h` points, page dessinée à sa taille réelle dans le coin supérieur gauche ;
    /// **absent** (champ omis, jamais `null`) quand `tid` figure parmi les empreintes connues de
    /// l'interface, ou quand la page n'est pas parmi les pages demandées (`wanted`).
    #[serde(skip_serializing_if = "Option::is_none")]
    pub svg: Option<String>,
}

/// `wanted` de `renderPreview` : indices des pages (à partir de 0) dont l'interface veut le SVG.
/// Absent ou autre chose qu'un tableau : `None` (toutes les pages, comportement d'origine).
/// Dans un tableau, ce qui n'est pas un entier positif ou nul est ignoré ; un indice au-delà de
/// la dernière page ne désigne aucune page.
pub fn pages_voulues(wanted: Option<&Json>) -> Option<Vec<usize>> {
    match wanted? {
        Json::Array(indices) => Some(indices.iter().filter_map(Json::as_u64).filter_map(|i| usize::try_from(i).ok()).collect()),
        _ => None,
    }
}

/// Empreintes des pages du dernier aperçu d'une session : page compilée → `tid`.
///
/// Le `tid` est l'empreinte du **SVG** de la page — ce que l'interface dessine : deux pages de
/// même `tid` ont le même dessin, et une page dont seules des données invisibles changent
/// (balises d'introspection) garde son `tid`. La page compilée, elle, sert de raccourci : si sa
/// [`cle_visuelle`] est celle d'une page du rendu précédent, son SVG est le même et n'a pas à
/// être recalculé pour connaître le `tid` (gain : seule la page changée est convertie en SVG
/// après une frappe). Borné au nombre de pages du dernier aperçu.
///
/// Aperçu partiel (`wanted`) : une page non demandée dont la clé est nouvelle n'est pas
/// convertie en SVG ; elle reçoit un `tid` provisoire tiré de sa clé (`c` suivi de 32 chiffres
/// hexadécimaux), gardé tant qu'elle n'est pas demandée et que sa clé ne change pas (même clé ⇒
/// même SVG : ce `tid` désigne toujours le même dessin). L'interface n'a jamais le SVG d'un tel
/// `tid` ; quand la page est demandée, son SVG est produit et elle prend l'empreinte de ce SVG,
/// comme sans `wanted`. Sans `wanted`, tout est calculé.
#[derive(Debug, Default)]
pub(crate) struct Empreintes {
    par_page: HashMap<u128, String>,
}

/// `renderPreview` après compilation : une entrée par page, le SVG
/// seulement pour les pages que l'interface ne possède pas, et les repères de chapitres.
/// `voulues` (indices à partir de 0) : seules ces pages peuvent recevoir leur SVG, les autres
/// n'ont que `tid`, `w` et `h` ; `None` : toutes les pages.
pub(crate) fn construire(document: &PagedDocument, connues: &[String], voulues: Option<&[usize]>, empreintes: &mut Empreintes) -> Apercu {
    let connues: HashSet<&str> = connues.iter().map(String::as_str).collect();
    let voulues: Option<HashSet<usize>> = voulues.map(|indices| indices.iter().copied().collect());
    let mut suivantes = HashMap::with_capacity(document.pages.len());
    let pages = document
        .pages
        .iter()
        .enumerate()
        .map(|(indice, page)| {
            let cle = cle_visuelle(page);
            let taille = page.frame.size();
            let (w, h) = (taille_annoncee(taille.x.to_pt()), taille_annoncee(taille.y.to_pt()));
            let voulue = voulues.as_ref().is_none_or(|voulues| voulues.contains(&indice));
            let (tid, svg) = match empreintes.par_page.get(&cle) {
                // même clé que dans le rendu précédent : même SVG, donc même `tid` ; page connue
                // de l'interface ou non demandée : rien à convertir
                Some(tid) if connues.contains(tid.as_str()) || !voulue => (tid.clone(), None),
                // page non demandée et jamais vue : pas de SVG à produire
                None if !voulue => (format!("c{cle:032x}"), None),
                _ => {
                    let svg = recadrer(typst_svg::svg(page), w, h);
                    let tid = empreinte(&svg);
                    let svg = (!connues.contains(tid.as_str())).then_some(svg);
                    (tid, svg)
                }
            };
            suivantes.insert(cle, tid.clone());
            PageApercu { tid, w, h, svg }
        })
        .collect();
    empreintes.par_page = suivantes;
    Apercu { pages, marks: reperes(document), count: document.pages.len() }
}

/// Taille de page annoncée à l'interface : celle du moteur d'origine, arrondie au point entier
/// supérieur (`data-page-width="596"`, `data-page-height="842"` pour l'A4 chez typst.ts, relevé
/// dans ses SVG de page ; `render.cjs:100`). L'interface en tire le format de chaque page
/// (`aspect-ratio`), l'échelle du dessin et la place des titres cliquables : avec la taille
/// exacte (595,28 × 841,89), chaque page était dessinée 0,12 % plus grande que prévu,
/// et la colonne de l'aperçu s'allongeait d'environ 1 px par page (30 px sur 31 pages).
fn taille_annoncee(points: f64) -> f64 {
    points.ceil()
}

/// Remplace l'en-tête du SVG de typst-svg (`viewBox` de la taille exacte, largeur et hauteur en
/// `pt`) par celui du moteur d'origine : `viewBox="0 0 w h" width="w" height="h"`. La page reste
/// dessinée à sa taille réelle dans le coin supérieur gauche ; la bande de moins d'un point
/// ajoutée à droite et en bas reste transparente.
fn recadrer(svg: String, w: f64, h: f64) -> String {
    // fin de la balise ouvrante, « /> » compris pour un SVG vide
    let fin = |reste: &str| reste.find('>').map(|fin| if reste[..fin].ends_with('/') { fin - 1 } else { fin });
    match svg.strip_prefix("<svg").and_then(|reste| fin(reste).map(|fin| (fin, reste))) {
        Some((fin, reste)) => format!(
            r#"<svg class="typst-doc" viewBox="0 0 {w} {h}" width="{w}" height="{h}" xmlns="http://www.w3.org/2000/svg" xmlns:xlink="http://www.w3.org/1999/xlink" xmlns:h5="http://www.w3.org/1999/xhtml"{}"#,
            &reste[fin..]
        ),
        // forme inattendue : SVG laissé tel quel (taille exacte, écart de moins d'un point)
        None => svg,
    }
}

/// Clé du raccourci : empreinte de **tout ce que `typst_svg::svg` lit** dans la page (fond,
/// taille, et pour chaque élément sa position, ses transformations, découpes, étiquettes, texte,
/// formes, images, taille et adresse des liens), et de rien d'autre. Deux pages de même clé ont
/// donc le même SVG.
///
/// L'empreinte de la `Frame` entière ne convient pas : elle comprend les balises
/// d'introspection, les parents logiques des groupes et les destinations internes des liens,
/// dont les emplacements (`Location`) changent dans tout le document dès qu'un mot change —
/// mesuré : 29 pages sur 31 à redessiner pour un mot changé en page 5, quand une seule change.
/// Une clé trop sensible ne coûte que du temps ; une clé qui oublierait une entrée du SVG
/// laisserait une page périmée à l'écran : d'où la liste complète, calquée sur `render_frame`
/// de typst-svg 0.14.2 (version épinglée par `=`).
fn cle_visuelle(page: &Page) -> u128 {
    hash128(&(Visuel(&page.frame), &page.fill))
}

struct Visuel<'a>(&'a Frame);

impl Hash for Visuel<'_> {
    fn hash<H: Hasher>(&self, etat: &mut H) {
        let cadre = self.0;
        cadre.size().hash(etat);
        cadre.kind().hash(etat);
        for (position, element) in cadre.items() {
            match element {
                // ignorées par le SVG
                FrameItem::Tag(_) => continue,
                FrameItem::Group(groupe) => {
                    (0u8, position, &groupe.transform, &groupe.clip, &groupe.label).hash(etat);
                    Visuel(&groupe.frame).hash(etat);
                }
                FrameItem::Text(texte) => (1u8, position, texte).hash(etat),
                FrameItem::Shape(forme, _) => (2u8, position, forme).hash(etat),
                FrameItem::Image(image, taille, _) => (3u8, position, image, taille).hash(etat),
                FrameItem::Link(destination, taille) => {
                    (4u8, position, taille).hash(etat);
                    // seule une adresse web est écrite dans le SVG d'une page
                    if let Destination::Url(adresse) = destination {
                        adresse.as_str().hash(etat);
                    }
                }
            }
        }
    }
}

/// Empreinte de 128 bits d'un SVG de page, en hexadécimal : la même pour le même texte dans
/// toutes les sessions, tant que le processus vit (l'interface ne garde rien au-delà).
fn empreinte(svg: &str) -> String {
    format!("{:032x}", hash128(svg))
}

/// Repères de chapitres : valeur de chaque métadonnée étiquetée `<chap>` (`rapport.typ:576`),
/// dans l'ordre du document. Les valeurs « fausses » sont écartées, comme le faisait
/// `.filter(Boolean)`.
pub(crate) fn reperes(document: &PagedDocument) -> Vec<Json> {
    let Some(etiquette) = Label::new(PicoStr::intern("chap")) else { return Vec::new() };
    document
        .introspector
        .query(&Selector::Label(etiquette))
        .iter()
        .filter_map(|contenu| contenu.to_packed::<MetadataElem>())
        .filter_map(|meta| serde_json::to_value(&meta.value).ok())
        .filter(|valeur| match valeur {
            Json::Null => false,
            Json::Bool(vrai) => *vrai,
            Json::Number(nombre) => nombre.as_f64().is_some_and(|n| n != 0.0),
            Json::String(texte) => !texte.is_empty(),
            Json::Array(_) | Json::Object(_) => true,
        })
        .collect()
}
