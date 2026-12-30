//! `rendre <jeu> <sortie> [--attendu <dossier>]`, modèle lu de `OXYDE_MODELE` : contrôle du rendu.

use std::path::{Path, PathBuf};
use std::time::Instant;

use serde_json::{json, Value};
use documents_donnees::embarque;
use documents_rendu::{Apercu, Charge, Moteur, Ressources};

fn ressources(gabarit: &'static [u8]) -> Ressources {
    Ressources { gabarit, charte: embarque::modele().charte, polices: embarque::modele().polices }
}

fn chrono<T>(travail: impl FnOnce() -> T) -> (T, f64) {
    let debut = Instant::now();
    let valeur = travail();
    (valeur, debut.elapsed().as_secs_f64() * 1000.0)
}

fn resume(apercu: &Apercu) -> Value {
    json!({
        "count": apercu.count,
        "pages": apercu.pages.iter().map(|p| json!({ "tid": p.tid, "w": p.w, "h": p.h, "svg": p.svg.as_ref().map(String::len) })).collect::<Vec<_>>(),
        "marks": apercu.marks,
    })
}

fn message<T>(resultat: Result<T, documents_rendu::Erreur>) -> Value {
    match resultat {
        Ok(_) => Value::Null,
        Err(erreur) => Value::String(erreur.to_string()),
    }
}

/// Dossier de travail neuf, avec les images du jeu.
fn dossier_de_travail(sortie: &Path, nom: &str, jeu: &Path) -> PathBuf {
    let ws = sortie.join(nom);
    let _ = std::fs::remove_dir_all(&ws);
    std::fs::create_dir_all(ws.join("images")).expect("dossier de travail");
    std::fs::create_dir_all(ws.join("charts")).expect("dossier de travail");
    if let Ok(images) = std::fs::read_dir(jeu.join("images")) {
        for image in images.flatten() {
            std::fs::copy(image.path(), ws.join("images").join(image.file_name())).expect("copie d'image");
        }
    }
    ws
}

fn avec_bloc_en_tete(charge: &Charge, bloc: Value) -> Charge {
    let mut fautive = charge.clone();
    fautive.data["chapters"][0]["blocks"].as_array_mut().expect("blocs du premier chapitre").insert(0, bloc);
    fautive
}

fn main() {
    let modele = std::env::var_os("OXYDE_MODELE").expect("OXYDE_MODELE : dossier du modèle");
    embarque::charger(Path::new(&modele)).expect("modèle illisible");
    let arguments: Vec<String> = std::env::args().skip(1).collect();
    let (Some(jeu), Some(sortie)) = (arguments.first().map(PathBuf::from), arguments.get(1).map(PathBuf::from)) else {
        eprintln!("Arguments attendus : <jeu> <dossier de sortie> [\"avant=>après\"] [pause=<ms>]");
        std::process::exit(2);
    };
    let echanges: Vec<&String> = arguments.iter().filter(|a| a.contains("=>")).collect();
    let pause = arguments.iter().find_map(|a| a.strip_prefix("pause=")).and_then(|ms| ms.parse::<u64>().ok());
    let dossier_attendu = arguments.iter().position(|a| a == "--attendu").map(|i| PathBuf::from(arguments.get(i + 1).expect("--attendu <dossier>")));
    let charge: Charge = serde_json::from_slice(&std::fs::read(jeu.join("charge.json")).expect("charge.json")).expect("charge.json lisible");
    let ws = dossier_de_travail(&sortie, "ws-rust", &jeu);
    let moteur = Moteur::nouveau(ressources(embarque::modele().gabarit));
    let mut temps = serde_json::Map::new();

    // même enchaînement que l'application : préchauffage à l'ouverture, puis premier aperçu.
    // Le préchauffage ne bloque pas : sans pause, son temps est compris dans celui du premier aperçu.
    let ((), t) = chrono(|| moteur.prechauffer(&ws));
    temps.insert("prechauffage_appel".into(), json!(t));
    if let Some(ms) = pause {
        std::thread::sleep(std::time::Duration::from_millis(ms));
    }
    let (vue, t) = chrono(|| documents_rendu::vignettes::charge_apercu(&ws, &charge));
    temps.insert("vignettes".into(), json!(t));
    let (premier, t) = chrono(|| moteur.apercu(&ws, charge.clone(), Vec::new()).expect("premier aperçu"));
    temps.insert("apercu1".into(), json!(t));
    let connues: Vec<String> = premier.pages.iter().map(|p| p.tid.clone()).collect();
    let (second, t) = chrono(|| moteur.apercu(&ws, charge.clone(), connues.clone()).expect("second aperçu"));
    temps.insert("apercu2".into(), json!(t));

    let pages = sortie.join("rust-pages");
    let _ = std::fs::remove_dir_all(&pages);
    std::fs::create_dir_all(&pages).expect("dossier des pages");
    for (i, page) in premier.pages.iter().enumerate() {
        std::fs::write(pages.join(format!("{:02}.svg", i + 1)), page.svg.as_deref().unwrap_or_default()).expect("page SVG");
    }

    let mut rapport = json!({
        "hote": format!("ua-rendu {}", if cfg!(debug_assertions) { "débogage" } else { "optimisé" }),
        "jeu": jeu.file_name().map(|n| n.to_string_lossy().into_owned()),
        "apercu": resume(&premier),
        "second": {
            "renvoyees": second.pages.iter().filter(|p| p.svg.is_some()).count(),
            "memesEmpreintes": second.pages.iter().map(|p| &p.tid).eq(connues.iter()),
        },
        "fichiersVus": vue.data.to_string().split('"').filter(|s| s.starts_with("images/") || s.starts_with("previews/")).collect::<std::collections::BTreeSet<_>>(),
        "vignettes": std::fs::read_dir(ws.join("previews")).map(|d| d.flatten().map(|e| {
            let (width, height) = image::image_dimensions(e.path()).unwrap_or_default();
            json!({ "nom": e.file_name().to_string_lossy(), "octets": e.metadata().map(|m| m.len()).unwrap_or(0), "width": width, "height": height })
        }).collect::<Vec<_>>()).unwrap_or_default(),
    });

    // chaque échange est appliqué seul à la charge d'origine, pages connues = premier aperçu
    let mut mots = Vec::new();
    for echange in &echanges {
        let (avant, apres) = echange.split_once("=>").expect("avant=>après");
        let texte = serde_json::to_string(&charge).expect("charge");
        assert!(texte.contains(avant), "Texte à changer introuvable : {avant}");
        let modifiee: Charge = serde_json::from_str(&texte.replacen(avant, apres, 1)).expect("charge modifiée");
        let (troisieme, t) = chrono(|| moteur.apercu(&ws, modifiee, connues.clone()).expect("aperçu après un mot changé"));
        temps.insert(format!("apercu{}", 3 + mots.len()), json!(t));
        mots.push(json!({
            "echange": echange,
            "renvoyees": troisieme.pages.iter().enumerate().filter(|(_, p)| p.svg.is_some()).map(|(i, _)| i + 1).collect::<Vec<_>>(),
            "count": troisieme.count,
        }));
    }
    rapport["motChange"] = mots.first().cloned().unwrap_or(Value::Null);
    rapport["motsChanges"] = Value::Array(mots);

    let (pdf, t) = chrono(|| moteur.pdf(&ws, charge.clone()).expect("PDF"));
    temps.insert("pdf".into(), json!(t));
    documents_rendu::pdf::ecrire(&sortie.join("rust.pdf"), &pdf).expect("écriture du PDF");
    rapport["pdfOctets"] = json!(pdf.len());

    // erreurs : mêmes cas que l'oracle
    let absente = avec_bloc_en_tete(&charge, json!({ "type": "images", "columns": 1, "width": 80, "items": [{ "file": "images/absente.png", "caption": "Image absente" }] }));
    std::fs::write(ws.join("images").join("illisible.png"), "ceci n'est pas une image").expect("image illisible");
    let illisible = avec_bloc_en_tete(&charge, json!({ "type": "images", "columns": 1, "width": 80, "items": [{ "file": "images/illisible.png", "caption": "" }] }));
    let sans_graphique = Charge { data: charge.data.clone(), charts: Vec::new() };
    let source = std::str::from_utf8(embarque::modele().gabarit).expect("gabarit en UTF-8");
    let amorce = "#let d = json(\"data.json\")";
    let fautif = |ajout: &str| -> &'static [u8] { Box::leak(source.replacen(amorce, &format!("{amorce}\n{ajout}"), 1).into_boxed_str()).as_bytes() };
    let ws2 = dossier_de_travail(&sortie, "ws-gabarit-fautif", &jeu);
    rapport["erreurs"] = json!({
        "imageAbsente": message(moteur.apercu(&ws, absente.clone(), Vec::new())),
        "imageAbsentePdf": message(moteur.pdf(&ws, absente)),
        "imageIllisible": message(moteur.apercu(&ws, illisible, Vec::new())),
        "graphiqueAbsent": if charge.charts.is_empty() { Value::Null } else { message(moteur.apercu(&ws, sans_graphique, Vec::new())) },
        "gabaritSyntaxe": message(Moteur::nouveau(ressources(fautif("#let fautif = (1 + )\n#inconnue(3)"))).apercu(&ws2, charge.clone(), Vec::new())),
        "gabaritExecution": message(Moteur::nouveau(ressources(fautif("#let fautif = d.absent.champ"))).apercu(&ws2, charge.clone(), Vec::new())),
        "gabaritIndices": message(Moteur::nouveau(ressources(fautif("#let fautif = inconnue-var"))).apercu(&ws2, charge.clone(), Vec::new())),
        "donneesSansChapitres": message(moteur.apercu(&ws, Charge { data: json!("texte"), charts: charge.charts.clone() }, Vec::new())),
        "apresLesErreurs": message(moteur.apercu(&ws, charge.clone(), connues.clone())),
    });
    rapport["temps"] = Value::Object(temps.clone());
    std::fs::write(sortie.join("rust.json"), serde_json::to_string_pretty(&rapport).expect("rapport")).expect("rust.json");

    if let Some(dossier) = dossier_attendu {
        // même neutralisation que l'oracle : chaque dossier de travail, sous ses deux écritures
        let neutre = |texte: &str| {
            let mut texte = texte.to_string();
            for ws in [&ws2, &ws] {
                let brut = ws.to_string_lossy();
                texte = texte.replace(&brut.replace('\\', "/"), "<ws>").replace(&*brut, "<ws>");
            }
            texte
        };
        let erreurs: serde_json::Map<String, Value> = rapport["erreurs"]
            .as_object()
            .expect("erreurs")
            .iter()
            .filter(|(cle, _)| cle.as_str() != "apresLesErreurs")
            .map(|(cle, valeur)| (cle.clone(), valeur.as_str().map_or(Value::Null, |texte| Value::String(neutre(texte)))))
            .collect();
        let attendu = json!({ "hote": rapport["hote"], "count": premier.count, "marks": premier.marks, "motsChanges": rapport["motsChanges"], "erreurs": erreurs });
        let mut octets = Vec::new();
        let mut serialiseur = serde_json::Serializer::with_formatter(&mut octets, serde_json::ser::PrettyFormatter::with_indent(b" "));
        serde::Serialize::serialize(&attendu, &mut serialiseur).expect("attendu.json");
        std::fs::create_dir_all(&dossier).expect("dossier de attendu.json");
        std::fs::write(dossier.join("attendu.json"), octets).expect("attendu.json");
        println!("attendu.json écrit dans {}", dossier.display());
    }

    println!("{} — {} : {} pages, {} repères, PDF {} octets", rapport["hote"].as_str().unwrap_or_default(), rapport["jeu"].as_str().unwrap_or_default(), premier.count, premier.marks.len(), pdf.len());
    println!("temps (ms) : {}", temps.iter().map(|(k, v)| format!("{k} {:.0}", v.as_f64().unwrap_or(0.0))).collect::<Vec<_>>().join(", "));
    let mots: Vec<String> = rapport["motsChanges"].as_array().into_iter().flatten().map(|m| format!("{} : pages {}", m["echange"].as_str().unwrap_or_default(), m["renvoyees"])).collect();
    println!("second aperçu, pages renvoyées : {} ; {}", rapport["second"]["renvoyees"], mots.join(" ; "));
}
