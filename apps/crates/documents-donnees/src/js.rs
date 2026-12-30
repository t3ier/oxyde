//! Ce que JavaScript faisait sans qu'on le voie dans le code d'origine, et qu'il faut refaire
//! à la main pour que les fichiers écrits restent identiques octet pour octet :
//! `JSON.stringify` (ordre des clés, écriture des nombres, échappements), `String(x)`,
//! `x || défaut`, `\s` et `trim()`.

use std::fmt::Write as _;

use serde_json::{Map, Number};

use crate::Json;

/// `JSON.stringify(valeur)` si `indente` est faux, `JSON.stringify(valeur, null, 2)` sinon :
/// UTF-8 sans BOM, sans saut de ligne final.
pub(crate) fn ecrire(valeur: &Json, indente: bool) -> Vec<u8> {
    let mut sortie = String::with_capacity(256);
    ecrire_valeur(&mut sortie, valeur, indente, 0);
    sortie.into_bytes()
}

fn ecrire_valeur(sortie: &mut String, valeur: &Json, indente: bool, niveau: usize) {
    match valeur {
        Json::Null => sortie.push_str("null"),
        Json::Bool(vrai) => sortie.push_str(if *vrai { "true" } else { "false" }),
        Json::Number(nombre) => sortie.push_str(&self::nombre(nombre)),
        Json::String(texte) => ecrire_chaine(sortie, texte),
        Json::Array(liste) => {
            if liste.is_empty() {
                return sortie.push_str("[]");
            }
            sortie.push('[');
            for (rang, element) in liste.iter().enumerate() {
                separer(sortie, rang, indente, niveau + 1);
                ecrire_valeur(sortie, element, indente, niveau + 1);
            }
            fermer(sortie, ']', indente, niveau);
        }
        Json::Object(objet) => {
            if objet.is_empty() {
                return sortie.push_str("{}");
            }
            sortie.push('{');
            for (rang, (cle, element)) in entrees(objet).into_iter().enumerate() {
                separer(sortie, rang, indente, niveau + 1);
                ecrire_chaine(sortie, cle);
                sortie.push_str(if indente { ": " } else { ":" });
                ecrire_valeur(sortie, element, indente, niveau + 1);
            }
            fermer(sortie, '}', indente, niveau);
        }
    }
}

fn separer(sortie: &mut String, rang: usize, indente: bool, niveau: usize) {
    if rang > 0 {
        sortie.push(',');
    }
    if indente {
        sortie.push('\n');
        sortie.extend(std::iter::repeat_n("  ", niveau));
    }
}

fn fermer(sortie: &mut String, fermeture: char, indente: bool, niveau: usize) {
    if indente {
        sortie.push('\n');
        sortie.extend(std::iter::repeat_n("  ", niveau));
    }
    sortie.push(fermeture);
}

/// Échappements de `JSON.stringify` : `"`, `\`, les abréviations `\b \f \n \r \t`, les autres
/// caractères de contrôle en `\u00xx` (minuscules) ; tout le reste tel quel.
fn ecrire_chaine(sortie: &mut String, texte: &str) {
    sortie.push('"');
    for caractere in texte.chars() {
        match caractere {
            '"' => sortie.push_str("\\\""),
            '\\' => sortie.push_str("\\\\"),
            '\u{8}' => sortie.push_str("\\b"),
            '\u{c}' => sortie.push_str("\\f"),
            '\n' => sortie.push_str("\\n"),
            '\r' => sortie.push_str("\\r"),
            '\t' => sortie.push_str("\\t"),
            controle if controle < ' ' => {
                let _ = write!(sortie, "\\u{:04x}", controle as u32);
            }
            autre => sortie.push(autre),
        }
    }
    sortie.push('"');
}

/// Propriétés d'un objet dans l'ordre où JavaScript les énumère : d'abord les clés qui sont
/// des indices de tableau (`"0"`, `"7"`, `"12"`), par valeur croissante, puis les autres dans
/// l'ordre d'insertion. Sans effet sur un objet venu de l'interface, déjà dans cet ordre ; il
/// compte pour un fichier retouché à la main.
pub(crate) fn entrees(objet: &Map<String, Json>) -> Vec<(&String, &Json)> {
    let mut indices: Vec<(u32, &String, &Json)> = Vec::new();
    let mut autres = Vec::with_capacity(objet.len());
    for (cle, valeur) in objet {
        match indice(cle) {
            Some(rang) => indices.push((rang, cle, valeur)),
            None => autres.push((cle, valeur)),
        }
    }
    if indices.is_empty() {
        return autres;
    }
    indices.sort_by_key(|(rang, _, _)| *rang);
    indices.into_iter().map(|(_, cle, valeur)| (cle, valeur)).chain(autres).collect()
}

/// Indice de tableau au sens de JavaScript : entier écrit sans signe ni zéro de tête, au plus 2³² − 2.
fn indice(cle: &str) -> Option<u32> {
    let canonique = cle == "0" || (!cle.starts_with('0') && !cle.is_empty() && cle.bytes().all(|octet| octet.is_ascii_digit()));
    if !canonique {
        return None;
    }
    cle.parse::<u32>().ok().filter(|rang| *rang < u32::MAX)
}

/// Un nombre JSON tel que JavaScript le réécrit : tout y est un double.
pub(crate) fn nombre(nombre: &Number) -> String {
    // entier exactement représentable : le cas courant, sans passer par les flottants
    if let Some(entier) = nombre.as_i64() {
        if entier.unsigned_abs() <= 1 << 53 {
            return entier.to_string();
        }
    }
    match nombre.as_f64() {
        Some(double) => nombre_double(double),
        None => nombre.to_string(),
    }
}

/// `Number.prototype.toString` (ECMA-262 § 6.1.6.1.20) : les chiffres les plus courts qui
/// redonnent le même double, en notation décimale de 1e-7 à 1e21, avec exposant au-delà.
pub(crate) fn nombre_double(double: f64) -> String {
    if !double.is_finite() {
        return "null".to_string(); // JSON.stringify(NaN), JSON.stringify(Infinity)
    }
    if double == 0.0 {
        return "0".to_string(); // -0 compris
    }
    // Rust donne les mêmes chiffres les plus courts, sous la forme « d.ddde±x »
    let scientifique = format!("{:e}", double.abs());
    let (mantisse, exposant) = scientifique.split_once('e').unwrap_or((&scientifique, "0"));
    let chiffres: String = mantisse.chars().filter(char::is_ascii_digit).collect();
    let nombre_de_chiffres = chiffres.len() as i32;
    // position de la virgule : valeur = 0,chiffres × 10^virgule
    let virgule = exposant.parse::<i32>().unwrap_or(0) + 1;

    let mut texte = String::with_capacity(chiffres.len() + 8);
    if double < 0.0 {
        texte.push('-');
    }
    if nombre_de_chiffres <= virgule && virgule <= 21 {
        texte.push_str(&chiffres);
        texte.extend(std::iter::repeat_n('0', (virgule - nombre_de_chiffres) as usize));
    } else if 0 < virgule && virgule <= 21 {
        let (entiers, decimales) = chiffres.split_at(virgule as usize);
        let _ = write!(texte, "{entiers}.{decimales}");
    } else if -6 < virgule && virgule <= 0 {
        texte.push_str("0.");
        texte.extend(std::iter::repeat_n('0', (-virgule) as usize));
        texte.push_str(&chiffres);
    } else {
        let (premier, suite) = chiffres.split_at(1);
        texte.push_str(premier);
        if !suite.is_empty() {
            let _ = write!(texte, ".{suite}");
        }
        let puissance = virgule - 1;
        let _ = write!(texte, "e{}{}", if puissance < 0 { '-' } else { '+' }, puissance.abs());
    }
    texte
}

/// Propriétés que l'étalement `{ ...x }` tire d'une valeur : celles d'un objet, les éléments
/// d'un tableau ou les unités UTF-16 d'un texte, par indice ; rien pour `null`, un nombre ou un
/// booléen. Une moitié de paire isolée ne s'écrit pas en Rust : elle devient U+FFFD.
pub(crate) fn proprietes_etalees(valeur: &Json) -> Map<String, Json> {
    match valeur {
        Json::Object(champs) => champs.clone(),
        Json::Array(elements) => elements.iter().enumerate().map(|(rang, element)| (rang.to_string(), element.clone())).collect(),
        Json::String(texte) => texte
            .encode_utf16()
            .enumerate()
            .map(|(rang, unite)| (rang.to_string(), Json::String(char::from_u32(u32::from(unite)).unwrap_or('\u{fffd}').to_string())))
            .collect(),
        _ => Map::new(),
    }
}

/// Valeur « vraie » pour `||` et `!` : tout sauf `undefined`, `null`, `false`, `0` et `""`.
pub(crate) fn vrai(valeur: Option<&Json>) -> bool {
    match valeur {
        None | Some(Json::Null) => false,
        Some(Json::Bool(vrai)) => *vrai,
        Some(Json::Number(nombre)) => nombre.as_f64().is_some_and(|double| double != 0.0),
        Some(Json::String(texte)) => !texte.is_empty(),
        Some(Json::Array(_) | Json::Object(_)) => true,
    }
}

/// `String(valeur)`, ce que donne une valeur glissée dans un gabarit de chaîne
/// (`${audit.meta.clientName}`) : `None` est une propriété absente.
pub(crate) fn texte(valeur: Option<&Json>) -> String {
    match valeur {
        None => "undefined".to_string(),
        Some(Json::Null) => "null".to_string(),
        Some(Json::Bool(vrai)) => vrai.to_string(),
        Some(Json::Number(n)) => nombre(n),
        Some(Json::String(texte)) => texte.clone(),
        // Array.prototype.join : null donne une chaîne vide
        Some(Json::Array(liste)) => {
            let morceaux: Vec<String> = liste.iter().map(|element| if element.is_null() { String::new() } else { texte(Some(element)) }).collect();
            morceaux.join(",")
        }
        Some(Json::Object(_)) => "[object Object]".to_string(),
    }
}

/// Blanc au sens de `\s` et de `trim()` : ce n'est pas tout à fait `char::is_whitespace`
/// (U+FEFF en est, U+0085 n'en est pas).
pub(crate) fn est_blanc(caractere: char) -> bool {
    matches!(
        caractere,
        '\u{9}'..='\u{d}' | ' ' | '\u{a0}' | '\u{1680}' | '\u{2000}'..='\u{200a}' | '\u{2028}' | '\u{2029}' | '\u{202f}' | '\u{205f}' | '\u{3000}' | '\u{feff}'
    )
}

/// `Number(texte)` (ECMA-262 `StringToNumber`) : blancs rognés, vide → 0, `Infinity` signé,
/// `0x` / `0o` / `0b` sans signe, sinon décimal `[+-]chiffres[.chiffres][e[+-]chiffres]` ;
/// tout le reste → `NaN` (« 12px », « inf », « 1_000 »).
pub(crate) fn texte_en_nombre(texte: &str) -> f64 {
    let texte = rogner(texte);
    if texte.is_empty() {
        return 0.0;
    }
    match texte {
        "Infinity" | "+Infinity" => return f64::INFINITY,
        "-Infinity" => return f64::NEG_INFINITY,
        _ => {}
    }
    let base = match texte.get(..2) {
        Some("0x" | "0X") => 16,
        Some("0o" | "0O") => 8,
        Some("0b" | "0B") => 2,
        _ => 10,
    };
    if base != 10 {
        let chiffres = &texte[2..];
        if chiffres.is_empty() || !chiffres.chars().all(|c| c.is_digit(base)) {
            return f64::NAN;
        }
        return chiffres.chars().filter_map(|c| c.to_digit(base)).fold(0.0, |valeur, chiffre| valeur * f64::from(base) + f64::from(chiffre));
    }
    // grammaire décimale de JavaScript vérifiée à la main : `parse` de Rust accepte aussi
    // « inf », « NaN » ou « infinity », que Number() refuse
    let octets = texte.as_bytes();
    let mut rang = usize::from(matches!(octets[0], b'+' | b'-'));
    let chiffres = |rang: &mut usize| {
        let debut = *rang;
        while octets.get(*rang).is_some_and(u8::is_ascii_digit) {
            *rang += 1;
        }
        *rang - debut
    };
    let mut mantisse = chiffres(&mut rang);
    if octets.get(rang) == Some(&b'.') {
        rang += 1;
        mantisse += chiffres(&mut rang);
    }
    if mantisse == 0 {
        return f64::NAN;
    }
    if matches!(octets.get(rang), Some(b'e' | b'E')) {
        rang += 1;
        if matches!(octets.get(rang), Some(b'+' | b'-')) {
            rang += 1;
        }
        if chiffres(&mut rang) == 0 {
            return f64::NAN;
        }
    }
    if rang != octets.len() {
        return f64::NAN;
    }
    texte.parse().unwrap_or(f64::NAN)
}

/// `String.prototype.trim`.
pub(crate) fn rogner(texte: &str) -> &str {
    texte.trim_matches(est_blanc)
}
