//! Moteur de rendu : un seul fil pour toute l'application, demandes traitées strictement dans
//! l'ordre d'arrivée.
//!
//! « Écriture des entrées + compilation » d'une demande est indivisible vis-à-vis des autres :
//! un export PDF ne lit jamais le `data.json` d'un aperçu concurrent. Pas de délai
//! d'expiration, pas d'annulation. Une panique de compilation est capturée et devient
//! [`crate::messages::FIL_ARRETE`] sans tuer le fil.

use std::collections::HashMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::mpsc::{channel, Receiver, RecvTimeoutError, Sender};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

use crate::monde::{Monde, Socle};
use crate::{apercu, messages, monde, pdf, vignettes, Apercu, Charge, Erreur, Resultat};

/// Après un export, le cache de mémoïsation est vidé quand le fil reste ce temps sans demande.
const DELAI_VIDAGE: Duration = Duration::from_secs(20);
/// … sauf si ce nombre d'aperçus a suivi l'export (`evict(10)` à chaque aperçu : ce que seul
/// l'export utilisait a déjà été oublié).
const APERCUS_VIDAGE: u32 = 11;

/// Fichiers embarqués remis par l'application (ils vivent dans `ua-donnees::embarque`).
#[derive(Debug, Clone, Copy)]
pub struct Ressources {
    /// `rapport.typ`, vu par le compilateur sous le nom `main.typ`.
    pub gabarit: &'static [u8],
    /// Charte : chemin relatif à `charte/` (séparateur `/`) et contenu — fonds, logos,
    /// `apercu/fond-interieur.jpg`. Le gabarit les lit sous `charte/<chemin>`.
    pub charte: &'static [(&'static str, &'static [u8])],
    /// Polices de marque (Manrope, 4 graisses), chargées depuis la mémoire.
    pub polices: &'static [&'static [u8]],
}

/// Poignée du moteur, partagée par toutes les commandes (état de l'application).
/// Les méthodes d'aperçu et d'export sont **bloquantes** : l'appelant les exécute hors du fil
/// de l'interface (`spawn_blocking`).
#[derive(Debug)]
pub struct Moteur {
    ressources: Ressources,
    /// Entrée de la file du fil de rendu ; `None` tant qu'aucune demande ne l'a fait démarrer.
    file: Mutex<Option<Sender<Demande>>>,
    /// Dossier du cache local des copies réduites de l'aperçu ([`Moteur::avec_cache_vignettes`]).
    cache_vignettes: Option<PathBuf>,
}

/// Une demande de la file (`{ id, op, dir, payload, known }` de l'existant).
enum Demande {
    /// Socle commun (polices du poste comprises), sans dossier : envoyée au démarrage.
    Socle,
    Prechauffer(PathBuf),
    Apercu { dossier: PathBuf, charge: Charge, connues: Vec<String>, voulues: Option<Vec<usize>>, reponse: Sender<Resultat<Apercu>> },
    Pdf { dossier: PathBuf, charge: Charge, reponse: Sender<Resultat<Vec<u8>>> },
    Liberer(PathBuf),
}

impl Moteur {
    /// Crée le moteur ; rien n'est chargé avant le premier besoin (démarrage rapide).
    pub fn nouveau(ressources: Ressources) -> Self {
        Moteur { ressources, file: Mutex::new(None), cache_vignettes: None }
    }

    /// Copies réduites de l'aperçu gardées aussi dans `dossier` (cache local du poste, voir
    /// [`crate::vignettes`]) : rouvrir un audit ne redécode pas ses photos.
    pub fn avec_cache_vignettes(mut self, dossier: PathBuf) -> Self {
        self.cache_vignettes = Some(dossier);
        self
    }

    /// Fichiers embarqués remis à la construction.
    pub fn ressources(&self) -> &Ressources {
        &self.ressources
    }

    /// Prépare en arrière-plan le socle commun (bibliothèque, gabarit, charte et polices, celles
    /// du poste comprises), sans attendre d'audit : demandé au démarrage de l'interface, pour que
    /// l'ouverture du premier audit ne paie plus ce chargement. Ne bloque pas, n'échoue pas ;
    /// sans effet si le socle est déjà prêt.
    pub fn preparer_socle(&self) {
        self.envoyer(Demande::Socle, true);
    }

    /// `warm`, à la création de chaque session : prépare le monde de ce dossier de
    /// travail en arrière-plan (et le socle, s'il ne l'est pas encore : voir
    /// [`Moteur::preparer_socle`]). Ne bloque pas, n'échoue pas : le premier aperçu ne doit
    /// simplement pas payer ce chargement.
    pub fn prechauffer(&self, dossier: &Path) {
        self.envoyer(Demande::Prechauffer(dossier.to_path_buf()), true);
    }

    /// Commande `render_preview` (03 § 6 et § 7) : charge d'aperçu
    /// ([`crate::vignettes::charge_apercu`] : `data.preview = true`, photos réduites), écriture
    /// des entrées, compilation, pages et repères, puis purge du cache de mémoïsation
    /// (`comemo::evict(10)`). `connues` = empreintes des pages que l'interface possède déjà :
    /// leur `svg` n'est pas renvoyé. Trace `[aperçu] …` si `OXYDE_DOCUMENTS_TRACE` est défini.
    pub fn apercu(&self, dossier: &Path, charge: Charge, connues: Vec<String>) -> Resultat<Apercu> {
        self.apercu_partiel(dossier, charge, connues, None)
    }

    /// [`Moteur::apercu`] limité à certaines pages : `voulues` = indices (à partir de 0) des pages
    /// dont l'interface veut le `svg` ; les autres reviennent avec `tid`, `w` et `h` seulement
    /// (voir [`crate::apercu::construire`]). `None` : toutes les pages, comme [`Moteur::apercu`].
    pub fn apercu_partiel(&self, dossier: &Path, charge: Charge, connues: Vec<String>, voulues: Option<Vec<usize>>) -> Resultat<Apercu> {
        let debut = Instant::now();
        // hors de la file, comme `previewPayload` l'était du fil de compilation (`main.cjs:655`) :
        // réduire des photos ne retarde pas un export en attente
        let charge = vignettes::charge_apercu_avec_cache(dossier, &charge, self.cache_vignettes.as_deref());
        let (reponse, attente) = channel();
        self.envoyer(Demande::Apercu { dossier: dossier.to_path_buf(), charge, connues, voulues, reponse }, true);
        let apercu = attente.recv().unwrap_or_else(|_| Err(Erreur::message(messages::FIL_ARRETE)))?;
        if std::env::var_os("OXYDE_DOCUMENTS_TRACE").is_some() {
            let envoyees: Vec<usize> = apercu.pages.iter().filter_map(|p| p.svg.as_ref().map(String::len)).collect();
            println!(
                "[aperçu] {} ms, {} page(s) redessinée(s) sur {}, {} Ko",
                debut.elapsed().as_millis(),
                envoyees.len(),
                apercu.count,
                (envoyees.iter().sum::<usize>() as f64 / 1024.0).round()
            );
        }
        Ok(apercu)
    }

    /// Compilation de l'export PDF : charge **d'origine** (images originales, pas de
    /// champ `preview`), options PDF par défaut. Renvoie les octets du PDF ; la boîte de
    /// dialogue et l'écriture ([`crate::pdf::ecrire`]) sont faites par l'appelant.
    pub fn pdf(&self, dossier: &Path, charge: Charge) -> Resultat<Vec<u8>> {
        let (reponse, attente) = channel();
        self.envoyer(Demande::Pdf { dossier: dossier.to_path_buf(), charge, reponse }, true);
        attente.recv().unwrap_or_else(|_| Err(Erreur::message(messages::FIL_ARRETE)))
    }

    /// `dispose`, à la fermeture d'une session : oublie le monde de ce dossier.
    /// Sans effet si le dossier est inconnu.
    pub fn liberer(&self, dossier: &Path) {
        // rien à oublier tant que le fil n'a jamais démarré : inutile de le lancer pour cela
        self.envoyer(Demande::Liberer(dossier.to_path_buf()), false);
    }

    /// Met la demande en file ; lance le fil au premier besoin (`demarrer`), le relance s'il a
    /// disparu. Une demande qui ne peut pas être remise est abandonnée : son appelant, qui
    /// attend la réponse, reçoit alors [`messages::FIL_ARRETE`].
    fn envoyer(&self, demande: Demande, demarrer: bool) {
        let mut file = self.file.lock().unwrap_or_else(|empoisonne| empoisonne.into_inner());
        let demande = match file.as_ref() {
            Some(entree) => match entree.send(demande) {
                Ok(()) => return,
                Err(refusee) => refusee.0,
            },
            None if demarrer => demande,
            None => return,
        };
        let (entree, sortie) = channel();
        let ressources = self.ressources;
        // Typst s'appelle lui-même en profondeur sur les gros documents : pile large
        let lance = std::thread::Builder::new().name("rendu".into()).stack_size(16 * 1024 * 1024).spawn(move || Atelier::nouveau(ressources).servir(sortie));
        *file = match lance {
            Ok(_) => {
                let _ = entree.send(demande);
                Some(entree)
            }
            Err(_) => None,
        };
    }

}

/// État du fil de rendu : le socle commun (polices, gabarit, charte) et un monde par session.
struct Atelier {
    ressources: Ressources,
    socle: Option<Arc<Socle>>,
    mondes: HashMap<PathBuf, Monde>,
}

impl Atelier {
    fn nouveau(ressources: Ressources) -> Self {
        Atelier { ressources, socle: None, mondes: HashMap::new() }
    }

    /// Boucle du fil : une demande à la fois, dans l'ordre d'arrivée, jusqu'à la disparition du
    /// moteur. Une panique ne coûte que la demande qui l'a provoquée.
    fn servir(mut self, demandes: Receiver<Demande>) {
        // Vidage du cache de mémoïsation en attente après un export (voir `Demande::Pdf`) :
        // nombre d'aperçus servis depuis cet export.
        let mut vidage: Option<u32> = None;
        loop {
            let demande = match vidage {
                Some(_) => match demandes.recv_timeout(DELAI_VIDAGE) {
                    Ok(demande) => demande,
                    Err(RecvTimeoutError::Timeout) => {
                        comemo::evict(0);
                        vidage = None;
                        if std::env::var_os("OXYDE_DOCUMENTS_TRACE").is_some() {
                            println!("[cache] vidé après l'export");
                        }
                        continue;
                    }
                    Err(RecvTimeoutError::Disconnected) => break,
                },
                None => match demandes.recv() {
                    Ok(demande) => demande,
                    Err(_) => break,
                },
            };
            match demande {
                Demande::Socle => {
                    let debut = Instant::now();
                    // une panique ici ne touche aucun monde : celui d'aucun dossier n'est retiré
                    let _ = catch_unwind(AssertUnwindSafe(|| self.socle()));
                    if std::env::var_os("OXYDE_DOCUMENTS_TRACE").is_some() {
                        println!("[socle] {} ms", debut.elapsed().as_millis());
                    }
                }
                Demande::Prechauffer(dossier) => {
                    let debut = Instant::now();
                    let _ = self.proteger(&dossier, |atelier| {
                        atelier.monde(&dossier);
                        Ok(())
                    });
                    if std::env::var_os("OXYDE_DOCUMENTS_TRACE").is_some() {
                        println!("[préchauffage] {} ms", debut.elapsed().as_millis());
                    }
                }
                Demande::Apercu { dossier, charge, connues, voulues, reponse } => {
                    let _ = reponse.send(self.proteger(&dossier, |atelier| atelier.apercu(&dossier, &charge, &connues, voulues.as_deref())));
                    // chaque aperçu fait vieillir le cache (`evict(10)`) : après APERCUS_VIDAGE
                    // aperçus, ce que seul l'export utilisait est déjà oublié, plus rien à vider
                    if let Some(n) = vidage.as_mut() {
                        *n += 1;
                        if *n >= APERCUS_VIDAGE {
                            vidage = None;
                        }
                    }
                }
                Demande::Pdf { dossier, charge, reponse } => {
                    let _ = reponse.send(self.proteger(&dossier, |atelier| atelier.pdf(&dossier, &charge)));
                    // L'export lit les photos originales : le cache de mémoïsation les garde
                    // (centaines de Mo pour un audit de photos, jamais rendus avant la fermeture
                    // de l'audit). Il est vidé après chaque export, réussi ou non, dès que le fil
                    // reste DELAI_VIDAGE sans demande : un nouvel export rapproché profite encore
                    // du cache (gros audit : 0,15 s au lieu de 1,5 s), et vider (100 à 250 ms sur
                    // un gros audit) ne retarde jamais une demande. L'aperçu qui suit le vidage
                    // recompile entièrement (le socle et les polices déjà lues restent).
                    vidage = Some(0);
                }
                Demande::Liberer(dossier) => {
                    self.mondes.remove(&dossier);
                    if self.mondes.is_empty() {
                        // plus aucun audit ouvert : la mémoire du cache de mémoïsation est rendue
                        comemo::evict(0);
                    }
                }
            }
        }
    }

    /// Exécute une demande ; une panique devient [`messages::FIL_ARRETE`] et le monde de la
    /// session, peut-être laissé dans un état incohérent, est reconstruit à la demande suivante.
    fn proteger<T>(&mut self, dossier: &Path, travail: impl FnOnce(&mut Self) -> Resultat<T>) -> Resultat<T> {
        catch_unwind(AssertUnwindSafe(|| travail(self))).unwrap_or_else(|_| {
            self.mondes.remove(dossier);
            Err(Erreur::message(messages::FIL_ARRETE))
        })
    }

    /// Socle commun, construit une seule fois — polices comprises (`polices::charger`, qui
    /// recense celles du poste une fois par processus).
    fn socle(&mut self) -> Arc<Socle> {
        Arc::clone(self.socle.get_or_insert_with(|| Arc::new(Socle::nouveau(&self.ressources))))
    }

    /// Monde de la session, créé au premier besoin (`getCompiler`, `render.cjs:10-29`) sur le
    /// socle commun ([`Atelier::socle`]).
    fn monde(&mut self, dossier: &Path) -> &mut Monde {
        let socle = self.socle();
        self.mondes.entry(dossier.to_path_buf()).or_insert_with(|| Monde::nouveau(dossier, socle))
    }

    fn apercu(&mut self, dossier: &Path, charge: &Charge, connues: &[String], voulues: Option<&[usize]>) -> Resultat<Apercu> {
        monde::ecrire_entrees(dossier, charge)?;
        let monde = self.monde(dossier);
        let document = monde.compiler()?;
        let apercu = apercu::construire(&document, connues, voulues, &mut monde.empreintes);
        // `evictCache(10)` : ce qui n'a pas resservi depuis dix compilations est oublié
        comemo::evict(10);
        Ok(apercu)
    }

    fn pdf(&mut self, dossier: &Path, charge: &Charge) -> Resultat<Vec<u8>> {
        monde::ecrire_entrees(dossier, charge)?;
        let monde = self.monde(dossier);
        let document = monde.compiler()?;
        pdf::exporter(&document).map_err(|erreurs| Erreur::message(monde.texte_des_diagnostics(&erreurs)))
    }
}
