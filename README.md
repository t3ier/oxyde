# Oxyde

Optimisation de Windows en Rust : recherche de fichiers instantanée, gestionnaire des tâches, gestionnaire de fichiers, visionneuse d'images, débloat (Widgets compris) et nettoyage du PC. L'application Paramètres de Windows, la barre des tâches, le menu Démarrer et le bureau ne sont jamais remplacés. Chaque module s'active ou se désactive séparément depuis une seule application (`Oxyde.exe`). Interface 100 % française, style Fluent (Windows 11). Chaque modification du système est inscrite dans un journal avant d'être faite : tout peut être annulé (page Options : « Supprimer Oxyde »).

Aucun module n'est activé avant votre choix. Oxyde ne contacte le réseau que pour chercher sa propre mise à jour (désactivable dans Réglages).

## Installer

Windows 11, droits administrateur. Téléchargez `oxyde.exe` depuis la [dernière version](https://github.com/t3ier/oxyde/releases/latest), puis :

1. Lancez `oxyde.exe` (administrateur requis) depuis n'importe quel dossier.
2. Cliquez sur « Installer Oxyde » : l'exécutable est copié dans `%ProgramFiles%\Oxyde`, une entrée « Applications installées » et un raccourci du menu Démarrer sont créés, puis l'exemplaire installé démarre.
3. Dans la fenêtre, activez les modules voulus.

## Mettre à jour

**Automatiquement.** Au démarrage, Oxyde cherche la dernière version publiée sur GitHub (une requête HTTPS vers `api.github.com`). S'il en existe une plus récente, une fenêtre la propose ; l'accepter télécharge `oxyde.exe`, contrôle son empreinte SHA-256 par rapport à celle publiée avec la version, puis remplace Oxyde, redéploie les modules **activés** (un module désactivé le reste) et relance Oxyde. Réglages > Mises à jour : couper la recherche au démarrage, ou la lancer à la demande. Les réglages (`%ProgramData%\Oxyde`, `%APPDATA%`) et les journaux sont conservés.

**À la main.** Lancez un `oxyde.exe` plus récent (clé USB, dossier réseau…) : l'écran d'accueil propose « Mettre à jour Oxyde » avec l'ancienne et la nouvelle version. Revenir à une version plus ancienne demande une confirmation explicite.

En ligne de commande (terminal administrateur) : `oxyde list`, `oxyde install <module>|all --yes`, `oxyde update <module>|all`, `oxyde uninstall <module>`, `oxyde rollback --yes`, `oxyde setup` (installe ou met à jour Oxyde lui-même).

## Publier une version

1. Incrémenter `version` dans `Cargo.toml`, puis commit et push.
2. `git tag v<version>` (identique à `Cargo.toml`) puis `git push origin v<version>`.

Le workflow `.github/workflows/release.yml` compile `oxyde.exe` et crée la release GitHub avec ce fichier ; les Oxyde installés la proposent à leur prochain démarrage.


## Compiler

Windows, Rust stable (édition 2024).

```
powershell -ExecutionPolicy Bypass -File scripts\build-all.ps1
```

Le script compile les modules (`scripts\build-plugins.ps1` : espace de travail Cargo, puis `plugins\rust-search`, qui est un projet à part), copie leurs exécutables dans `payload\` selon `payload.txt`, puis compile `oxyde.exe`, qui les embarque : `target\release\oxyde.exe`. Pour vérifier sans produire de version : `cargo check --workspace --all-targets` et `cargo test --workspace`.

## Pour aller plus loin

- `docs/INVENTAIRE.md` : ce que fait chaque module, ce qu'il change dans le système, comment l'annuler.
- `docs/ARCHITECTURE-EXPLORATEUR.md` : organisation du code de l'explorateur (fichiers par rôle, chargement des dossiers, règle des 800 lignes).
- `docs/CHARTE.md` : charte graphique = typographie et métriques de Windows 11 (Segoe UI Variable ; anthracite, couleurs d'état sémantiques, orange réservé au focus et à la progression ; jetons dans `common/src/design.rs`, liste de contrôle des nouveaux modules) ; `docs/EXPLOITATION.md` : mises à jour et retour arrière.


Sous licence MIT OR Apache-2.0.
