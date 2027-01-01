# Oxyde

**La boîte à outils Windows.** Une seule application (`Oxyde.exe`), écrite en Rust, qui réunit de quoi remettre un PC au propre et travailler dessus :

- **Modules**, intégrés à Oxyde : Accélération Windows, Débloat (Widgets compris) et Nettoyage.
- **Applications**, installées à la demande : Snap (capture d'écran), DocForge (documents techniques), Blueprint (diagrammes), Pilot (gestion de projets) et Pixel (photos). Dans Windows, elles s'appellent « Oxyde Snap », « Oxyde DocForge », etc., dans le dossier « Oxyde » du menu Démarrer.

L'Explorateur de fichiers, l'application Paramètres de Windows, la barre des tâches, le menu Démarrer et le bureau ne sont jamais remplacés. Interface 100 % française, style plat à angles droits. Chaque modification du système est inscrite dans un journal avant d'être faite : tout peut être annulé (Réglages : « Supprimer Oxyde »).

Rien n'est installé ni modifié avant votre choix. Oxyde ne contacte le réseau que pour chercher sa propre mise à jour (désactivable dans Réglages). Le module Gestion de projets, s'il est activé, demande en plus leur icône aux sites des liens que vous y enregistrez.

## Installer

Windows 11, droits administrateur. Téléchargez `oxyde.exe` depuis la [dernière version](https://github.com/t3ier/oxyde/releases/latest), puis :

1. Lancez `oxyde.exe` (administrateur requis) depuis n'importe quel dossier.
2. Cliquez sur « Installer Oxyde » : l'exécutable est copié dans `%ProgramFiles%\Oxyde`, une entrée « Applications installées » et un raccourci du menu Démarrer sont créés, puis l'exemplaire installé démarre.
3. Dans la fenêtre, installez les applications voulues ; réglez les modules dans leur page.

## Mettre à jour

**Automatiquement.** Au démarrage, Oxyde cherche la dernière version publiée sur GitHub (une requête HTTPS vers `api.github.com`). S'il en existe une plus récente, une fenêtre la propose ; l'accepter télécharge `oxyde.exe`, contrôle son empreinte SHA-256 par rapport à celle publiée avec la version, puis remplace Oxyde, met à jour les applications installées et les modules et relance Oxyde. Réglages > Mises à jour : couper la recherche au démarrage, ou la lancer à la demande. Les réglages (`%ProgramData%\Oxyde`, `%APPDATA%`) et les journaux sont conservés.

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

Le script compile les modules (`scripts\build-plugins.ps1` : espace de travail Cargo), copie leurs exécutables dans `payload\` selon `payload.txt`, puis compile `oxyde.exe`, qui les embarque : `target\release\oxyde.exe`. Pour vérifier sans produire de version : `cargo check --workspace --all-targets` et `cargo test --workspace`.

## Pour aller plus loin

- `docs/INVENTAIRE.md` : ce que fait chaque module, ce qu'il change dans le système, comment l'annuler.
- `docs/CHARTE.md` : charte graphique (style plat à angles droits inspiré d'ArtCraft, police Figtree, un bleu d'accent ; jetons dans `common/src/design.rs`, liste de contrôle des nouveaux modules) ; `docs/EXPLOITATION.md` : mises à jour et retour arrière.


Sous licence MIT OR Apache-2.0.
