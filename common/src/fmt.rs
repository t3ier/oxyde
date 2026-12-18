//! Formatage des nombres affichés, en français.

/// Une taille : « 900 o », « 1,5 Ko », « 12 Ko », « 340 Mo », « 1,2 Go », « 2,5 To ». Unités de 1024, une décimale
/// (virgule) sous 10, entier au-delà. Un seul arrondi pour toute l'interface.
pub fn size_fr(b: u64) -> String {
    const UNITS: [&str; 4] = ["Ko", "Mo", "Go", "To"];
    if b < 1024 {
        return format!("{b} o");
    }
    let mut v = b as f64 / 1024.0;
    let mut u = 0;
    // 1023,9 s'arrondit à 1024 : on passe à l'unité suivante plutôt que d'afficher « 1024 Ko »
    while v >= 1023.5 && u + 1 < UNITS.len() {
        v /= 1024.0;
        u += 1;
    }
    let tenth = format!("{v:.1}");
    if v < 10.0 && tenth != "10.0" { format!("{tenth} {}", UNITS[u]).replace('.', ",") } else { format!("{v:.0} {}", UNITS[u]) }
}

#[cfg(test)]
mod tests {
    use super::size_fr;

    #[test]
    fn one_rounding_for_every_unit() {
        assert_eq!(size_fr(0), "0 o");
        assert_eq!(size_fr(900), "900 o");
        assert_eq!(size_fr(1536), "1,5 Ko");
        assert_eq!(size_fr(12 * 1024), "12 Ko");
        assert_eq!(size_fr(1_536_000), "1,5 Mo");
        assert_eq!(size_fr(340 << 20), "340 Mo");
        assert_eq!(size_fr(1_300_000_000), "1,2 Go");
        assert_eq!(size_fr(5 << 39), "2,5 To");
    }

    #[test]
    fn a_value_that_rounds_to_the_next_unit_uses_it() {
        assert_eq!(size_fr((1 << 20) - 1), "1,0 Mo");
        assert_eq!(size_fr(10 * 1024 - 5), "10 Ko");
    }
}
