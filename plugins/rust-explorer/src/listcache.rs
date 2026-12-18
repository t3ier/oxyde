//! Les listes des derniers dossiers visités, en mémoire : revenir dans un dossier (Précédent, remonter, y rentrer) l'affiche
//! tout de suite, sans attendre le disque ou le réseau ; la lecture qui suit, en arrière-plan, corrige ce qui a changé.
//! Propre au thread d'interface.
use crate::listing::Row;
use std::{cell::RefCell, path::{Path, PathBuf}};

/// Dossiers gardés ; le plus ancien visité sort.
const FOLDERS: usize = 24;
/// Un dossier plus gros n'est pas gardé : sa copie pèserait plus que l'attente évitée.
const ROWS_MAX: usize = 20_000;

thread_local! { static CACHE: RefCell<Vec<(PathBuf, Vec<Row>)>> = const { RefCell::new(Vec::new()) }; }

fn put(cache: &mut Vec<(PathBuf, Vec<Row>)>, dir: &Path, rows: &[Row]) {
    cache.retain(|(d, _)| d != dir);
    if rows.is_empty() || rows.len() > ROWS_MAX { return; }
    if cache.len() >= FOLDERS { cache.remove(0); }
    cache.push((dir.to_path_buf(), rows.to_vec()));
}

fn get(cache: &[(PathBuf, Vec<Row>)], dir: &Path) -> Option<Vec<Row>> {
    let rows = &cache.iter().find(|(d, _)| d == dir)?.1;
    // les vignettes appartiennent à la liste d'images du dossier affiché : elles sont redemandées (au cache disque)
    Some(rows.iter().cloned().map(|mut r| { r.thumb = -2; r }).collect())
}

/// Garde la liste de `dir` telle qu'elle est affichée (tailles des dossiers déjà calculées comprises).
pub(crate) fn keep(dir: &Path, rows: &[Row]) { CACHE.with_borrow_mut(|c| put(c, dir, rows)); }

pub(crate) fn rows_of(dir: &Path) -> Option<Vec<Row>> { CACHE.with_borrow(|c| get(c, dir)) }

#[cfg(test)]
mod tests {
    use super::*;

    fn rows(n: usize) -> Vec<Row> {
        (0..n).map(|i| { let mut r = crate::listing::row(format!("f{i}"), None); r.thumb = 7; r.size = 42; r }).collect()
    }

    #[test]
    fn a_visited_folder_comes_back_with_its_sizes_and_asks_its_thumbnails_again() {
        let mut c = Vec::new();
        put(&mut c, Path::new(r"C:\a"), &rows(3));
        let back = get(&c, Path::new(r"C:\a")).unwrap();
        assert_eq!(back.len(), 3);
        assert!(back.iter().all(|r| r.thumb == -2 && r.size == 42));
        assert!(get(&c, Path::new(r"C:\b")).is_none());
    }

    #[test]
    fn the_oldest_folder_leaves_and_huge_or_empty_ones_are_not_kept() {
        let mut c = Vec::new();
        for i in 0..FOLDERS + 2 { put(&mut c, &PathBuf::from(format!(r"C:\d{i}")), &rows(1)); }
        assert_eq!(c.len(), FOLDERS);
        assert!(get(&c, Path::new(r"C:\d0")).is_none() && get(&c, Path::new(r"C:\d1")).is_none() && get(&c, Path::new(r"C:\d2")).is_some());
        put(&mut c, Path::new(r"C:\d2"), &rows(ROWS_MAX + 1));
        assert!(get(&c, Path::new(r"C:\d2")).is_none(), "devenu trop gros : l'ancienne copie part aussi");
        put(&mut c, Path::new(r"C:\d3"), &[]);
        assert!(get(&c, Path::new(r"C:\d3")).is_none());
    }
}
