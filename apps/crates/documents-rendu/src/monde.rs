//! Ce que le gabarit lit.
//!
//! Chemins vus par `main.typ`, tous relatifs à la racine du dossier de travail :
//! `data.json`, `charte/**` et `main.typ` (embarqués, servis depuis la mémoire),
//! `charts/<nom>.svg`, `images/<nom>` et `previews/<nom>` (sur disque).
//! Le monde Typst lui-même (trait `World`) est un détail interne de la caisse.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard};

use serde::{Deserialize, Serialize};
use typst::diag::{FileError, FileResult, SourceDiagnostic, Tracepoint};
use typst::foundations::{Bytes, Datetime};
use typst::layout::PagedDocument;
use typst::syntax::{FileId, Source, Span, VirtualPath};
use typst::text::{Font, FontBook};
use typst::utils::LazyHash;
use typst::{Library, LibraryExt, World};

use crate::apercu::Empreintes;
use crate::polices::Polices;
use crate::{messages, Erreur, Json, Ressources, Resultat};

/// `RenderPayload`.
#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Charge {
    /// Objet écrit tel quel dans `data.json`.
    pub data: Json,
    /// Graphiques SVG produits par l'interface ; absent → aucun.
    #[serde(default)]
    pub charts: Vec<Graphique>,
}

#[derive(Debug, Clone, PartialEq, Eq, Serialize, Deserialize)]
pub struct Graphique {
    /// Nom du fichier dans `charts/` ; seul son nom de base est utilisé.
    pub name: String,
    pub svg: String,
}

/// `writeInputs` : écrit `data.json` (JSON compact, UTF-8 sans BOM), chaque
/// graphique dans `charts/<nom de base>` et **supprime de `charts/` tout fichier non listé**.
pub fn ecrire_entrees(dossier: &Path, charge: &Charge) -> Resultat<()> {
    let donnees = serde_json::to_vec(&charge.data).map_err(|e| Erreur::message(e.to_string()))?;
    std::fs::write(dossier.join("data.json"), donnees)?;
    let graphiques = dossier.join("charts");
    std::fs::create_dir_all(&graphiques)?;
    let mut gardes = Vec::with_capacity(charge.charts.len());
    for graphique in &charge.charts {
        let nom = nom_de_base(&graphique.name);
        std::fs::write(dans(&graphiques, nom), graphique.svg.as_bytes())?;
        gardes.push(nom);
    }
    for entree in std::fs::read_dir(&graphiques)? {
        let entree = entree?;
        if !gardes.iter().any(|nom| entree.file_name().to_str() == Some(nom)) {
            match std::fs::remove_file(entree.path()) {
                Err(e) if e.kind() != std::io::ErrorKind::NotFound => return Err(e.into()),
                _ => {}
            }
        }
    }
    Ok(())
}

/// `path.basename` de node sous Windows : lecteur de tête (`C:`) écarté, puis ce qui suit le
/// dernier `/` ou `\` (`C:x.svg` → `x.svg`, `a/b/` → `b`).
pub(crate) fn nom_de_base(nom: &str) -> &str {
    let octets = nom.as_bytes();
    let nom = if octets.len() >= 2 && octets[0].is_ascii_alphabetic() && octets[1] == b':' { &nom[2..] } else { nom };
    let nom = nom.trim_end_matches(['/', '\\']);
    nom.rsplit(['/', '\\']).next().unwrap_or(nom)
}

/// `path.join(dossier, nom)` de node pour un nom de base : le nom est ajouté tel quel. Avec
/// `Path::join`, un nom comme `C:x.svg` (lecteur sans barre) remplacerait le dossier entier et
/// l'écriture sortirait du dossier de travail.
pub(crate) fn dans(dossier: &Path, nom: &str) -> PathBuf {
    let mut chemin = dossier.as_os_str().to_owned();
    chemin.push("\\");
    chemin.push(nom);
    PathBuf::from(chemin)
}

/// Date rendue par `World::today` : celle du poste, ou celle du fuseau
/// UTC décalé de `decalage` heures quand le gabarit en demande un.
pub fn aujourd_hui(decalage: Option<i64>) -> Option<typst::foundations::Datetime> {
    use chrono::Datelike;
    let date = match decalage {
        None => chrono::Local::now().date_naive(),
        Some(heures) => chrono::Utc::now().checked_add_signed(chrono::TimeDelta::try_hours(heures)?)?.date_naive(),
    };
    typst::foundations::Datetime::from_ymd(date.year(), u8::try_from(date.month()).ok()?, u8::try_from(date.day()).ok()?)
}

fn identifiant(chemin: &str) -> FileId {
    FileId::new(None, VirtualPath::new(chemin))
}

/// Ce qui ne dépend pas de la session, construit une fois par moteur : bibliothèque standard,
/// polices, gabarit analysé et charte. Partagé par les mondes de toutes les sessions — les
/// mêmes objets d'une compilation à l'autre, donc retrouvés tels quels par la mémoïsation.
pub(crate) struct Socle {
    bibliotheque: LazyHash<Library>,
    polices: Polices,
    principal: FileId,
    gabarit: FileResult<Source>,
    /// `main.typ` et `charte/<chemin>`, servis depuis l'exe.
    embarques: HashMap<FileId, Bytes>,
    /// Même table par chemin en minuscules : l'existant lisait la charte copiée sur le disque,
    /// où Windows ne tient pas compte de la casse (« charte/LOGO-SUD.png » d'un config.json
    /// retouché à la main trouvait « logo-sud.png »).
    sans_casse: HashMap<String, FileId>,
}

impl Socle {
    pub(crate) fn nouveau(ressources: &Ressources) -> Self {
        let principal = identifiant("main.typ");
        let gabarit = std::str::from_utf8(ressources.gabarit)
            .map(|texte| Source::new(principal, texte.trim_start_matches('\u{feff}').to_string()))
            .map_err(|_| FileError::InvalidUtf8);
        let mut embarques = HashMap::new();
        embarques.insert(principal, Bytes::new(ressources.gabarit));
        for (chemin, octets) in ressources.charte {
            embarques.insert(identifiant(&format!("charte/{chemin}")), Bytes::new(*octets));
        }
        let sans_casse = embarques.keys().map(|id| (cle_sans_casse(*id), *id)).collect();
        Socle {
            bibliotheque: LazyHash::new(Library::default()),
            polices: crate::polices::charger(ressources.polices),
            principal,
            gabarit,
            embarques,
            sans_casse,
        }
    }

    /// Fichier embarqué demandé par le gabarit, la casse du chemin étant ignorée.
    fn embarque(&self, id: FileId) -> Option<&Bytes> {
        if let Some(octets) = self.embarques.get(&id) {
            return Some(octets);
        }
        if id.package().is_some() {
            return None;
        }
        self.sans_casse.get(&cle_sans_casse(id)).and_then(|exact| self.embarques.get(exact))
    }
}

/// Chemin d'un fichier du dossier de travail, en minuscules et barres obliques.
fn cle_sans_casse(id: FileId) -> String {
    id.vpath().as_rootless_path().to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Fichiers du dossier de travail lus pendant la compilation en cours. Relus à chaque
/// compilation (`resetRead: true`, `render.cjs:78`) : `data.json` et `charts/` changent d'un
/// rendu à l'autre ; lus une seule fois par compilation, pour une vue cohérente.
#[derive(Default)]
struct Lectures {
    octets: HashMap<FileId, FileResult<Bytes>>,
    sources: HashMap<FileId, FileResult<Source>>,
}

/// Monde Typst d'une session : racine = dossier de travail.
pub(crate) struct Monde {
    racine: PathBuf,
    socle: Arc<Socle>,
    lectures: Mutex<Lectures>,
    /// Empreintes des pages du dernier aperçu de cette session.
    pub(crate) empreintes: Empreintes,
}

impl Monde {
    pub(crate) fn nouveau(racine: &Path, socle: Arc<Socle>) -> Self {
        Monde { racine: racine.to_path_buf(), socle, lectures: Mutex::default(), empreintes: Empreintes::default() }
    }

    /// Compile `main.typ` après avoir oublié les fichiers lus au rendu précédent. Les
    /// avertissements sont ignorés, comme dans l'existant.
    pub(crate) fn compiler(&self) -> Resultat<PagedDocument> {
        *self.lectures() = Lectures::default();
        let resultat = typst::compile::<PagedDocument>(self).output.map_err(|erreurs| Erreur::message(self.texte_des_diagnostics(&erreurs)));
        // en cas d'échec aussi : les photos originales lues par un export PDF manqué ne restent
        // pas en mémoire jusqu'au rendu suivant de la session
        self.oublier_les_lectures();
        resultat
    }

    /// Libère les octets lus (photos originales d'un export PDF, par exemple) : rien n'est
    /// gardé d'un rendu à l'autre en dehors du cache de mémoïsation, lui-même borné.
    pub(crate) fn oublier_les_lectures(&self) {
        *self.lectures() = Lectures::default();
    }

    fn lectures(&self) -> MutexGuard<'_, Lectures> {
        // une panique de compilation capturée ne doit pas condamner la session
        self.lectures.lock().unwrap_or_else(|empoisonne| empoisonne.into_inner())
    }

    fn lire(&self, id: FileId) -> FileResult<Bytes> {
        if let Some(octets) = self.socle.embarque(id) {
            return Ok(octets.clone());
        }
        if let Some(deja) = self.lectures().octets.get(&id) {
            return deja.clone();
        }
        let resultat = self.lire_sur_disque(id);
        self.lectures().octets.insert(id, resultat.clone());
        resultat
    }

    fn lire_sur_disque(&self, id: FileId) -> FileResult<Bytes> {
        if id.package().is_some() {
            // aucun paquet : le gabarit n'en importe pas et le rendu ne télécharge rien
            return Err(FileError::NotFound(id.vpath().as_rootless_path().into()));
        }
        // `resolve` refuse un chemin qui sort du dossier de travail (`..`)
        let chemin = id.vpath().resolve(&self.racine).ok_or(FileError::AccessDenied)?;
        match std::fs::read(&chemin) {
            Ok(octets) => Ok(Bytes::new(octets)),
            Err(_) if chemin.is_dir() => Err(FileError::IsDirectory),
            Err(e) => Err(FileError::from_io(e, &chemin)),
        }
    }

    /// Diagnostics au format de l'existant (`formatDiagnostics`, et ce que
    /// rend `fetchDiagnostics` du moteur d'origine) : une ligne par erreur, suivie d'une ligne
    /// par point de trace, chacune terminée par ` (<fichier>:<plage>)`.
    pub(crate) fn texte_des_diagnostics(&self, erreurs: &[SourceDiagnostic]) -> String {
        if erreurs.is_empty() {
            return messages::ERREUR_INCONNUE.to_string();
        }
        let mut lignes = Vec::new();
        for erreur in erreurs {
            let mut ligne = erreur.message.to_string();
            if !erreur.hints.is_empty() {
                ligne.push_str(", hints: ");
                ligne.push_str(&erreur.hints.iter().map(|h| h.as_str()).collect::<Vec<_>>().join(", "));
            }
            ligne.push_str(&self.emplacement(erreur.span));
            lignes.push(ligne);
            for point in &erreur.trace {
                let quoi = match &point.v {
                    Tracepoint::Call(Some(nom)) => format!("while calling {nom}"),
                    Tracepoint::Call(None) => "while calling closure".to_string(),
                    Tracepoint::Show(nom) => format!("while showing {nom}"),
                    Tracepoint::Import => "import".to_string(),
                };
                lignes.push(quoi + &self.emplacement(point.span));
            }
        }
        lignes.join("\n")
    }

    /// ` (<dossier>/<fichier>:{"end":{"character":c,"line":l},"start":{…}})` : chemin complet à
    /// barres obliques, lignes et colonnes comptées à partir de zéro (colonnes en caractères).
    /// La plage n'est donnée que dans un fichier source ; rien du tout sans fichier.
    fn emplacement(&self, etendue: Span) -> String {
        let Some(id) = etendue.id() else { return String::new() };
        let racine = self.racine.to_string_lossy().replace('\\', "/");
        let fichier = id.vpath().as_rootless_path().to_string_lossy().replace('\\', "/");
        // une étendue donnée en octets vise un fichier de données (`data.json`, un SVG) : le
        // moteur d'origine n'en donnait que le chemin
        let plage = if etendue.range().is_some() { None } else { self.source(id).ok() }.and_then(|source| {
            let octets = source.range(etendue)?;
            let (ligne_debut, colonne_debut) = source.lines().byte_to_line_column(octets.start)?;
            let (ligne_fin, colonne_fin) = source.lines().byte_to_line_column(octets.end)?;
            Some(format!(":{{\"end\":{{\"character\":{colonne_fin},\"line\":{ligne_fin}}},\"start\":{{\"character\":{colonne_debut},\"line\":{ligne_debut}}}}}"))
        });
        format!(" ({}/{fichier}{})", racine.trim_end_matches('/'), plage.unwrap_or_default())
    }
}

impl World for Monde {
    fn library(&self) -> &LazyHash<Library> {
        &self.socle.bibliotheque
    }

    fn book(&self) -> &LazyHash<FontBook> {
        &self.socle.polices.catalogue
    }

    fn main(&self) -> FileId {
        self.socle.principal
    }

    fn source(&self, id: FileId) -> FileResult<Source> {
        if id == self.socle.principal {
            return self.socle.gabarit.clone();
        }
        if let Some(deja) = self.lectures().sources.get(&id) {
            return deja.clone();
        }
        let resultat = self.lire(id).and_then(|octets| {
            let texte = std::str::from_utf8(octets.as_slice()).map_err(|_| FileError::InvalidUtf8)?;
            Ok(Source::new(id, texte.trim_start_matches('\u{feff}').to_string()))
        });
        self.lectures().sources.insert(id, resultat.clone());
        resultat
    }

    fn file(&self, id: FileId) -> FileResult<Bytes> {
        self.lire(id)
    }

    fn font(&self, index: usize) -> Option<Font> {
        self.socle.polices.police(index)
    }

    fn today(&self, decalage: Option<i64>) -> Option<Datetime> {
        aujourd_hui(decalage)
    }
}
