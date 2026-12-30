//! Aides de fichiers communes.

use std::path::{Path, PathBuf};
use std::sync::{Mutex, MutexGuard};
use std::time::Duration;

use crate::{js, Erreur, Json, Resultat};

/// Lecture JSON tolérante (`readJson`, E2) : UTF-8, BOM initial retiré ; fichier absent,
/// illisible ou JSON invalide → `None`, sans rien signaler.
pub fn lire_json(fichier: &Path) -> Option<Json> {
    analyser(&std::fs::read(fichier).ok()?, true)
}

/// Nombre de copies `<nom>.illisible-…` gardées par fichier.
pub const COPIES_ILLISIBLES_GARDEES: usize = 5;

/// À appeler juste avant de réécrire un fichier JSON relu de façon tolérante (config.json,
/// bibliothèque) : s'il existe, n'est pas vide et n'est pas du JSON lisible, il serait remplacé
/// par les valeurs par défaut et son contenu perdu. Il est d'abord copié tel quel, octet pour
/// octet, en `<dossier>\<nom sans extension>.illisible-<AAAA-MM-JJ-HH-mm-ss>.json` (heure
/// locale) ; seules les [`COPIES_ILLISIBLES_GARDEES`] plus récentes de ce fichier sont gardées.
/// Au mieux : rien n'est signalé, une copie impossible n'empêche pas l'écriture. Renvoie le
/// chemin de la copie faite.
pub fn copie_si_illisible(fichier: &Path, dossier: &Path) -> Option<PathBuf> {
    let octets = std::fs::read(fichier).ok().filter(|octets| !octets.is_empty())?;
    if analyser(&octets, true).is_some() {
        return None;
    }
    let base = fichier.file_stem()?.to_string_lossy();
    let prefixe = format!("{base}.illisible-");
    let horodatage = chrono::Local::now().format("%Y-%m-%d-%H-%M-%S");
    let mut copie = dossier.join(format!("{prefixe}{horodatage}.json"));
    // deux copies dans la même seconde : la première n'est pas écrasée
    let mut rang = 2;
    while copie.exists() {
        copie = dossier.join(format!("{prefixe}{horodatage}-{rang}.json"));
        rang += 1;
    }
    ecrire_atomique(&copie, &octets).ok()?;

    let neuve = copie.file_name()?.to_string_lossy().into_owned();
    let mut anciennes: Vec<String> = std::fs::read_dir(dossier)
        .ok()?
        .flatten()
        .filter_map(|entree| entree.file_name().into_string().ok())
        .filter(|nom| *nom != neuve && nom.starts_with(&prefixe) && nom.ends_with(".json"))
        .collect();
    anciennes.sort();
    // la copie neuve est toujours gardée, même si l'horloge du poste a reculé
    let en_trop = anciennes.len().saturating_sub(COPIES_ILLISIBLES_GARDEES - 1);
    for nom in &anciennes[..en_trop] {
        let _ = std::fs::remove_file(dossier.join(nom));
    }
    Some(copie)
}

/// `JSON.parse` d'un contenu de fichier. Comme Node, des octets qui ne sont pas de l'UTF-8
/// deviennent U+FFFD au lieu de faire refuser tout le fichier.
pub(crate) fn analyser(octets: &[u8], retirer_bom: bool) -> Option<Json> {
    let texte = String::from_utf8_lossy(octets);
    let texte = if retirer_bom { texte.strip_prefix('\u{feff}').unwrap_or(&texte) } else { &texte };
    serde_json::from_str(texte).ok().or_else(|| serde_json::from_str(&moities_remplacees(texte)?).ok())
}

/// JSON.parse accepte une moitié de paire UTF-16 isolée (`"\ud83d"`, que JSON.stringify écrit
/// pour un émoji coupé en deux) ; serde_json la refuse et l'audit ne s'ouvrirait plus. Une
/// chaîne Rust ne peut pas la porter : elle devient U+FFFD. `None` s'il n'y en a aucune.
fn moities_remplacees(texte: &str) -> Option<String> {
    let octets = texte.as_bytes();
    let code = |debut: usize| -> Option<u16> {
        let chiffres = octets.get(debut..debut + 4)?;
        u16::from_str_radix(std::str::from_utf8(chiffres).ok()?, 16).ok()
    };
    let mut sortie = String::with_capacity(texte.len());
    let mut change = false;
    let (mut copie, mut rang) = (0, 0);
    while rang < octets.len() {
        if octets[rang] != b'\\' {
            rang += 1;
            continue;
        }
        // une barre oblique inverse ne se trouve que dans une chaîne, où elle ouvre un échappement
        let longueur = match (octets.get(rang + 1), code(rang + 2)) {
            // paire complète : laissée telle quelle
            (Some(b'u'), Some(0xD800..=0xDBFF)) if octets.get(rang + 6..rang + 8) == Some(b"\\u") && matches!(code(rang + 8), Some(0xDC00..=0xDFFF)) => 12,
            (Some(b'u'), Some(0xD800..=0xDFFF)) => {
                sortie.push_str(&texte[copie..rang]);
                sortie.push_str("\\ufffd");
                change = true;
                copie = rang + 6;
                6
            }
            _ => 2,
        };
        rang += longueur;
    }
    sortie.push_str(&texte[copie.min(texte.len())..]);
    change.then_some(sortie)
}

/// Attentes entre deux tentatives de renommage : 785 ms au plus, loin des 6 s de la fermeture forcée.
const ATTENTES_MS: [u64; 6] = [10, 25, 50, 100, 200, 400];

/// Écriture atomique (`writeFileAtomic`, E3) : crée le dossier parent, écrit
/// `<fichier>.tmp-<pid>` **et le force sur le disque** (une coupure de courant juste après le
/// renommage ne laisse pas un fichier vide ou tronqué), puis renomme sur `fichier`. Le
/// renommage est retenté quelques fois : un antivirus ou une sauvegarde peut verrouiller
/// brièvement le fichier (le dossier de données
/// sous `%LOCALAPPDATA%`). Après un renommage réussi, les provisoires abandonnés du même fichier
/// sont retirés ([`menage_des_provisoires`]).
pub fn ecrire_atomique(fichier: &Path, contenu: &[u8]) -> Resultat<()> {
    // deux commandes peuvent écrire en même
    // temps le même fichier, donc le même « .tmp-<pid> »
    let _une_ecriture_a_la_fois = verrou(&ECRITURE);
    if let Some(parent) = fichier.parent() {
        std::fs::create_dir_all(parent)?;
    }
    let mut provisoire = fichier.as_os_str().to_os_string();
    provisoire.push(format!("{SUFFIXE_PROVISOIRE}{}", std::process::id()));
    let provisoire = PathBuf::from(provisoire);
    if let Err(erreur) = ecrire_sur_le_disque(&provisoire, contenu) {
        // disque plein, écriture refusée : un provisoire incomplet ne doit pas rester
        let _ = std::fs::remove_file(&provisoire);
        return Err(Erreur::Es(erreur));
    }

    let mut attentes = ATTENTES_MS.iter();
    loop {
        let erreur = match std::fs::rename(&provisoire, fichier) {
            Ok(()) => {
                menage_des_provisoires(fichier);
                return Ok(());
            }
            Err(erreur) => erreur,
        };
        match attentes.next().filter(|_| verrou_passager(&erreur)) {
            Some(attente) => std::thread::sleep(Duration::from_millis(*attente)),
            None => {
                // l'ancien contenu est intact ; le fichier provisoire ne sert plus à rien
                let _ = std::fs::remove_file(&provisoire);
                return Err(Erreur::Es(erreur));
            }
        }
    }
}

static ECRITURE: Mutex<()> = Mutex::new(());

/// Fin du nom des fichiers provisoires, suivie du numéro du processus qui écrit.
const SUFFIXE_PROVISOIRE: &str = ".tmp-";

/// Âge au-delà duquel le provisoire d'un autre processus est tenu pour abandonné (plantage,
/// coupure) : aucune écriture ne dure aussi longtemps.
const PROVISOIRE_ABANDONNE: Duration = Duration::from_secs(3600);

/// Crée (ou vide) `chemin`, écrit `contenu`, force l'écriture sur le disque (`FlushFileBuffers`),
/// puis ferme le fichier avant que l'appelant ne le renomme.
fn ecrire_sur_le_disque(chemin: &Path, contenu: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut ouvert = std::fs::File::create(chemin)?;
    ouvert.write_all(contenu)?;
    ouvert.sync_all()
}

/// Retire les `<nom>.tmp-<n>` laissés à côté de `fichier` par un processus arrêté en pleine
/// écriture. Seulement ceux d'un autre processus que celui-ci **et** non modifiés depuis plus
/// d'une heure : une autre instance du logiciel qui écrit en ce moment n'est jamais gênée.
/// Toute erreur est ignorée.
fn menage_des_provisoires(fichier: &Path) {
    let (Some(dossier), Some(nom)) = (fichier.parent(), fichier.file_name()) else { return };
    let Ok(entrees) = std::fs::read_dir(dossier) else { return };
    let prefixe = format!("{}{SUFFIXE_PROVISOIRE}", nom.to_string_lossy());
    let pid = std::process::id();
    for entree in entrees.flatten() {
        let nom = entree.file_name();
        let Some(numero) = nom.to_str().and_then(|nom| nom.strip_prefix(prefixe.as_str())) else { continue };
        // filtre exact : « <nom>.tmp- » suivi d'un numéro de processus, rien d'autre
        if numero.is_empty() || !numero.bytes().all(|chiffre| chiffre.is_ascii_digit()) || numero.parse::<u32>().is_ok_and(|numero| numero == pid) {
            continue;
        }
        let abandonne = entree
            .metadata()
            .ok()
            .filter(std::fs::Metadata::is_file)
            .and_then(|metadonnees| metadonnees.modified().ok())
            .and_then(|modifie| modifie.elapsed().ok())
            .is_some_and(|age| age > PROVISOIRE_ABANDONNE);
        if abandonne {
            let _ = std::fs::remove_file(entree.path());
        }
    }
}

/// Verrou qui survit à une panique d'un autre fil : il ne protège qu'un ordre de passage.
pub(crate) fn verrou(verrou: &'static Mutex<()>) -> MutexGuard<'static, ()> {
    verrou.lock().unwrap_or_else(|empoisonne| empoisonne.into_inner())
}

/// Le fichier de destination est tenu par un autre programme (antivirus, sauvegarde,
/// indexation) : accès refusé, violation de partage ou de verrou, fichier projeté en mémoire.
fn verrou_passager(erreur: &std::io::Error) -> bool {
    cfg!(windows) && matches!(erreur.raw_os_error(), Some(5 | 32 | 33 | 1224))
}

/// JSON indenté de 2 espaces, UTF-8 sans BOM, sans saut de ligne final : la forme exacte de
/// `JSON.stringify(v, null, 2)` (config.json et preconisations.json, comparés octet à octet).
pub fn json_indente(valeur: &Json) -> Resultat<Vec<u8>> {
    Ok(js::ecrire(valeur, true))
}

/// `safeName` : `< > : " / \ | ? *` et U+0000 à U+001F remplacés par une espace, suites
/// de blancs réduites, rognage, coupe à 80 unités UTF-16, `Audit` si le résultat est vide.
pub fn nom_sur(texte: &str) -> String {
    let mut nom = String::with_capacity(texte.len());
    let mut unites = 0;
    let mut blanc_en_attente = false;
    for caractere in texte.chars() {
        let interdit = matches!(caractere, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || caractere <= '\u{1f}';
        if interdit || js::est_blanc(caractere) {
            // les blancs de début ne comptent pas, ceux de fin ne sont jamais écrits
            blanc_en_attente = !nom.is_empty();
            continue;
        }
        if blanc_en_attente {
            if unites == 80 {
                break;
            }
            nom.push(' ');
            unites += 1;
            blanc_en_attente = false;
        }
        // une paire UTF-16 coupée en deux par la limite est laissée de côté en entier
        if unites + caractere.len_utf16() > 80 {
            break;
        }
        nom.push(caractere);
        unites += caractere.len_utf16();
    }
    if nom.is_empty() {
        "Audit".to_string()
    } else {
        nom
    }
}

/// `uniquePath` : `<base><ext>`, puis `<base> (2)<ext>`, `<base> (3)<ext>`… jusqu'au
/// premier nom libre dans `dossier`. `ext` porte son point (`.audit`).
pub fn chemin_unique(dossier: &Path, base: &str, ext: &str) -> PathBuf {
    let mut chemin = dossier.join(format!("{base}{ext}"));
    let mut rang = 2u32;
    while chemin.exists() {
        chemin = dossier.join(format!("{base} ({rang}){ext}"));
        rang += 1;
    }
    chemin
}

/// Instant courant au format de `Date.toISOString()` : UTC, millisecondes, suffixe `Z`
/// (`openedAt`, `savedAt`, `modifiedAt`).
pub fn maintenant_iso() -> String {
    iso(chrono::Utc::now())
}

/// Même format pour un instant donné (date de modification d'un fichier).
pub fn iso(instant: chrono::DateTime<chrono::Utc>) -> String {
    instant.to_rfc3339_opts(chrono::SecondsFormat::Millis, true)
}

/// `nom` désigne un fichier **dans** le dossier auquel on le joint. `Path::join` remplace tout
/// le chemin par un nom qui porte un lecteur (`C:x.png` → `x.png` du dossier courant de C:),
/// alors que `path.join` de Node le gardait dans le dossier : un tel nom est refusé, comme
/// `..`, `.` et tout séparateur.
pub(crate) fn nom_de_fichier_seul(nom: &str) -> bool {
    let mut composants = Path::new(nom).components();
    matches!(composants.next(), Some(std::path::Component::Normal(seul)) if seul == nom) && composants.next().is_none()
}

/// Chemin tel qu'il est renvoyé à l'interface et rangé dans les récents.
pub(crate) fn texte_chemin(chemin: &Path) -> String {
    chemin.to_string_lossy().into_owned()
}

/// 8 octets aléatoires en hexadécimal : identifiant de session, nom d'image.
pub(crate) fn hexa_aleatoire() -> Resultat<String> {
    let mut octets = [0u8; 8];
    getrandom::fill(&mut octets).map_err(|_| Erreur::message("Le générateur aléatoire de Windows ne répond pas."))?;
    Ok(octets.iter().map(|octet| format!("{octet:02x}")).collect())
}

/// Suppression récursive qui va le plus loin possible : un fichier encore tenu par un autre
/// programme ne doit pas empêcher de supprimer les autres. Erreurs ignorées.
pub(crate) fn supprimer_au_mieux(dossier: &Path) {
    if std::fs::remove_dir_all(dossier).is_ok() {
        return;
    }
    if let Ok(entrees) = std::fs::read_dir(dossier) {
        for entree in entrees.flatten() {
            if entree.file_type().is_ok_and(|genre| genre.is_dir()) {
                supprimer_au_mieux(&entree.path());
            } else {
                let _ = std::fs::remove_file(entree.path());
            }
        }
    }
    let _ = std::fs::remove_dir(dossier);
}
