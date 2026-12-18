# Charte graphique Oxyde

**Oxyde reprend de Windows 11 la typographie et les métriques** (applications natives Win32, GDI / GDI+) ; codes de règles : PRI, COU, TYP, ESP, FOR, OMB, HAU, ANI, ICO, ETA, composants. Polices, tailles,
graisses, hauteurs et rayons sont ceux des applications Windows natives (Segoe UI Variable, rampe typographique officielle).
**La référence visuelle est l'application Fichiers (`plugins/rust-explorer`)** : police, tailles, graisses, hauteurs de ligne et en-têtes de colonnes y ont été validés ; tous les autres modules (barre, gestionnaire des tâches, recherche, photos), l'application Oxyde et l'installeur s'y alignent, et un écart se corrige dans le module, pas dans la charte. Ce document ne dit que ce qui est propre à Oxyde. L'écran est **majoritairement noir et blanc** : la couleur ne sert qu'à dire un état
(succès, alerte, erreur, information), à distinguer des séries dans un graphique, et à teinter légèrement les **icônes** et quelques autres
éléments clés listés en COL-1 (les symboles du clic droit de Fichiers, par exemple). Cette liste est fermée : ce qui n'y figure pas reste noir, blanc ou gris.

| Fichier | Rôle |
|---|---|
| `common/src/design.rs` | **source unique** : jetons de couleur (`design::tok`), rôles nommés, échelle typographique, espacements, rayons, hauteurs, icônes, `theme_window` |
| `common/src/style.rs` | palette `pal()` (7 champs, compatibilité) construite sur les jetons, `card()`, `on_accent()`, thème, polices |

Un seul style : Fluent (clair ou sombre). **Un module ne définit jamais sa propre taille, couleur, police, rayon ou icône.**

## 1. Principes

- **PRI-1 Sobriété.** Pas d'ornement, pas d'animation décorative, pas de dégradé : une couleur porte un sens (un état, une série, ou le repère d'une icône : COL-1). Le logo reste monochrome.
- **PRI-2 Aucun texte inutile.** Pas de titre répété, pas de mention technique, pas de mode d'emploi. Une aide tient sur une ligne.
- **PRI-3 Cohérence.** Même action = même libellé, même icône, même poids de bouton. Même objet = même nom partout (un module a le même nom dans le menu, sa page et l'installeur).
- **PRI-4 Français.** Phrases courtes, vouvoiement, aucun mot anglais visible si un mot français existe.
- **PRI-5 Natif d'abord.** Ce que Windows fait bien reste à Windows : titre et boutons de fenêtre (DWM, `design::theme_window`), icônes de fichiers (shell), menus système.
- **PRI-6 Jetons d'abord.** Aucun `rgb(...)`, aucune taille, aucun rayon, aucune police écrits dans un module (hors tests) : on appelle `design::*`. Valeur nouvelle = rôle nouveau dans `design.rs`, dans les deux thèmes.
- **PRI-7 Nom affiché** : « Oxyde ».

## 2. Fondations

### 2.1 Couleurs et thème

Valeurs : `design::tok::LIGHT` et `DARK` (reprises de `tokens.css`). Plus aucune couleur d'accentuation système (`style::system_accent()` n'est plus lu par Fluent).

| Rôle | Fonction `design::*` | Clair / sombre | Usage | Interdit |
|---|---|---|---|---|
| Anthracite | `anthracite()` | `#2B2F36` / `#E6E8EB` | bouton primaire, **sélection**, élément actif, interrupteur allumé | texte courant |
| Survol anthracite | `anthracite_2()`, `accent_hover()` | `#3A3F47` / `#C3C8CE` | survol, appui du primaire | autre chose |
| Sur anthracite | `sur_anthracite()`, `style::on_accent()` | `#FFFFFF` / `#1E2228` | texte et glyphes sur anthracite | — |
| Orange | `orange()`, `focus_halo()` | `#F18F07` (fixe) | focus clavier, progression | sélection, état, survol, filet |
| Texte | `texte()`, `texte_2()` | `#2B2F36`, `#555B63` / `#E6E8EB`, `#C3C8CE` | texte courant, valeur secondaire | — |
| Atone | `atone()` | `#666D74` / `#9AA1A9` | numéros, en-têtes de colonnes, aides | texte long |
| Discret | `discret()` | `#9AA1A9` / `#7A828B` | bordure au survol, icône d'état vide, pastille d'un interrupteur éteint | **texte** |
| Fonds | `fond()`, `fond_2()`, `fond_3()` | `#FFF` `#F7F8FA` `#F2F4F7` / `#1E2228` `#252A31` `#2C323A` | page et menu ; général ; survol | — |
| Bordure | `bord()`, `divider()` | `#E4E7EC` / `#363C45` | toute bordure de 1 px, fond d'une pastille neutre | — |
| Barre | `barre()`, `sur_barre()` | `#2B2F36` / `#252A31` ; texte `#FFF` / `#E6E8EB` ; survol = blanc à 8 % (`mix(barre(), sur_barre(), 0.08)`) | barre d'application, **toujours sombre** | — |
| Succès | `succes()` / `succes_doux()` | `#1A7741` sur `#E8F5EE` / `#5CC98A` sur `#163024` | avantage, réussi, prêt, activé | sélection, décor |
| Alerte | `alerte()` / `alerte_doux()` | `#8F6400` sur `#FFF6D6` / `#F2CB4E` sur `#372E0A` | avertissement, partiel, en attente, à vérifier : **ambre jaune**, distinct de l'orange du focus | sélection, décor |
| Erreur | `erreur()` / `erreur_doux()` | `#C0392B` sur `#FBECEA` / `#F08A7E` sur `#3A1F1C` | inconvénient, échec, retard, suppression | sélection, décor |
| Info | `info()` / `info_doux()` | `#1C6D9E` sur `#EAF2F8` / `#6DB3E0` sur `#16293A` | information à connaître (pas un lien, pas un accent) | sélection, décor |
| Série de graphique | `chart_series(i)` | 0 texte `#2B2F36`, 1 `#2F6DB5`, 2 `#1F8A70`, 3 `#7B5EA7`, 4 `#B7791F` / 0 `#E6E8EB`, 1 `#6DA8E8`, 2 `#4FC3A1`, 3 `#B39DDB`, 4 `#E0A84A` | séries d'un graphique | tout hors graphique |
| Voile | `voile()`, `voile_alpha()` | `#1E2228` à 45 % / `#000000` à 60 % | derrière une fenêtre modale | — |
| Ombre | `shadow_color()`, `shadow_alpha()`, `SHADOW_Y`, `SHADOW_BLUR` | 0 12 32, 18 % / 55 % | ce qui flotte seulement | carte, tableau, barre |

Dérivés de compatibilité (`pal()` : `bg`, `line`, `hover`, `active`, `accent`, `text`, `dim`) : `bg` = `fond_2` en clair, `fond` en sombre ;
`line` = `bord` ; `hover` = `fond_3` ; `active` = `bord` ; `accent` = `anthracite` ; `text` = `texte` ; `dim` = `atone`. Anciennes fonctions :
`side()` = `fond` ; `divider()` = `bord` ; `row_hover()` = `fond_3` ; `selected()` = `bord` (fond d'un élément actif, texte plein ; NAV-2 : moyenne de `fond_3` et `bord`) ;
`track_off()` = `fond_3` ; `button()` = fond carte.

**Mélanges (MIX-1)** : un mélange de couleurs (`lerp`, `mix`) emploie un jeton `MIX_*` de `design.rs`, jamais un pourcentage en littéral (test `no_literal_mixes`) : `MIX_GRID` 0,55 (grille), `MIX_AREA` 0,12 (aire sous une courbe), `MIX_OFF` 0,5 (désactivé), `MIX_HOVER` 0,05 et `MIX_HEAT_HOVER` 0,04 (survol d'une cellule), `MIX_HALO` 0,25 (halo du focus), `MIX_SELECTED` 0,5 (élément actif).

- **COU-1** Aucune couleur en dur dans un module : `design::*`, `style::pal()`, `style::card()`, ou `design::blend`. `design.rs` est le seul fichier qui en contient.
- **COU-2 Hiérarchie des fonds, adaptée.** Fenêtre = `fond_2` en clair (cartes en `fond`, blanc) ; en sombre, fenêtre = `fond` et **cartes un cran au-dessus** (`card()` = `fond_2`) pour garder la hiérarchie. Menu latéral : `side()` (= `fond`) + bordure droite `bord()`. Une surface posée sur une carte s'éclaire en `fond_3`.
- **COU-3** Un rôle = une fonction, même si deux valeurs sont égales.
- **COU-4 Sélection = anthracite**, jamais orange : fond `anthracite()` + texte `sur_anthracite()` (segment, jour choisi, élément fort) ; élément actif d'une navigation : fond `selected()` + texte plein.
- **COU-5 Orange = focus clavier, progression.** Rien d'autre : ni état, ni sélection, ni filet, ni décor. Un état qui presse est en `alerte()`. **L'orange (`#F18F07`, teinte 35°) et l'alerte (ambre jaune `#8F6400` / `#F2CB4E`, teinte 45°) restent deux couleurs distinctes** : l'orange est un contour ou une barre qui avance, jamais un texte ni un fond ; l'alerte est un texte, une icône ou un fond doux, jamais un contour de focus.
- **COU-10 Couleurs sémantiques.** Quatre seulement : succès (vert, avantage), erreur (rouge, inconvénient), alerte (orange ambré, avertissement), info (bleu). Chacune a une couleur forte (texte, icône, trait) et un fond doux (`*_doux()`), dans les deux thèmes. Elles disent un état, **jamais** la sélection, la marque, le survol ni la décoration. Toujours doublées d'un mot ou d'une icône (daltonisme). Le reste de l'interface reste noir, blanc et gris.
- **COU-11 Graphiques.** Série principale = couleur du texte (anthracite en clair, gris clair en sombre) ; séries 2 à 5 = `chart_series(1..4)` (bleu, teal, violet, ambre), sobres, distinguables par la luminance autant que par la teinte, lisibles sur `fond` et `card()` clair et sombre. Au-delà de 5 séries : regrouper (« Autres » en `discret()`). Succès, erreur, alerte restent réservés à leur sens : un graphique de bon / mauvais emploie `succes()` / `erreur()`, pas la palette de séries. Quadrillage `bord()`, axes `atone()`, légende obligatoire, valeur lisible en texte.
- **COU-6** Sens fixe des états : succès = prêt, réussi, activé ; alerte = partiel, en attente, à vérifier ; erreur = échec, retard, suppression ; info = état normal à connaître. Jamais une couleur d'état seule : elle s'accompagne d'une icône ou d'un mot.
- **COU-7 Contraste** d'au moins 4,5:1 pour tout texte, dans les deux thèmes (les valeurs de `tok` ont été contrôlées). `discret()`, `bord()` et l'orange ne sont pas du texte.
- **COU-8** Tout écran est vérifié en clair ET en sombre.
- **COU-9 Thème** : Système, Clair ou Sombre, choisi **une seule fois** dans l'application Oxyde (voir « Thème d'affichage »). La barre de titre suit le thème ; seule la barre des tâches d'Oxyde reste sombre.

### 2.2 Typographie

Police : **Manrope** (licence OFL), **embarquée** dans les exécutables (`common/assets/fonts/`, Regular et Bold) et chargée
en privé dans le processus (`AddFontMemResourceEx`) : rien n'est installé. Une seule face pour toutes les tailles (`design::Type::face()`) ; la graisse 600
demandée est servie par la Bold de Manrope (aucun gras synthétique). Repli : Segoe UI Variable puis Segoe UI si le chargement échoue.
Chasse fixe : Cascadia Mono (repli Consolas), seulement pour l'aperçu d'un fichier texte (Coup d'œil). Graisses **400 et 600 uniquement** (Regular et Semibold) :
jamais 700 ni 500. Les chiffres sont proportionnels : **aligner les colonnes de chiffres à droite**. Rampe officielle de Windows 11 :

| Cran | Taille / graisse | Rôle |
|---|---|---|
| `CAPTION` | 12 / 400 | aide, note, valeur secondaire |
| `CAPTION_STRONG` | 12 / 600 | pastille, libellé de champ, petit bouton |
| `COLUMN_HEAD` | 12 / 400 + `atone()` (`texte()` si colonne triée), sans capitales | **en-têtes de colonnes seulement**, dans tous les tableaux (Fichiers, gestionnaire des tâches) ; jamais 600 |
| `FILE_TEXT` | 12 / 400 | **listes de fichiers et volet de navigation** (noms, dates, types, tailles, état), mesuré sur l'Explorateur natif : 12 px ; fil d'Ariane et barre de commandes en `BODY` 13 |
| `BODY` | 13 / 400 | texte courant, cellule, champ |
| `BODY_STRONG` | 13 / 600 | rare : nom d'un élément par défaut dans un menu ; jamais un libellé ni un bouton |
| `SECTION` | 13 / 400 | titre de section et de carte (le gras est réservé aux titres de page et de boîte de dialogue) |
| `APPNAME` | 12 / 600 | nom de l'application dans la barre |
| `BODY_LARGE` | 14 / 400 | introduction |
| `HEADING` | 14 / 600 | titre d'un état vide ou d'une popup |
| `SUBTITLE` (= `TITLE`) | 16 / 600 | titre de fiche, titre de fenêtre d'outil |
| `DISPLAY` (= `TITLE_LARGE`) | 20 / 600 | grand chiffre ; `TITLE_LARGE` est réservé (trop épais pour un titre de page à côté de Fichiers) |
| `DISPLAY_XL` | 68 / 600 | chiffre héros (rare) |

- **TYP-9 Listes de fichiers** (mesuré contre l'Explorateur natif, `tools/extraire-icone-native.ps1` pour les icônes) : lignes de 28, texte 12/400, **aucun filet entre les lignes**, dates et types à gauche et tailles à droite, dates au format court de l'utilisateur (`24/04/2026 13:30`), type = nom donné par Windows à l'extension (`Fichier système`). Volet de navigation : lignes de 32, texte 12/400, **pas de titres de section** (un filet de 1 px entre les groupes), « Favoris » est une entrée à part entière.
- **TYP-10 Listes et formulaires.** Tout ce qui est une **liste** (fichiers, processus, services, journal d'installation, raccourcis clavier, volet de navigation, menu latéral) est en `FILE_TEXT` 12/400, lignes de 28 (32 pour une navigation), sans filet. Tout ce qui est un **formulaire** (pages de réglages, cartes de modules, boîtes de dialogue) est en `BODY` **13/400**, aide `CAPTION` 12, lignes de 48 à 60 ; la graisse 600 est réservée aux **titres** (page, section, carte) : un libellé, un bouton ou une ligne de menu n'est **jamais** en gras (Réglages de Windows 11 : corps 400, seuls les titres sont semi-gras). Une liste dans une page de formulaire (carte « Raccourcis ajoutés par Oxyde », limitée aux raccourcis que Oxyde ajoute à Windows) est une carte-liste : `widgets::list_card`.
- **TYP-1** Aucune autre taille que celles de la rampe : 12 (`CAPTION`, `FILE_TEXT`, `APPNAME`), 13 (`BODY`, `BODY_STRONG`, `SECTION`), 14 (`HEADING`, `BODY_LARGE`), 16 (`TITLE`, `SUBTITLE`), 20 (`TITLE_LARGE`, `DISPLAY`), 68 (`DISPLAY_XL`). Rampe **rebasée sur Fichiers** : texte courant 12–13 en 400, titres en 600 mais jamais au-delà de 20 (test `type_scale_matches_charter`).
- **TYP-11 Gras limité et texte net.** Le 600 n'existe que pour : titre de page ou de fenêtre (`TITLE`, `SUBTITLE`, `HEADING`), nom d'application (`APPNAME`), pastille et petit bouton (`CAPTION_STRONG`), grand chiffre. Jamais pour un titre de carte, un libellé, un bouton normal, un pourcentage ou une valeur. Tout texte GDI est créé en qualité ClearType (5) : un texte en niveaux de gris ou non lissé est interdit (test `text_is_always_cleartype`), sauf sur fond transparent (popup à alpha) ou dessiné dans l'image d'une capture.
- **TYP-2** Graisses : 400 et 600 seulement, jamais 500 ni 700 ; l'emploi du 600 est réglé par TYP-11.
- **TYP-4** Pas de capitales ni d'espacement de lettres : Windows 11 écrit tout en casse de phrase, en-têtes de colonnes compris.
- **TYP-6 Hiérarchie** : titre de page (`TITLE` ou 600 du fil) → titre de section `SECTION` à la couleur du texte (intitulé d'un groupe de cartes de la page d'accueil, « Modules » / « Sur demande » : `BODY_LARGE` 14/400, la graisse 600 y serait trop lourde) → texte `BODY` → aide `CAPTION`. Le gras fait la hiérarchie, pas les capitales.
- **TYP-8** Texte long : ellipse sur une ligne pour un nom ; retour à la ligne pour une valeur ou un contenu.

### 2.3 Espacements

- **ESP-1** Échelle fermée en px : **2 · 4 · 6 · 8 · 10 · 12 · 14 · 16 · 20 · 24 · 28** (`ESP_2` … `ESP_28`). Anciens noms conservés comme alias : `SP_1`=4, `SP_2`=8, `SP_3`=12, `SP_4`=16, `SP_5`=24, `SP_6`=28 (était 32). Usages : 6 entre icône et libellé ; 8 entre boutons, cartes, tuiles ; 12 entre blocs ; 16 marge intérieure d'une carte ; 20 marges de page ; 24 intérieur d'une fenêtre.
- **ESP-3** 8 entre un titre de section et son contenu ; 12 entre deux blocs ; 24 entre deux sections.
- **PAN-3 Carte** : rayon 8 (`R_CARD`), bordure 1 px `bord()`, fond `card()`, marge intérieure 16 (10/12 pour une carte cliquable), **aucune ombre**.

### 2.4 Rayons, bordures, ombres

- **FOR-1** Bordure standard 1 px `bord()` ; au survol d'un contrôle encadré `discret()`.
- **FOR-4** Rayons permis : `R_CONTROL` **6** (boutons, champs : un peu plus arrondi que les 4 de Windows 11, voulu) ; `R_CARD` 8 (cartes, panneaux) ; `R_WINDOW` 8 (fenêtres flottantes : carte de recherche, volets) ; `R_ITEM` 6 (élément de liste ou de menu) ; `R_TRACK` 2 (piste de progression) ; `R_PILL` 999 (pastille, interrupteur, fil d'Ariane, champ de recherche). Rectangle sans rayon seulement en style Terminal / Win98 et pour les boutons de fenêtre.
- **OMB-1** Pas d'ombre sur une carte, un tableau, une barre ou une page. **OMB-2** Ombre forte (`shadow_*`) pour ce qui flotte : menu, volet, infobulle, fenêtre sans cadre.

### 2.5 Hauteurs, mouvement

- **HAU-1** Métriques de Windows 11 : `H_APPBAR` / `H_COMMANDBAR` 48 (barre d'application, rangée du haut de Fichiers) ; bouton de fenêtre 46 × 48 dans Fichiers (`W_WINDOW_BTN` × `H_WINDOW_BTN`), 46 × 40 dans les autres fenêtres (`frame`, FRM-2) ; `H_CONTROL` / `H_BUTTON` / `H_FIELD` / `H_HEADER` 32 ; `H_ROW` 40 (ligne de liste) ; `H_CONTROL_S` / `H_ROW_S` 28 (petit contrôle, ligne serrée) ; `H_PILL` 20 (pastille) ; `W_SIDEBAR` 216 (`W_SIDEBAR_APP` 232 pour l'application Oxyde : « Gestionnaire des tâches » en 14/600 doit tenir sans « … ») ; interrupteur `SWITCH_W` × `SWITCH_H` 40 × 20.
- **HAU-2 Une ligne, une hauteur** : sur une même ligne, tout est à 28 ou tout à 32 (40 pour une ligne de liste). Jamais 26, 30, 34.
- **ANI-1** Survol, appui et changement de couleur : **immédiats**, aucune transition (GDI ne les fait pas ; ne pas les simuler par minuteur). **ANI-3** Aucune animation décorative ; seules animations : progression et chargement d'un indicateur de lecture.

### 2.6 Icônes

- **ICO-1** Un seul jeu : **Segoe Fluent Icons** (repli Segoe MDL2 Assets), dessiné avec `style::icon_face()`, nommé dans `design::icon::*` (`icon::SETTINGS`, jamais `"\u{E713}"`). *Le jeu natif a un trait fin outline ; pas de pile d'images.*
- **ICO-2** Icône manquante : ajouter la constante dans `design::icon`.
- **ICO-3** Tailles : `ICON_S` 16 par défaut (listes, menu latéral, menus) ; `ICON_M` 20 (barre) ; `ICON_L` 24 (en-têtes, état vide plus grand). Couleur de l'icône = celle du texte ; `atone()` pour un chevron ; `discret()` pour un état vide ; jamais d'orange.
- **ICO-4** Une action = une icône partout. Interdits : émojis, caractères typographiques servant d'icône (✕ ▶ ● ▾), icônes d'un autre jeu. Les icônes de fichiers viennent du shell.

### 2.7 États interactifs

- **ETA-1 Focus clavier toujours orange** : contour de 2 px `orange()` (contrôle encadré : bordure orange + halo `focus_halo()`), jamais une couleur d'accentuation.
- **ETA-2** Tout élément cliquable est atteignable au clavier (Tab, flèches, Entrée, Espace).
- **ETA-3** Survol : fond `fond_3()` (`row_hover()`, `button_hover()`) ; dans la barre, blanc à 8 % ; bouton Fermer de fenêtre : `erreur()`. Jamais orange. Pas de soulignement.
- **ETA-4** Désactivé : couleurs mélangées à moitié avec le fond (`blend`) + curseur interdit.

## 3. Composants natifs

- **Bouton** (32 px `H_BUTTON`, 13/400 `BODY`, rayon `R_CONTROL` 6, bordure 1 px) : **primaire** = fond `anthracite()`, texte `sur_anthracite()`, survol `anthracite_2()` (un seul par zone) ; **secondaire** (défaut) = fond `card()`, bordure `bord()`, texte `texte()`, survol `fond_3()` ; **discret** = sans fond ni bordure, survol `fond_3()` ; **danger** = comme le secondaire, texte `erreur()` (jamais de rouge plein) ; **petit** = 28 px, 12/600. Libellé : verbe à l'infinitif, majuscule initiale, sans point.
- **Champ** (32 px, rayon 6, 13/400) : fond `card()`, bordure `bord()` ; survol bordure `discret()` ; **focus** bordure `orange()` + halo `focus_halo()` ; erreur : bordure `erreur()`. Libellé au-dessus (`CAPTION_STRONG`). Champ de recherche en pilule (`R_PILL`) avec loupe `atone()`.
- **Interrupteur** (`SWITCH_W` × `SWITCH_H` = 40 × 20, pilule) : **allumé** = piste `anthracite()`, pastille `sur_anthracite()` ; **éteint** = piste `fond_3()` + bordure 1 px `bord()`, pastille `discret()` (`switch_off_thumb()`) ; focus orange ; désactivé : mêmes couleurs diluées à moitié.
- **Pastille** (20 px `H_PILL`, 12/600, pilule) : neutre = fond `bord()` + texte `texte_2()` ; d'état = texte `succes()` / `alerte()` / `erreur()` / `info()` sur son `*_doux()`. Ni bordure ni icône.
- **Menu contextuel / déroulant** : carte arrondie (`R_CONTROL` 6 pour le cadre d'une liste de champ, `R_CARD` 8 pour un menu), bordure `bord()`, fond `card()`, **ombre forte** ; éléments de 32 px, rayon `R_ITEM` 6, icône `icon::*` de 16 px à gauche (`atone()`), libellé `BODY` 13/400, survol `fond_3()` ; séparateur 1 px `bord()` ; action dangereuse en `erreur()`.
- **Menu latéral** : `W_SIDEBAR` 216 (232 dans l'application Oxyde, `W_SIDEBAR_APP`), fond `side()`, bordure droite 1 px `bord()` ; lignes de 32 px (`NAV_H`), rayon 6, 2 px entre elles, icône 16 + libellé `FILE_TEXT` 12/400 (comme le volet de Fichiers), intitulé « Modules » en `CAPTION` `atone()` ; survol et actif : fond `fond_3()` / `selected()` + texte plein ; pastille de compte à droite (20 px, fond `fond_3()`, 12/600, masquée à zéro) ; **« Réglages » épinglé en bas**.
- **Fil d'Ariane** en pilule : 32 px, bordure `bord()`, fond `card()`, rayon `R_PILL`, séparateur `discret()`, dernière étape en 400 (couleur `texte()`, les autres `texte_2()`).
- **Barre de titre** : il n'y en a plus (FRM-1 à FRM-3, §3.1) ; la rangée du haut a le fond de la fenêtre (`titre()`) et suit le thème. `barre()` / `sur_barre()` (toujours sombre) ne servent qu'à la barre des tâches d'Oxyde (module Barre).
- **Cartes** : voir PAN-3. Marge de 16 entre cartes et bord.
- **Tableau** : cadre = carte (bordure `bord()`, rayon 8, sans ombre) ; en-têtes de 32 px, fond `fond_2()`, `COLUMN_HEAD` sans capitales ; lignes 28 (TYP-9, comme Fichiers ; 40 seulement pour une liste de réglages), sans filet entre elles, survol `fond_3()` ; une valeur chiffrée en chiffres alignés ; **sélection = `anthracite()`**.
- **Progression** : piste de 6 px (`R_TRACK` 2) `bord()`, avancement `orange()` (seul usage de l'orange hors focus).
- **État vide** : icône `discret()` 24 à 36 px, titre `HEADING` (ou `SECTION` compact), phrase `CAPTION` ; jamais une simple ligne de texte.
- **Titre de fenêtre** : `design::theme_window(hwnd)` à la création (et à chaque changement de thème) : coins arrondis, mode sombre immersif **selon le thème**, `DWMWA_CAPTION_COLOR` = `titre()`, `DWMWA_TEXT_COLOR` = `sur_titre()`, bordure = `divider()`, pas de Mica.

### 3.1 Cadre de fenêtre (FRM) : pas de barre de titre Windows, pas d'icône

- **FRM-1 Pas d'icône en haut à gauche.** Aucune fenêtre (Oxyde, installeur, gestionnaire des tâches, Photos, Fichiers) n'affiche l'icône de l'application ni la barre de titre de Windows : la zone cliente remonte jusqu'au bord haut et **les informations de l'application montent dans la rangée du haut** (nom ou titre de page à gauche, recherche et actions ensuite, `H_CAPTION` 40). L'icône reste celle de l'exécutable (barre des tâches, Alt+Tab) : **FRM-9** chaque fenêtre de premier niveau la pose en grande ET en petite taille, à l'échelle de son écran (`oxyde_common::win::set_window_icons`). La petite sert à l'aperçu de la barre des tâches : sans elle, l'aperçu n'affiche aucune icône. **Netteté** : l'icône de la zone de notification (et des icônes masquées) a la taille que le shell dessine à l'échelle de l'écran (`win::tray_icon` : 16, 20, 24 px…), jamais 16 px fixes que Windows agrandirait en les floutant.
- **FRM-2 Boutons de fenêtre.** Réduire, agrandir/restaurer, fermer sont dessinés par l'application (46 × 40, glyphes Segoe Fluent 10 px, survol `row_hover()`, Fermer rouge `erreur()`) mais **gérés par Windows** (`WM_NCHITTEST` → `HTMINBUTTON`/`HTMAXBUTTON`/`HTCLOSE`) : tout est dans `oxyde_common::frame` (`extend`, `nc_calc`, `nc_hit`, `on_mouse`, `paint_buttons`, `buttons_w`). Un module n'écrit jamais sa propre barre de titre ; rien d'interactif dans les `buttons_w` du bord droit.
- **FRM-3 Déplacement.** Le reste de la rangée du haut déplace la fenêtre (`HTCAPTION`), le bord haut la redimensionne.
- **FRM-4 Boîte de message.** `MessageBoxW` est interdit (il ignore thème, police et coins) : `oxyde_common::dialog::{alert, confirm, message}` (carte `R_WINDOW`, bouton par défaut en anthracite, Échap = dernier bouton). Vérifié par le test `no_system_message_box`.
- **FRM-5 Commandes d'un fichier au clic droit, pas en barre.** Fichiers n'a plus de barre « couper, copier, coller… » : ces actions sont dans le menu contextuel, classé par catégorie (ouvrir / modifier / organiser / affichage / partager / outils / système), le plus important en haut, une icône à gauche de chaque action (`cmenu::RULES`).
- **FRM-6 Gestionnaire des tâches.** Volet de navigation **déplié par défaut** (icône + nom de l'onglet) ; la page CPU affiche **soit** la courbe globale **soit** la grille des cœurs logiques (le bouton bascule), jamais les deux.
- **FRM-8 Les réglages d'un module sont dans l'application Oxyde, jamais dans le module.** Ni page « Paramètres », ni case à cocher de réglage dans son menu de zone de notification : le gestionnaire des tâches (quitter à la fermeture, démarrage avec Windows, alertes de saturation, température du GPU, cœurs logiques) se règle dans la page du module de l'application Oxyde (`src/pages.rs`), qui écrit les mêmes fichiers.
- **FRM-7 Fil d'Ariane.** Le premier élément d'un chemin est le nom que Windows donne au lecteur (« Disque local (C:) »), pas `C:`.

### 3.3 Gabarits : les tailles de mise en page sont des jetons nommés (GAB)

- **GAB-1 Jamais de littéral.** Une taille de mise en page s'écrit avec un gabarit nommé `G<n>` (`design::gab`, *n* pixels logiques) : `sc(G12)`, `g.sp(G8)`, `px(G320 as f64)`, jamais `sc(12)`. Les tailles de la barre, de ses volets, du gestionnaire des tâches, de Photos et de Fichiers sont ces gabarits, et seulement eux. Deux tests (`src/charte.rs`) : `no_literal_sizes` refuse tout nombre dans un `sc(…)`, `g.sp(…)`, `px(…)` ; `every_gabarit_is_in_the_charter` exige que chaque `G<n>` figure dans la liste ci-dessous. Valeur nouvelle : on l'ajoute ici **et** dans `design::gab`, après avoir vérifié qu'aucun gabarit existant ne convient.
- **Espacements et petits éléments** : `G1`, `G2`, `G3`, `G4`, `G5`, `G6`, `G8`, `G10`, `G12`, `G14`, `G16`, `G18`, `G20`, `G22`, `G24`, `G28` (les `ESP_*` / `SP_*` nomment les principaux ; `G1` est un filet, `G2`–`G3` un indicateur ou un halo).
- **Hauteurs** : `G30`, `G32`, `G36`, `G40`, `G42`, `G44`, `G46`, `G48`, `G52`, `G56`, `G60`, `G64`, `G68`, `G72`, `G76`, `G80`, `G84`, `G90`, `G100`, `G104`, `G110` (par ex. `G32` contrôle et ligne de navigation, `G40` rangée du haut et ligne de liste, `G48` barre de commandes, `G72` carte de réglage, `G76` élément de la liste des performances).
- **Largeurs et tailles de volets, graphiques, fenêtres** : `G140`, `G150`, `G160`, `G170`, `G180`, `G190`, `G200`, `G230`, `G268`, `G320`, `G360`, `G380`, `G400`, `G420`, `G430`, `G440`, `G520`, `G600`, `G640`, `G660`, `G760`, `G820`, `G900`, `G1000`, `G1040`, `G1100` (par ex. `G268` liste des performances, `G900` largeur maximale d'une page de réglages).
- **GAB-2** Un nouveau composant réutilise un gabarit existant ; s'il lui en faut un autre, c'est qu'il faut d'abord changer la charte, pour tous les modules à la fois.

### 3.4 Navigation : sélection et survol (NAV)

- **NAV-1 Une seule ligne de navigation pour tous les modules** (Oxyde, gestionnaire des tâches, volet de Fichiers) : **32 px** (`H_CONTROL`) de hauteur, 2 px entre lignes, rayon `R_CONTROL`, icône 16 + libellé `FILE_TEXT` 12/400. Le gestionnaire des tâches avait des lignes de 40 : écart corrigé.
- **NAV-2 Sélection discrète.** Élément actif : fond `selected()` (entre `fond_3` et `bord`, jamais plus sombre que `bord`), texte plein, **aucun filet** ni autre marque (Oxyde, gestionnaire des tâches et Fichiers sont identiques). Survol : `row_hover()`. L'élément actif se distingue du survol par un fond un cran plus marqué et le texte plein, jamais par une hauteur différente.

### 3.4 bis Menu contextuel, graphiques, lignes de réglage (MEN, GRA, LIG)

- **MEN-1 Un seul menu clic droit** (`common/src/cmenu.rs`) pour le bureau, Fichiers et le gestionnaire des tâches : carte arrondie `R_CARD`, lignes `H_CONTROL`, une icône par action, catégories séparées par un filet. Les actions de fichier courantes (couper, copier, coller, renommer, partager, supprimer) forment une **rangée d'icônes** en tête.
- **MEN-2 Rien en double entre le clic droit et les boutons.** Ce que le menu contextuel propose (fin de tâche, démarrer, activer, supprimer, monter / descendre…) n'a pas de bouton dans la bande du haut ; un bouton n'existe que pour ce que le clic droit ne peut pas offrir (ex. « Exécuter une nouvelle tâche »). Même règle pour les boutons « ⋯ » : pas de bouton « ⋯ » qui répète le menu du dossier. Dans la bande du haut, toute la zone libre déplace la fenêtre (seuls volet, recherche et boutons répondent au clic).
- **MEN-5 Entrées retirées** : pivoter, analyser avec Defender, restaurer les versions, inclure dans la bibliothèque, grouper, organiser les icônes, trier, éléments masqués ; « Nouveau » se limite aux types utiles. Un seul « Ajouter aux favoris » ; les actions de VLC rejoignent celles des autres applications.
- **MEN-3 Icônes nettes** : les bitmaps du shell sont rééchantillonnés (bilinéaire 4×4) à la taille de l'icône, jamais agrandis au plus proche voisin. Même règle pour la zone de notification de la barre.
- **MEN-4 Survol des icônes système** (Wi-Fi, son, batterie) : pastille centrée sur le groupe, rayon `CELL_R` = 6.
- **GRA-1 Courbes anti-crénelées** (GDI+, jointures rondes). Au survol d'un graphique : un point sur chaque courbe à la seconde visée et une bulle « valeur unité · il y a N s ».
- **GRA-2 « Ce qui ralentit »** : une carte par remarque, icône d'état, titre `HEADING`, détail en `atone()`.
- **LIG-1 Débloat** : chaque groupe a un interrupteur et deux boutons, « Informations » (gain, liste de ce qui change) et « Attention » (effets de bord), qui ouvrent une boîte de lecture seule à un bouton « Fermer ».
- **LIG-2 Tri par dossier** (Fichiers) : le tri par défaut est alphabétique ; un tri personnalisé n'est retenu que pour le dossier où il a été choisi.

### 3.5 Vérification continue (VER)

- **VER-1** Après **chaque** ajout ou modification, même ciblée : `tools/verifier-charte.ps1` (tests de charte + compilation sans avertissement). Un écart se corrige avant de continuer. Consigné dans `CLAUDE.md`.
- **VER-2 Un seul style.** Il n'existe qu'un style (Fluent, clair ou sombre, sans accent système) : ni style alternatif, ni couleur personnalisée.

### 3.6 Tests de charte

`src/charte.rs` : `no_system_message_box` (FRM-4), `type_scale_matches_charter` (TYP-1, TYP-2, FOR-4), `text_is_always_cleartype` (TYP-11), `text_contrast_is_at_least_4_5` (COU-7 : rapport de contraste calculé sur les jetons), `colour_tokens_match_the_charter` (chaque couleur de `design.rs` figure dans ce document), `no_hardcoded_colours` (COU-1), `no_literal_mixes` (MIX-1), `no_literal_sizes`, `every_gabarit_is_in_the_charter` (GAB-1), `icons_stay_sharp` (MEN-3), `icons_keep_their_tint` (COL-1 à COL-4), `windows_carry_both_icons` (FRM-9), `no_source_file_is_longer_than_800_lines` (800 lignes par fichier, trois exceptions plafonnées), `shared_helpers_are_used` (helpers de `common`). Toute nouvelle règle vérifiable par recherche dans les sources y gagne un test.

## 4. Application Oxyde : navigation

- **NAV-1** Le menu latéral de l'application Oxyde : **Accueil** (ou Modules), puis **un menu par module** : un lien par module, icône + nom, **ordre alphabétique**, pastille d'état « Activé » à droite ; **« Réglages »** épinglé en bas (thème, retour à Windows, suppression).
- **NAV-2 Les réglages d'un module se trouvent dans la page de ce module.** Jamais une icône engrenage, jamais une fenêtre de réglages séparée : un module n'a pas de programme « paramètres » à part. Le thème est le seul réglage central (voir plus bas).
- **NAV-3** Une page = un fil d'Ariane en pilule (« Accueil / Module »), ses cartes de réglages (`card()`, titre `SECTION`, lignes `H_ROW`), son action principale en bouton primaire.
- **NAV-4** Un module avec sa propre fenêtre (explorateur, gestionnaire des tâches, photos, capture) suit les mêmes jetons ; ses options vivent dans la page du module dans l'application Oxyde, ou dans un panneau de sa fenêtre s'il n'a pas de page.

## 5. Nouveau module : liste de contrôle

- [ ] Couleurs uniquement via `design::*` (rôles nommés), `pal()` ou `card()` ; thème relu à `style::msg()` ; cadre de fenêtre par `design::theme_window`.
- [ ] Polices uniquement via `design::Type::face()` ; tailles et graisses uniquement celles de l'échelle (12, 13, 14, 16, 20, 68 ; 400 et 600).
- [ ] Espacements `ESP_*` / `SP_*`, rayons `R_*`, hauteurs `H_*` ; une ligne = une hauteur (28, 32 ou 40).
- [ ] Sélection et primaire en anthracite ; orange seulement pour le focus clavier et la progression.
- [ ] Icônes uniquement `design::icon::*` ; si l'icône manque, l'ajouter à `design.rs`.
- [ ] Réglages du module dans sa page, pas d'engrenage ni de fenêtre à part ; entrée dans le menu latéral (ordre alphabétique).
- [ ] Aucune ombre hors éléments flottants ; aucun dégradé ; aucune capitale.
- [ ] Capture claire ET sombre : `tools/capture-arriere-plan.ps1` (hors écran, sans prendre le focus).

## Thème d'affichage (réglage central)

Le thème (Système, Clair, Sombre) se choisit **une seule fois**, dans l'application Oxyde (page Options, section Apparence). Il est
écrit dans `%ProgramData%\Oxyde\theme.txt` (`system`, `light` ou `dark`) et diffusé par `style::msg()` : tous les programmes
Oxyde le suivent (ils relisent aussi le fichier au plus une fois par seconde). Priorité, dans `style.rs` : variable
`OXYDE_THEME` (ce processus seulement) > `theme.txt` > réglage de Windows. API : `style::theme_mode()` / `style::set_theme_mode()`.
Aucun programme n'a de réglage de thème propre ; la barre ouvre les réglages d'Oxyde avec `Oxyde.exe --page options`
(`%ProgramFiles%\Oxyde\Oxyde.exe`).

## Logo

Un anneau fendu en diagonale, **strictement monochrome** : symbole anthracite `#2B2F36` sur fond clair (`assets/brand/oxyde.png`), blanc
`#FFFFFF` / `#E6E8EB` sur fond sombre (`oxyde-blanc.png`). L'icône de l'application (`app.ico`) est le symbole blanc sur plaque
anthracite arrondie (seule forme lisible sur tous les fonds) ; `oxyde-plaque.png` quand un carré s'impose. Aucune couleur de marque :
l'interface reste majoritairement noir et blanc (seules les icônes, COL-1, et les états portent une teinte). Régénérer : `python assets/brand/generer-logo.py` puis `python assets/brand/generer-ico.py`, et copier
`app.ico` dans la racine et chaque `plugins/*/` (chaque crate a sa copie, référencée par son `app.rc`).

## Vérifier visuellement (sans invite UAC, sans rien installer)

- `tools/capture-arriere-plan.ps1 -Exe <exe> -Sortie <png> -Theme dark|light` lance le programme hors écran, sans prendre le
  focus, le capture avec `PrintWindow` puis le ferme. Le script pose `__COMPAT_LAYER=RunAsInvoker` : Windows ignore alors
  `requireAdministrator` du manifeste d'`oxyde.exe`, donc **aucune invite UAC** (en production le manifeste exige toujours
  l'administrateur, les installations en ont besoin). Ne jamais lancer `oxyde.exe` autrement pour le regarder.
- Oxyde en mode application (normalement seulement depuis `Program Files`) : `OXYDE_PREVIEW_APP=1`, et
  `OXYDE_PREVIEW_PAGE=modules|options|confirm|confirm-one|confirm-multi|confirm-off|progress|done|done-error`. Les modules sont
  simulés ; rien n'est installé, aucun clic n'agit, `%ProgramData%\Oxyde` n'est pas écrit.
  Exemple : `$env:OXYDE_PREVIEW_APP=1; $env:OXYDE_PREVIEW_PAGE='confirm'; tools\capture-arriere-plan.ps1 -Exe target\fast\oxyde.exe -Sortie $env:TEMP\confirm.png`.
- Une ligne de liste à deux lignes (nom, puis description) fait 56 px (Modules) : exception assumée à la hauteur de ligne de 40.
- Palette Fluent à contrôler sur chaque capture : aucun bleu d'accent système ; sélection et bouton
  primaire en anthracite ; orange seulement sur un focus clavier ou une progression ; rangée du haut au fond de la fenêtre
  (`titre()`), qui suit le thème. Toujours une capture `-Theme dark` ET `-Theme light` (COU-8).

## Icônes colorées et éléments clés (COL)

L'interface reste majoritairement noir et blanc ; **quelques éléments clés, et seulement eux, portent une couleur légère**. La liste est fermée et **protégée** : un audit de la charte, un « passage en monochrome » ou une refonte ne la raccourcit pas (c'est ce qui a fait perdre leurs couleurs aux icônes en 0.9.28 ; test `icons_keep_their_tint`).

- **COL-1 Les éléments clés qui peuvent être colorés** (et rien d'autre) :
  1. **Les icônes d'action des menus contextuels** (clic droit de Fichiers : copier, couper, renommer, supprimer, partager, épingler, actualiser, ouvrir, nouveau dossier, terminal, archive, Git…).
  2. **Les icônes de lieux et de navigation** : volet gauche de Fichiers (dossiers, favoris, bureau, disques, téléchargements, images, musique, vidéos, réseau, cloud, téléphone), navigation du Gestionnaire des tâches, icône d'un état vide.
  3. **Les icônes de fichiers et de dossiers** dessinées par le shell de Windows (PRI-5) : elles restent celles de Windows.
  4. **Les états** (COU-10 : succès, alerte, erreur, info), pastilles et fonds doux compris ; **le focus clavier et la progression** en orange (COU-5).
  5. **Les séries d'un graphique** (COU-11).
  Tout le reste est noir, blanc ou gris : texte, fonds, cartes, bordures, boutons, sélection, barres, logo.
- **COL-2 Teinte décorative d'une icône** (`design::Teinte`, `design::teinte`, `design::glyphe_teinte(glyphe)`) : dossier et favoris jaunes ; bureau, disques, processus, coller, copier, modifier, renommer, ouvrir dans une fenêtre, affichage, administrateur et applications bleus ; téléchargements, performances, ajout, actualiser, lecture, code (Git compris) et nouveau fichier verts ; corbeille, supprimer, épingler et détacher rouges ; images et utilisateurs violets ; vidéos, démarrage, avertissement, couper, verrou, effacer et imprimer orange ; réseau, cloud, historique, services, téléphone, lien, envoyer vers, archive et terminal turquoise ; partager et personnaliser violets. **La table est unique** : une icône a la même couleur dans toutes les applications.
- **COL-3 Règles d'emploi.** Une teinte ne se pose que sur une icône (jamais sur du texte), sur le fond ou la carte, jamais sur un fond coloré. Elle ne dit pas un état : succès, alerte, erreur et info gardent leurs couleurs. La sélection reste anthracite. Une icône désactivée repasse en `discret()`. Les boutons d'action pleins (barre d'outils de Capture, primaire) restent anthracite.
- **COL-4 Nouveau glyphe.** Un glyphe teinté s'ajoute dans `glyphe_teinte` (pas dans le module qui le dessine) ; un module appelle `glyphe_teinte(glyphe).unwrap_or(atone())` pour ses icônes de lieu ou d'action.
