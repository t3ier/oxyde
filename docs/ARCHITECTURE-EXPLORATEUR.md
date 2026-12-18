# Architecture de l'explorateur (`plugins/rust-explorer`)

Fichiers (gestionnaire de fichiers, `rs-files.exe`). Depuis la 0.9.12, `main.rs` ne contient plus que l'état, les constantes et `main()` ; le reste est réparti par rôle. **Aucun fichier `.rs` ne dépasse 800 lignes** (test `no_source_file_is_longer_than_800_lines`) : au-delà, on découpe.

## Où se trouve quoi

| Fichier | Rôle |
|---|---|
| `main.rs` | Constantes, état de la fenêtre (`State`, `ST`), historique, placement mémorisé, **chargement d'un dossier** (`load`, `load_now`, `load_with`, `finish_load`), tailles de dossiers, `main()` |
| `listing.rs` | `Row`, lecture des dossiers (`rows_of`), tri (`sort_rows`, clés précalculées), regroupement par date, textes des colonnes, `is_plain`, `same_listing` |
| `pending.rs` | `run` : exécute un travail lent sur un thread et en rend le résultat plus tard ; sert au listing des gros dossiers |
| `watch.rs` | Actualisation automatique du dossier ouvert : un seul thread permanent (`ReadDirectoryChangesW`, rafales fusionnées) qui donne les noms touchés ; la fenêtre ne relit que ceux-là (`listing::patched`), tout le dossier au-delà de 256 noms |
| `net.rs` | Sonde d'un serveur de fichiers (ports 445/139, 3 s au plus) avant de lister un partage : un partage éteint est dit injoignable sans attendre Windows |
| `search.rs` | Recherche `? termes` (service NTFS `rs`, repli local, clavier d'une autre langue) |
| `tabs.rs` | Onglets |
| `listcache.rs` | Listes des 24 derniers dossiers visités, en mémoire : un dossier revu s'affiche tout de suite, la lecture du disque le confirme ensuite |
| `repair.rs`, `takeover.rs` | Le gardien (`--guard`) : remet les verbes de dossier après une mise à jour de Windows, Win+E, et reprend les fenêtres de l'Explorateur de Windows ouvertes sur un vrai dossier (`explorer.exe <dossier>`, qu'aucun verbe ne redirige) |
| `actions.rs` | Ouvrir, coller, nouveau, menus clic droit (fichiers, fond du dossier), cmd / PowerShell |
| `wndproc.rs` | Procédure de la fenêtre et des zones d'édition ; **un fichier par gros message** dans `wndproc/` : `create.rs` (WM_CREATE), `ui_cmd.rs` (commandes de la barre et du volet), `notify.rs` (WM_NOTIFY de la liste, une fonction par notification) |
| `sh.rs` + `sh/` | Intégration du shell par COM : menu contextuel, copie et renommage (`IFileOperation`), éjection ; `sh/portable.rs` (téléphones MTP), `sh/thumbs.rs` (vignettes : file la plus récente d'abord, 3 threads, lignes hors zone visible rendues à la liste), `sh/thumbcache.rs` (cache disque des vignettes d'images, `%LOCALAPPDATA%\Oxyde\vignettes`, limite réglée dans Oxyde, les plus anciennes partent quand elle est atteinte ; `precache.rs` le remplit d'avance à la demande, `--cache-thumbs`, et écrit son avancement pour Oxyde ; socle partagé : `common/src/thumbstore.rs`), `sh/menuskip.rs` (le menu de Nextcloud n'est créé que dans ses dossiers : 60 ms de moins par clic droit ailleurs), `sh/iconcache.rs` (cache disque des icônes des .exe et raccourcis, en `.ico`, `%LOCALAPPDATA%\Oxyde\icones`), `sh/icons.rs` (icônes propres aux exe/lnk/ico/url/scr, lues par deux threads, la dernière demandée d'abord), `sh/clip.rs` (presse-papiers), `sh/dnd.rs` (glisser-déposer OLE) |
| `ui.rs` + `ui/` | Cadre peint (onglets, barre, pilule d'adresse, ligne d'état) ; `ui/nav.rs` (volet gauche, lecteurs, éjection), `ui/drives.rs` (nom et place libre des disques : dernière valeur connue, relue par un thread), `ui/list.rs` (dessin des lignes et vignettes, colonnes) |
| `jobs.rs` | Copie en arrière-plan (plusieurs fichiers à la fois sur SSD, sans cache pour les gros) |
| `places.rs`, `cloud.rs` | Favoris et bibliothèques ; OneDrive, Nextcloud, réseau |
| `menu.rs`, `quicklook.rs`, `shellwin.rs` | Menu peint, aperçu (Espace), fenêtre shell (la Corbeille reste celle de Windows) |
| `tests.rs`, `search_tests.rs` | Tests de l'explorateur |

Les éléments partagés entre fichiers sont `pub(crate)` ; `main.rs` les réexporte (`use listing::*;` …), si bien qu'un appel s'écrit toujours `sort_rows(…)`, `ui::nav_init(…)`, `sh::eject(…)`.

## Le chargement d'un dossier

1. `load(h, dir)` fixe le tri mémorisé du dossier, puis lit les lignes **sur un thread** (`pending::run`).
2. Si la lecture finit en moins de 40 ms (`LISTING_WAIT`), le résultat est affiché tout de suite, comme avant : rien ne change pour un dossier ordinaire.
3. Sinon la fenêtre reste utilisable, l'adresse affiche la destination, et le thread poste `WM_LISTED` à la fin. Un chargement plus récent rend le résultat périmé (`LOAD_ERA`) : il est ignoré.
4. Les dossiers qui passent par des objets du thread d'interface (favoris, Corbeille, téléphones) restent lus de façon synchrone (`listing::is_plain`).
5. `load_now` attend toujours le résultat : à utiliser quand on agit sur les lignes juste après (sélection d'un fichier, démarrage).
6. Un dossier réseau ou synchronisé qui n'a rien rendu après 10 s est abandonné (`give_up`) : la liste dit « Ce dossier ne répond pas », le thread finit seul. Un dossier local n'est jamais abandonné.
7. Le même chemin sert à l'actualisation automatique (`quiet`) : si rien n'a changé à l'écran, rien n'est refait ; sinon les tailles de dossiers déjà connues sont gardées et la sélection est rendue par nom.

## Règles pour ajouter du code

- Un nouveau gros bloc va dans son propre fichier (ou sous-dossier) plutôt que dans `main.rs` ; le test des 800 lignes l'impose.
- Aucun appel du thread d'interface qui peut bloquer (disque, réseau, COM lent) : passer par `pending::run` ou un thread nommé protégé par `guard(…)` (un panic dans un thread n'arrête pas le programme et laisse une trace dans `%TEMP%\rx-crash.log`).
- Après chaque modification : `tools\verifier-charte.ps1` (charte, compilation sans avertissement), puis `cargo test -p rust-explorer`.
