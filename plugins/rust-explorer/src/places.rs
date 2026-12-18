//! Réglages du volet de gauche : favoris, éléments épinglés aux Bibliothèques, éléments détachés et ordre personnalisé
//! par catégorie. Fichier texte simple, une ligne par réglage, tolérant aux erreurs (lignes inconnues ignorées) :
//!
//! ```text
//! favori=C:\Dossier
//! bibliotheque=C:\Autre dossier
//! masque=c:\users\x\musique
//! ordre.bibliotheques=c:\users\x\bureau|c:\users\x\documents
//! ```
//!
//! En mode aperçu (`OXYDE_PREVIEW`), le fichier vit dans %TEMP%\oxyde-preview : les réglages réels ne sont jamais touchés.
use oxyde_common::guard::{LockExt, ResultExt};
use std::{env, fs, path::{Path, PathBuf}};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cat { Fav, Lib, Web, Pc, Net }

impl Cat {
    pub const ALL: [Cat; 5] = [Cat::Fav, Cat::Lib, Cat::Web, Cat::Pc, Cat::Net];
    pub fn id(self) -> &'static str {
        match self { Cat::Fav => "favoris", Cat::Lib => "bibliotheques", Cat::Web => "internet", Cat::Pc => "pc", Cat::Net => "reseaux" }
    }
    pub fn title(self) -> &'static str {
        match self { Cat::Fav => "Favoris", Cat::Lib => "Bibliothèques", Cat::Web => "Internet", Cat::Pc => "Ce PC", Cat::Net => "Réseaux" }
    }
}

#[derive(Default, Clone, PartialEq, Eq, Debug)]
pub struct Settings {
    pub favs: Vec<PathBuf>,
    /// éléments (dossiers ou fichiers) épinglés par l'utilisateur aux Bibliothèques
    pub libs: Vec<PathBuf>,
    /// clés des Bibliothèques par défaut que l'utilisateur a détachées
    pub hidden: Vec<String>,
    pub order: Vec<(Cat, Vec<String>)>,
}

/// Clé stable d'un chemin : minuscules, sans barre finale.
pub fn key(p: &Path) -> String {
    p.to_string_lossy().trim_end_matches('\\').to_lowercase()
}

pub fn preview() -> bool { env::var_os("OXYDE_PREVIEW").is_some() }

fn dir() -> Option<PathBuf> {
    if preview() { return Some(env::temp_dir().join("oxyde-preview")); }
    oxyde_common::paths::appdata("Oxyde")
}

fn file() -> Option<PathBuf> { dir().map(|d| d.join("rust-explorer-volet.txt")) }

impl Settings {
    pub fn parse(s: &str) -> Settings {
        let mut st = Settings::default();
        for line in s.lines() {
            let line = line.trim();
            let Some((k, v)) = line.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            if v.is_empty() { continue; }
            match k {
                "favori" => { let p = PathBuf::from(v); if !st.favs.iter().any(|x| key(x) == key(&p)) { st.favs.push(p); } }
                "bibliotheque" => { let p = PathBuf::from(v); if !st.libs.iter().any(|x| key(x) == key(&p)) { st.libs.push(p); } }
                "masque" => st.hidden.push(v.to_lowercase()),
                _ => if let Some(c) = k.strip_prefix("ordre.").and_then(|c| Cat::ALL.into_iter().find(|x| x.id() == c)) {
                    let keys: Vec<String> = v.split('|').map(|x| x.trim().to_lowercase()).filter(|x| !x.is_empty()).collect();
                    st.order.retain(|(x, _)| *x != c);
                    st.order.push((c, keys));
                },
            }
        }
        st
    }

    pub fn to_text(&self) -> String {
        let mut s = String::new();
        for p in &self.favs { s += &format!("favori={}\n", p.to_string_lossy()); }
        for p in &self.libs { s += &format!("bibliotheque={}\n", p.to_string_lossy()); }
        for k in &self.hidden { s += &format!("masque={k}\n"); }
        for (c, v) in &self.order { if !v.is_empty() { s += &format!("ordre.{}={}\n", c.id(), v.join("|")); } }
        s
    }

    pub fn order_of(&self, c: Cat) -> &[String] {
        self.order.iter().find(|(x, _)| *x == c).map_or(&[], |(_, v)| v.as_slice())
    }

    pub fn set_order(&mut self, c: Cat, keys: Vec<String>) {
        self.order.retain(|(x, _)| *x != c);
        self.order.push((c, keys));
    }
}

/// Lit les réglages. Premier lancement : reprend les anciens dossiers épinglés (Accès rapide) comme épinglés aux
/// Bibliothèques ; en aperçu, des favoris simulés pour les captures.
pub fn load() -> Settings {
    let Some(f) = file() else { return Settings::default() };
    if let Some(st) = read_cached(&f) { return st; }
    let mut st = Settings::default();
    if preview() {
        for p in [r"C:\Windows\Fonts", r"C:\Windows\System32\drivers\etc\hosts", r"C:\Windows\Logs"] {
            if Path::new(p).exists() { st.favs.push(p.into()); }
        }
        save(&st);
    } else if let Some(old) = oxyde_common::paths::appdata(r"Oxyde\rust-explorer-pins.txt")
        && let Ok(s) = fs::read_to_string(old) {
            st.libs = s.lines().map(str::trim).filter(|l| !l.is_empty()).map(PathBuf::from).collect();
            save(&st);
        }
    st
}

pub fn save(st: &Settings) {
    let Some(f) = file() else { return };
    oxyde_common::atomic::save(&f, st.to_text()).log_err("rust-explorer", "bibliothèques et favoris");
}

/// Dernière lecture du fichier : (chemin, date de modification, taille, réglages). Le clic droit et la peinture du volet demandent
/// les réglages à chaque fois : relire et analyser le fichier à chaque appel est inutile tant qu'il n'a pas changé (une autre
/// fenêtre qui l'écrit change sa date ou sa taille).
static CACHE: std::sync::Mutex<Option<(PathBuf, std::time::SystemTime, u64, Settings)>> = std::sync::Mutex::new(None);

fn read_cached(f: &Path) -> Option<Settings> {
    let m = fs::metadata(f).ok()?;
    let stamp = (m.modified().ok()?, m.len());
    let mut c = CACHE.lock_safe();
    if let Some((p, t, n, st)) = c.as_ref() && p == f && (*t, *n) == stamp { return Some(st.clone()); }
    let st = Settings::parse(&fs::read_to_string(f).ok()?);
    *c = Some((f.to_path_buf(), stamp.0, stamp.1, st.clone()));
    Some(st)
}

fn toggle(v: &mut Vec<PathBuf>, p: &Path) {
    if let Some(i) = v.iter().position(|x| key(x) == key(p)) { v.remove(i); } else { v.push(p.to_path_buf()); }
}

pub fn is_fav(p: &Path) -> bool { load().favs.iter().any(|x| key(x) == key(p)) }
pub fn is_lib(p: &Path) -> bool { load().libs.iter().any(|x| key(x) == key(p)) }

pub fn toggle_fav(p: &Path) { let mut s = load(); toggle(&mut s.favs, p); save(&s); }

/// Épingle `p` aux Bibliothèques, ou le détache (un dossier par défaut détaché est seulement masqué).
pub fn toggle_lib(p: &Path) {
    let mut s = load();
    let k = key(p);
    if let Some(i) = s.hidden.iter().position(|x| *x == k) { s.hidden.remove(i); } else { toggle(&mut s.libs, p); }
    save(&s);
}


/// Détache un élément des Bibliothèques : épinglé par l'utilisateur, il est retiré ; par défaut, il est masqué.
pub fn detach_lib(p: &Path) {
    let mut s = load();
    let k = key(p);
    if s.libs.iter().any(|x| key(x) == k) { s.libs.retain(|x| key(x) != k); } else if !s.hidden.contains(&k) { s.hidden.push(k); }
    save(&s);
}

pub fn restore_libs() { let mut s = load(); s.hidden.clear(); save(&s); }

/// Pour le tri : minuscules sans accents, pour qu'« Écrans » ne passe pas après « Zèbre ».
pub fn fold(s: &str) -> String {
    s.chars().flat_map(char::to_lowercase).map(|c| match c {
        'à' | 'â' | 'ä' => 'a', 'ç' => 'c', 'é' | 'è' | 'ê' | 'ë' => 'e', 'î' | 'ï' => 'i', 'ô' | 'ö' => 'o', 'ù' | 'û' | 'ü' => 'u', c => c,
    }).collect()
}

/// Alphabétique par défaut ; les éléments de `order` d'abord, dans cet ordre (les nouveaux viennent après, alphabétiquement).
pub fn arrange<T>(v: &mut [T], key_of: impl Fn(&T) -> String, title_of: impl Fn(&T) -> String, order: &[String]) {
    v.sort_by_key(|x| fold(&title_of(x)));
    v.sort_by_key(|x| { let k = key_of(x); order.iter().position(|o| *o == k).unwrap_or(usize::MAX) });
}

/// Nouvel ordre après avoir glissé `k` à la position d'insertion `at` (0..=len, comptée avant le retrait).
pub fn dropped(keys: &[String], k: &str, at: usize) -> Vec<String> {
    let mut v = keys.to_vec();
    if let Some(i) = v.iter().position(|x| x == k) {
        let it = v.remove(i);
        v.insert(if at > i { at - 1 } else { at }.min(v.len()), it);
    }
    v
}

/// « 120 Go libres sur 476 Go » : espace d'un disque, en unités françaises.
pub fn cap_text(free: u64, total: u64) -> String {
    format!("{} libres sur {}", disk_size(free), disk_size(total))
}

fn disk_size(b: u64) -> String { oxyde_common::fmt::size_fr(b) }

#[cfg(test)]
mod tests {
    use super::*;

    fn keys(v: &[&str]) -> Vec<String> { v.iter().map(|s| s.to_string()).collect() }

    #[test]
    fn the_cache_follows_the_file() {
        let f = env::temp_dir().join(format!("rx-places-{}.txt", std::process::id()));
        fs::write(&f, "favori=C:\\a\n").unwrap();
        assert_eq!(read_cached(&f).unwrap().favs, [PathBuf::from("C:\\a")]);
        fs::write(&f, "favori=C:\\a\nfavori=C:\\bb\n").unwrap(); // autre taille : relu
        assert_eq!(read_cached(&f).unwrap().favs.len(), 2);
        let _ = fs::remove_file(&f);
        assert!(read_cached(&f).is_none());
    }

    #[test]
    fn settings_round_trip_and_tolerate_garbage() {
        let mut s = Settings { favs: vec![r"C:\a".into(), r"C:\b\f.txt".into()], libs: vec![r"D:\x".into()], hidden: keys(&["c:\\m"]), order: vec![] };
        s.set_order(Cat::Lib, keys(&["c:\\z", "c:\\y"]));
        assert_eq!(Settings::parse(&s.to_text()), s);
        let t = Settings::parse("n'importe quoi\n=\nfavori=\nfavori=C:\\ok\nfavori=c:\\OK\\\nordre.inconnu=a|b\nordre.pc=|x||y\n\u{0}\n");
        assert_eq!(t.favs.len(), 1);
        assert_eq!(t.order_of(Cat::Pc), keys(&["x", "y"]).as_slice());
        assert_eq!(Settings::parse("").to_text(), "");
    }

    #[test]
    fn alphabetical_by_default_then_custom_order() {
        let mut v = vec!["Vidéos", "Bureau", "Écrans", "Documents"];
        arrange(&mut v, |s| s.to_lowercase(), |s| s.to_string(), &[]);
        assert_eq!(v, ["Bureau", "Documents", "Écrans", "Vidéos"]);
        arrange(&mut v, |s| s.to_lowercase(), |s| s.to_string(), &keys(&["vidéos", "bureau"]));
        assert_eq!(v, ["Vidéos", "Bureau", "Documents", "Écrans"]);
    }

    #[test]
    fn moving_and_dropping() {
        let k = keys(&["a", "b", "c"]);
        assert_eq!(dropped(&k, "a", 3), keys(&["b", "c", "a"]));
        assert_eq!(dropped(&k, "c", 0), keys(&["c", "a", "b"]));
        assert_eq!(dropped(&k, "b", 2), k);
    }

    #[test]
    fn disk_text_is_french() {
        assert_eq!(cap_text(120 << 30, 476 << 30), "120 Go libres sur 476 Go");
        assert_eq!(disk_size(3 << 40), "3,0 To");
    }
}
