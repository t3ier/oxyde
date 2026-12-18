//! Les raccourcis clavier de tous les programmes Oxyde, pour la carte « Raccourcis clavier » des Réglages.
//! À tenir à jour à chaque ajout ou retrait d'un raccourci : un test vérifie que la table n'est pas vide et sans doublon.

/// (titre de la carte, [(action, touches)]).
pub(crate) const GROUPES: &[(&str, &[(&str, &str)])] = &[(
    "Raccourcis ajoutés par Oxyde",
    &[("Ouvrir le gestionnaire des tâches", "Ctrl+Maj+Échap")],
)];

#[cfg(test)]
mod tests {
    use super::GROUPES;

    #[test]
    fn la_table_est_complete_et_sans_doublon() {
        assert!(!GROUPES.is_empty());
        for (titre, l) in GROUPES {
            assert!(!l.is_empty(), "{titre} est vide");
            let mut vus = std::collections::HashSet::new();
            for (action, touches) in *l {
                assert!(!action.is_empty() && !touches.is_empty());
                assert!(vus.insert(*action), "{titre} : « {action} » deux fois");
            }
        }
    }
}
