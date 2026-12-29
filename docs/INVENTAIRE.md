# Inventaire de ce que fait Oxyde

Source : lecture du code (aucune mesure). **Retour arrière** : OUI = valeur d'origine sauvegardée (journal `Program Files\Oxyde\journal`) avant le changement et restaurée ; PARTIEL = fragile ou incomplet ; NON = définitif. **Risque** : stabilité / sécurité de Windows.

Aucun module n'est activé avant le choix de l'utilisateur.

## A. Oxyde lui-même (`src/`)

| Id | Ce que ça fait | Retour arrière | Risque |
|---|---|---|---|
| A1 | `oxyde.exe` lancé hors de `Program Files\Oxyde` : écran d'accueil « Installer Oxyde » (copie dans `Program Files\Oxyde`, entrée « Applications installées », raccourci du menu Démarrer) | OUI (« Supprimer Oxyde ») | faible |
| A2 | Même écran quand Oxyde est déjà installé : « Mettre à jour Oxyde » (anciennes et nouvelle versions affichées ; version plus ancienne = confirmation). Remplace `Oxyde.exe` par renommage (`.old`/`.new`), redéploie les modules **activés** (jamais un module désactivé), met à jour `DisplayVersion`, relance la copie installée. Réglages et journaux conservés | — | faible |
| A2b | Recherche de mise à jour au démarrage (réglable) : `api.github.com/repos/t3ier/oxyde/releases/latest` en HTTPS ; la fenêtre propose, puis `oxyde.exe` est téléchargé dans `%ProgramData%\Oxyde\update`, son SHA-256 est comparé à celui de la release, puis `oxyde setup` met à jour. Hash différent = fichier supprimé, rien n'est lancé | — | faible |
| A3 | Point de restauration Windows avant chaque installation de module (`Checkpoint-Computer`, 1 par 24 h, échec ignoré, 120 s au plus) | filet manuel seulement | faible |
| A4 | « Supprimer Oxyde » / `rollback --yes` : désinstalle tous les modules dans l'ordre inverse puis Oxyde (entrée, raccourci, dossier) ; retire aussi l'ancienne tâche `Oxyde-update` si elle existe | OUI (bloque si un journal est corrompu) | faible |
| A5 | Ligne de commande : `list`, `install`, `update`, `uninstall`, `rollback`, `setup` | — | — |

## B. Modules retirés (gestionnaire de fichiers, index de recherche, gestionnaire des tâches)

« Explorateur », « Fichiers », l'index `rs.exe` et le gestionnaire des tâches `rtaskmgr-win32` n'existent plus. Sur un PC où ils étaient activés, la mise à jour (et « Supprimer Oxyde ») les retire (`src/install/retired.rs`) : tâches `oxyde-explorer-guard`, `rs-search-*` et `rtaskmgr*`, verbes de dossiers et `App Paths`, services et `SvcHostSplitThresholdInKB` rétablis depuis leurs sauvegardes, valeur `Debugger` de `taskmgr.exe` rendue à Windows (ou au remplaçant précédent), profil « Jeu » ou « Travail » annulé, puis les programmes. Un verbe de dossier repris depuis par un autre programme n'est pas touché. En cas d'échec, les sauvegardes restent et le retrait est retenté au démarrage suivant.

## C. acceleration (Accélération Windows)

| Id | Ce que ça fait | Retour arrière | Risque |
|---|---|---|---|
| C1 | Profils « Jeu » / « Travail » : arrête des services en marche, jamais les programmes ; chaque arrêt est d'abord écrit au journal | OUI | moyen |
| C2 | Groupes de `debloat.exe` : mises à jour tierces, arrière-plan, exclusions Defender et VBS (les deux derniers après confirmation) | OUI | moyen-élevé |
| C3 | Vide le cache mémoire (liste standby) à la demande | sans objet | faible |

## D. Débloat (`debloat`) — journal d'annulation par groupe

Principe : chaque changement est consigné avant d'être appliqué ; `--undo` rejoue à l'envers ; simulation par défaut.

| Id | Groupe | Retour arrière | Risque |
|---|---|---|---|
| D1 | `base` : services de télémétrie, cartes, rapport d'erreurs, diagnostics et AI Fabric désactivés ; stratégies (télémétrie, Copilot, Recall, publicités, GameDVR, Edge en arrière-plan…) | OUI | faible ; Edge affiche « géré par votre organisation » |
| D2 | `updaters` : services et tâches de mise à jour de logiciels tiers désactivés ; option `--with-winget` | OUI | moyen : ces logiciels ne se mettent plus à jour seuls |
| D3 | `background` : applications du Store hors de l'arrière-plan, pas de partage de mises à jour en pair à pair, pas de délai au démarrage | OUI | moyen |
| D4 | `defender` : exclusions d'analyse (caches de build, jeux) | PARTIEL (Tamper Protection) | **élevé** (sécurité) |
| D5 | `vbs` : désactive VBS et l'intégrité de la mémoire | PARTIEL (verrou UEFI possible) | **élevé** (sécurité) |

## G2. rust-photos (Oxyde Photos)

| Id | Ce que ça fait | Retour arrière | Risque |
|---|---|---|---|
| G2-1 | Copie `oxyde-photos.exe` dans `Program Files\oxyde-photos` et un raccourci « Oxyde Photos » (menu Démarrer) | OUI (suppression) | faible |
| G2-2 | Inscription par utilisateur (HKCU) comme programme d'ouverture des images : `Applications\oxyde-photos.exe`, ProgID `OxydePhotos.Image`, `Software\Oxyde\Photos\Capabilities`, valeur `OxydePhotos` sous `RegisteredApplications`, valeur `OxydePhotos.Image` sous `.ext\OpenWithProgids` | OUI (clés à nous supprimées en entier ; dans les clés partagées, seule notre valeur) | faible |
| G2-3 | **Aucun changement de l'application par défaut** : Windows 11 protège ce choix (UserChoice signé par un hachage). La page du module ouvre `ms-settings:defaultapps?registeredAppUser=OxydePhotos` | — | — |

## G3. rust-cleanup (Nettoyage)

Un programme `cleanup.exe` copié dans `Program Files\cleanup`, sans raccourci, sans service ni tâche planifiée : il ne tourne que lorsque la page « Nettoyage » de l'application le lance (`--items` pour mesurer, `--clean <id>…` pour supprimer).

**Le nettoyage est DÉFINITIF** : rien n'est sauvegardé ni envoyé à la Corbeille, la confirmation le dit. Seule la désactivation du module (suppression du programme) est annulable. Garde-fous : le dossier racine est conservé ; liens symboliques et jonctions ne sont ni suivis ni supprimés ; un fichier utilisé est laissé ; chaque racine est calculée depuis l'environnement et refusée si elle est trop haute (`C:\`, `C:\Windows`) ; les dossiers temporaires gardent ce qui a changé depuis moins de 24 h.

| Id | Ce que ça nettoie | Retour arrière | Risque |
|---|---|---|---|
| G3-1 | `%TEMP%` et `C:\Windows\Temp` (fichiers de plus de 24 h) | NON | faible |
| G3-2 | Rapports de plantage et vidages mémoire (CrashDumps, Minidump, WER) | NON | faible |
| G3-3 | Cache des miniatures (`thumbcache_*.db`) | NON (recréé par Windows) | faible |
| G3-4 | Caches de shaders DirectX / NVIDIA | NON (recréés) | faible : premier lancement d'un jeu plus lent |
| G3-5 | `SoftwareDistribution\Download` (service `wuauserv` arrêté puis relancé s'il tournait) | NON | moyen : une mise à jour non installée est retéléchargée |
| G3-6 | Cache d'optimisation de la distribution | NON (recréé) | faible |
| G3-7 | Corbeille (appel du shell, sans confirmation Windows) | NON | moyen : contenu irrécupérable |
| G3-8 | Caches d'Edge, Chrome et Firefox (pas les mots de passe ni l'historique) | NON (recréés) | faible : navigateur fermé de préférence |

Le groupe `widgets` du débloat (**Widgets** dans la page Débloat) désactive le panneau Widgets sans rien remplacer : stratégies `AllowNewsAndInterests` et `EnableFeeds` (HKLM), bouton de la barre `TaskbarDa` et `ShellFeedsTaskbarViewMode` (HKCU), puis arrêt de `Widgets.exe` et `WidgetService.exe`. Retour arrière OUI (journal du groupe, comme les autres groupes) ; risque faible : Win+W et la météo de l'écran de verrouillage ne fonctionnent plus.


## G4. rust-capture (Capture d'écran, résident)

Un programme `capture.exe` copié dans `Program Files\capture`, lancé à l'ouverture de session (tâche planifiée `oxyde-capture`, droits normaux). Il met une icône dans la zone de notification : le clic gauche fige l'écran sous le voile de la charte et laisse tracer une zone (Copier, Enregistrer, Fermer ; Échap, Entrée, Ctrl+S). Raccourcis : Impr. écran (zone), Ctrl+Impr. écran (écran entier), Alt+Impr. écran (fenêtre active), Win+Maj+S (zone), pris par un crochet clavier. Les images vont dans le presse-papiers ou `Images\Captures d'écran` (PNG) : aucun envoi en ligne. Désactiver le module arrête le programme et rend Impr. écran à Windows (`PrintScreenKeyForSnippingEnabled`). Aperçu : `OXYDE_PREVIEW=1` ouvre un faux écran, jamais l'écran réel.

## G5. rust-projets (Gestion de projets, résident)

Un programme `projets.exe` copié dans `Program Files\projets`, lancé à l'ouverture de session sans fenêtre (tâche planifiée `oxyde-projets`, droits normaux, argument `--background`). Icône dans la zone de notification : le clic ouvre la fenêtre en bas à droite (un clic ailleurs la ferme, sauf épinglée : elle reste alors au premier plan ; la croix la cache ; « Quitter » au clic droit). La liste commence par les « Tâches », hors de tout projet, repliables. Le menu (☰) mène à « Aujourd'hui » (retards, rappels du jour et des 7 jours suivants, tâches à faire ; une pastille sur l'icône signale ce qui attend) et à la « Corbeille » (tout ce qui se supprime y reste jusqu'à suppression définitive). Tâches et cases se réordonnent à la souris. La fenêtre se redimensionne de 400 × 660 à 460 × 780. Raccourci global Ctrl+H (recherche), coupable dans la page du module. Un projet : liens (ouverts un par un dans le navigateur par défaut, ou tous en onglets dans Edge), cases à cocher, notes mises en forme, rappels (notification Windows), pièces jointes (bouton « + », Ctrl+V ou glisser-déposer, 50 Mo). Données dans `%LOCALAPPDATA%\rust-projets`, une sauvegarde par jour dans `%LOCALAPPDATA%\rust-projets-sauvegardes` (7 conservées). Réseau : les icônes des sites liés, demandées à ces sites seuls (`curl`), revérifiées une fois par jour. `projets.exe --import fichier.json` ajoute des projets au même format que les données. Désactiver le module retire programme, tâche et raccourci ; les données restent. Aperçu : `OXYDE_PREVIEW=1` (projets inventés, `OXYDE_PROJETS_VIEW=liste|projet|rappel|nouveau|lien|renommer|charge|aujourdhui|corbeille|menu|bulle|vide`).

## H. Constats connus (stabilité / sécurité)

- Trois mécanismes de sauvegarde (journal, clé d’état HKLM, fichiers undo) : pas de vue unique de « ce qui a été changé ».
- Les fichiers d'annulation de débloat de l'ancienne version sont dans `ProgramData` (moins protégé que `Program Files`).
- Plusieurs couches Win32 cumulées dans les binaires (`winapi`, `windows-sys`, `windows`) : poids de compilation.
