import { constatGroupForTitle, constatLines, fonctionParagraphs } from './fonction';
import type { FollowStatus, PreviousSnapshot } from './types';
import type { Audit, Block, BrandMode, Chapter, CheckItem, CheckState, Config, DocControl, Level, Priority, Reco, RecoTemplate, RichDoc } from './types';

export const uid = () => crypto.randomUUID().replace(/-/g, '').slice(0, 10);

// ---- Texte riche -----------------------------------------------------------
export const emptyDoc = (): RichDoc => ({ type: 'doc', content: [{ type: 'paragraph' }] });

/** Convertit un texte simple en document riche. Les lignes commençant par "- " forment une liste. */
export function docFromText(text: string | undefined | null): RichDoc {
  const lines = String(text ?? '').split(/\r?\n/);
  const content: any[] = [];
  let list: any[] | null = null;
  for (const raw of lines) {
    const line = raw.trim();
    if (line.startsWith('- ')) {
      if (!list) {
        list = [];
        content.push({ type: 'bulletList', content: list });
      }
      list.push({ type: 'listItem', content: [{ type: 'paragraph', content: [{ type: 'text', text: line.slice(2) }] }] });
    } else {
      list = null;
      if (line) content.push({ type: 'paragraph', content: [{ type: 'text', text: line }] });
    }
  }
  if (content.length === 0) content.push({ type: 'paragraph' });
  return { type: 'doc', content };
}

export function docIsEmpty(doc: RichDoc | null | undefined): boolean {
  if (!doc?.content) return true;
  const hasText = (n: any): boolean => (n.type === 'text' && !!n.text?.trim()) || (Array.isArray(n.content) && n.content.some(hasText));
  return !doc.content.some(hasText);
}

// ---- Tableaux prédéfinis ---------------------------------------------------
interface TablePreset {
  id: string;
  label: string;
  headers: string[];
  stateCol: number | null;
}

export const STATES = ['Satisfaisant', 'Acceptable', 'Obsolète'];

/** Systèmes proposés dans les colonnes « Système » des tableaux. */
export const OS_LIST = ['Windows 7', 'Windows 8', 'Windows 10', 'Windows 11', 'Windows Server 2012', 'Windows Server 2016', 'Windows Server 2019', 'Windows Server 2022', 'Windows Server 2025', 'Linux', 'MacOS'];
const OS_STATE: Record<string, string> = {
  // Windows 10 : fin de support en octobre 2025
  'Windows 7': 'Obsolète', 'Windows 8': 'Obsolète', 'Windows 10': 'Obsolète', 'Windows Server 2012': 'Obsolète',
  'Windows Server 2016': 'Acceptable',
  'Windows 11': 'Satisfaisant', 'Windows Server 2019': 'Satisfaisant', 'Windows Server 2022': 'Satisfaisant', 'Windows Server 2025': 'Satisfaisant',
};
/** État proposé pour un système (vide si l'on ne peut pas en juger : Linux, MacOS, valeur libre). */
export const stateForOs = (os: string) => OS_STATE[os] ?? '';
/** Colonne du système d'exploitation : « Système » aujourd'hui ; « OS » et la forme longue dans les audits plus anciens. */
export const isOsHeader = (h: string) => /^(os|syst[èe]me|syst[èe]me d'exploitation)$/i.test(h.trim());

/*
 * Vocabulaire unique des colonnes (18 caractères au plus) : Nom, Adresse IP, Adresse MAC,
 * Système, Constructeur, Modèle, RAM, Site… pour les nouveaux audits. Les audits plus anciens
 * gardent leurs intitulés d'origine (aucun renommage) : ces libellés restent reconnus (isOsHeader,
 * « Marque », « Nom du poste »…).
 */
export const TABLE_PRESETS: TablePreset[] = [
  { id: 'libre', label: 'Tableau libre', headers: ['Colonne 1', 'Colonne 2', 'Colonne 3'], stateCol: null },
  { id: 'contacts', label: 'Contacts', headers: ['Nom', 'Rôle', 'Contact'], stateCol: null },
  { id: 'serveurs', label: 'Serveurs', headers: ['Nom', 'Rôles', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'nas', label: 'NAS', headers: ['Matériel', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'routeurs', label: 'Routeurs et pare-feu', headers: ['Matériel', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'switch', label: 'Switchs', headers: ['Matériel', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'wifi', label: 'Wi-Fi', headers: ['Matériel', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'peripheriques', label: 'Imprimantes', headers: ['Matériel', 'Description', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  { id: 'nonidentifie', label: 'Matériel non identifié', headers: ['Matériel', 'Description', 'Adresse MAC', 'Adresse IP', 'Site'], stateCol: null },
  // colonnes CPU et RAM : nouveaux audits (les tableaux existants gardent les leurs)
  { id: 'postes', label: 'Postes de travail', headers: ['Nom', 'CPU', 'RAM', 'Disque', 'Volume (Go)', 'Système', 'État'], stateCol: 6 },
  { id: 'sauvegardes', label: 'Plan de sauvegarde', headers: ['Source', 'Données', 'Fréquence', 'Rétention', 'Destination'], stateCol: null },
  { id: 'vlans', label: 'Réseaux et VLAN', headers: ['Nom', 'VLAN', 'Adressage', 'Usage'], stateCol: null },
  { id: 'serveurs-physiques', label: 'Serveurs physiques (détaillé)', headers: ['Nom', 'Adresse IP', 'RAM', 'vCPU', 'Volume utilisé', 'Rôles', 'Système', 'Logiciels'], stateCol: null },
  { id: 'serveurs-virtuels', label: 'Serveurs virtuels (détaillé)', headers: ['Nom', 'Adresse IP', 'RAM', 'vCPU', 'Volume utilisé', 'Rôles', 'Système', 'Logiciels'], stateCol: null },
  { id: 'parefeu', label: 'Pare-feu et routage', headers: ['Modèle', 'Site', 'Adresse IP LAN', 'Adresse IP WAN', 'Routage', 'Accès externe', 'Rôles'], stateCol: null },
  { id: 'equipements', label: 'Autres équipements réseau', headers: ['Équipement', 'Nom', 'Site', 'Constructeur', 'Modèle', 'Adresse IP'], stateCol: null },
  { id: 'imprimantes', label: 'Imprimantes (détaillé)', headers: ['Nom', 'Adresse IP', 'Modèle', 'Spécificités'], stateCol: null },
  // plusieurs noms de domaine, chacun avec son registrar, son hébergeur et ce qu'il héberge
  { id: 'domaines', label: 'Noms de domaine et hébergement', headers: ['Nom de domaine', 'Registrar', 'Hébergeur', 'Service hébergé', 'Échéance'], stateCol: null },
  { id: 'licences', label: 'Logiciels et licences', headers: ['Logiciel', 'Version', 'Licences / postes', 'Échéance', 'Remarques'], stateCol: null },
];

export const presetOf = (id: string) => TABLE_PRESETS.find((p) => p.id === id) ?? TABLE_PRESETS[0];

/** Tri alphabétique français (listes déroulantes). */
export const alpha = <T,>(items: T[], key: (x: T) => string): T[] => [...items].sort((a, b) => key(a).localeCompare(key(b), 'fr', { sensitivity: 'base' }));

/**
 * Tableau du modèle (postes, imprimantes, contacts…) : il ne se supprime pas. Seuls les tableaux
 * libres, et ceux d'un chapitre ajouté à la main, restent supprimables.
 */
export const isDefaultTable = (b: Block) => b.type === 'table' && b.preset !== 'libre' && TABLE_PRESETS.some((p) => p.id === b.preset);

// ---- Blocs -----------------------------------------------------------------
export function newBlock(type: Block['type'], preset = 'libre'): Block {
  const id = uid();
  switch (type) {
    case 'text':
      return { id, type, doc: emptyDoc() };
    case 'callout':
      return { id, type, kind: 'warning', doc: emptyDoc() };
    case 'images':
      return { id, type, columns: 1, width: 80, items: [] };
    case 'table': {
      const p = presetOf(preset);
      return { id, type, preset: p.id, headers: [...p.headers], rows: [p.headers.map(() => '')], caption: '', stateCol: p.stateCol };
    }
    case 'chart':
      return { id, type, source: 'table', tableId: null, column: 0, chartType: 'donut', caption: '', width: 70 };
    case 'pagebreak':
      return { id, type };
    case 'fonction':
      return { id, type, values: {}, display: 'fiches' };
    case 'constats':
      return { id, type, values: {}, group: preset === 'libre' ? null : preset };
  }
}

export const BLOCK_LABELS: Record<Block['type'], string> = {
  text: 'Texte',
  callout: 'Encadré',
  images: 'Images',
  table: 'Tableau',
  chart: 'Graphique',
  pagebreak: 'Saut de page',
  fonction: 'Fonctionnement',
  constats: 'Constats',
};

// ---- Chapitres -------------------------------------------------------------
export const MAX_DEPTH = 3;

export function newChapter(title: string, blocks: Block[] = [], children: Chapter[] = [], extra: Partial<Chapter> = {}): Chapter {
  return { id: uid(), title, enabled: true, kind: 'normal', blocks, children, ...extra };
}

interface Located {
  node: Chapter;
  siblings: Chapter[];
  index: number;
  depth: number;
}

export function locate(chapters: Chapter[], id: string, depth = 1): Located | null {
  for (let i = 0; i < chapters.length; i++) {
    const c = chapters[i];
    if (c.id === id) return { node: c, siblings: chapters, index: i, depth };
    const sub = locate(c.children, id, depth + 1);
    if (sub) return sub;
  }
  return null;
}

const byTitle = (a: Chapter, b: Chapter) => a.title.localeCompare(b.title, 'fr', { sensitivity: 'base', numeric: true });

/**
 * Trie par ordre alphabétique les sous-chapitres de chaque chapitre (les chapitres de premier
 * niveau gardent l'ordre choisi). Ne touche à rien si l'ordre est déjà bon.
 */
function sortSubchapters(chapters: Chapter[]): void {
  for (const c of chapters) {
    if (c.children.length > 1 && c.children.some((k, i) => i > 0 && byTitle(c.children[i - 1], k) > 0)) c.children.sort(byTitle);
    sortSubchapters(c.children);
  }
}

/**
 * Pose le bloc « Constats » en tête de chaque chapitre rattaché à une rubrique de constats
 * (d'après son titre). Les constats ne s'ajoutent pas à la main ailleurs.
 */
export function ensureConstats(chapters: Chapter[]): void {
  for (const c of chapters) {
    const group = constatGroupForTitle(c.title);
    if (group && !c.blocks.some((b) => b.type === 'constats' && b.group === group)) c.blocks.unshift({ id: uid(), type: 'constats', values: {}, group });
    ensureConstats(c.children);
  }
}


export function containsChapter(c: Chapter, id: string): boolean {
  return c.id === id || c.children.some((k) => containsChapter(k, id));
}

const normTitle = (s: string) => s.trim().toLowerCase().normalize('NFD').replace(/[̀-ͯ]/g, '').replace(/\s+/g, ' ');
let defaultTitles: Set<string> | null = null;
/** Titres des chapitres et sous-chapitres du modèle (et leurs anciens noms). */
function isDefaultTitle(title: string): boolean {
  defaultTitles ??= new Set([...allChapters(defaultChapters('')).map((c) => c.title), 'Imprimantes et périphériques', 'Imprimantes & périphériques'].map(normTitle));
  return defaultTitles.has(normTitle(title));
}

/**
 * Chapitre ajouté à la main : supprimable et renommable. Ceux du modèle se masquent seulement.
 * Sans marque (audits d'une version antérieure), le titre fait foi.
 */
export const isCustomChapter = (c: Chapter) => c.kind !== 'recos' && (c.custom ?? !isDefaultTitle(c.title));

interface FlatChapter {
  chapter: Chapter;
  number: string;
  level: number;
}

/** Chapitres activés, dans l'ordre du rapport, avec leur numéro. */
export function flattenEnabled(chapters: Chapter[], prefix = '', level = 1): FlatChapter[] {
  const out: FlatChapter[] = [];
  let n = 0;
  for (const c of chapters) {
    if (!c.enabled) continue;
    n++;
    const number = prefix ? `${prefix}.${n}` : String(n);
    out.push({ chapter: c, number, level });
    out.push(...flattenEnabled(c.children, number, level + 1));
  }
  return out;
}

function allChapters(chapters: Chapter[]): Chapter[] {
  return chapters.flatMap((c) => [c, ...allChapters(c.children)]);
}

/** Nouvel indice d'une colonne après le déplacement de la colonne `de` vers la place `vers`. */
export const indiceApresDeplacement = (i: number, de: number, vers: number): number => {
  if (i === de) return vers;
  if (de < vers && i > de && i <= vers) return i - 1;
  if (de > vers && i >= vers && i < de) return i + 1;
  return i;
};

/**
 * Déplace la colonne `de` d'un tableau à la place `vers`, avec son titre, toutes ses cellules et ses
 * métadonnées (colonne d'état, largeurs éventuelles). Les graphiques de l'audit qui comptent une colonne
 * de ce tableau suivent (passer `audit`). Renvoie false si le déplacement est impossible (extrémité).
 */
export function deplacerColonne(table: Extract<Block, { type: 'table' }>, de: number, vers: number, audit?: Audit): boolean {
  const n = table.headers.length;
  if (de === vers || de < 0 || vers < 0 || de >= n || vers >= n) return false;
  const bouge = <T>(liste: T[]) => {
    if (liste.length <= de) return; // ligne incomplète : rien à déplacer
    while (liste.length <= vers) liste.push('' as T);
    liste.splice(vers, 0, liste.splice(de, 1)[0]);
  };
  bouge(table.headers);
  table.rows.forEach(bouge);
  // largeurs éventuelles (tableaux produits, anciens formats)
  const largeurs = (table as { widths?: unknown }).widths;
  if (Array.isArray(largeurs) && largeurs.length === n) bouge(largeurs);
  if (table.stateCol !== null) table.stateCol = indiceApresDeplacement(table.stateCol, de, vers);
  if (audit)
    for (const { block } of allBlocks(audit))
      if (block.type === 'chart' && block.source === 'table' && block.tableId === table.id) block.column = indiceApresDeplacement(block.column, de, vers);
  return true;
}

export function allBlocks(audit: Audit): { block: Block; chapter: Chapter }[] {
  return allChapters(audit.chapters).flatMap((c) => c.blocks.map((block) => ({ block, chapter: c })));
}

// ---- Préconisations --------------------------------------------------------
export const PRIORITIES: { id: Priority; label: string }[] = [
  { id: 'critique', label: 'Critique' },
  { id: 'moyenne', label: 'Moyenne' },
  { id: 'faible', label: 'Faible' },
];


const PRIORITY_RANK: Record<string, number> = { critique: 0, moyenne: 1, faible: 2 };

/** Préconisations triées de la plus prioritaire à la moins prioritaire (ordre de saisie conservé à priorité égale). */
export function sortByPriority<T extends { priority: Priority }>(items: T[]): T[] {
  return items
    .map((item, i) => ({ item, i }))
    .sort((a, b) => (PRIORITY_RANK[a.item.priority] ?? 9) - (PRIORITY_RANK[b.item.priority] ?? 9) || a.i - b.i)
    .map((x) => x.item);
}

export function newReco(category: Reco['category'] = 'securite'): Reco {
  return { id: uid(), category, title: 'Nouvelle préconisation', theme: '', chapterId: null, priority: 'moyenne', body: emptyDoc(), measures: emptyDoc() };
}

const DEFAULT_DOMAINS: Record<string, string> = { 'tpl-parefeu': 'Pare-feu', 'tpl-antivirus': 'Antivirus', 'tpl-mdp': 'Comptes et mots de passe', 'tpl-sauvegarde': 'Sauvegardes' };

export function normalizeTemplate(t: Partial<RecoTemplate>): RecoTemplate {
  return {
    domain: t.domain ?? DEFAULT_DOMAINS[t.id ?? ''] ?? '',
    id: t.id || uid(),
    category: t.category === 'technique' ? 'technique' : 'securite',
    title: t.title || 'Modèle sans titre',
    theme: t.theme || '',
    priority: (['critique', 'moyenne', 'faible'] as Priority[]).includes(t.priority as Priority) ? (t.priority as Priority) : 'moyenne',
    body: t.body ?? docFromText(t.bodyText),
    measures: t.measures ?? docFromText(t.measuresText),
  };
}

export function recoFromTemplate(t: RecoTemplate): Reco {
  return { id: uid(), category: t.category, title: t.title, theme: t.theme, chapterId: null, priority: t.priority, body: structuredClone(t.body), measures: structuredClone(t.measures) };
}

export function templateFromReco(r: Reco, id = uid(), domain = ''): RecoTemplate {
  return { id, domain, category: r.category, title: r.title, theme: r.theme, priority: r.priority, body: structuredClone(r.body), measures: structuredClone(r.measures) };
}

// ---- Marque ----------------------------------------------------------------
export function authorFor(config: Config, mode: BrandMode, filialeId: string | null) {
  if (mode === 'one') {
    const c = config.companies.find((x) => x.id === filialeId) ?? config.companies[0];
    if (c) return { company: c.name, address: c.address };
  }
  return { company: config.group.name, address: config.group.address };
}

// ---- Nouvel audit ----------------------------------------------------------
const MONTHS = ['Janvier', 'Février', 'Mars', 'Avril', 'Mai', 'Juin', 'Juillet', 'Août', 'Septembre', 'Octobre', 'Novembre', 'Décembre'];
export const currentMonthLabel = () => {
  const d = new Date();
  return `${MONTHS[d.getMonth()]} ${d.getFullYear()}`;
};

const text = (s: string): Block => ({ id: uid(), type: 'text', doc: docFromText(s) });
const table = (preset: string): Block => newBlock('table', preset);

function defaultChapters(author: string): Chapter[] {
  return [
    newChapter('Présentation', [], [
      newChapter("Objectifs du document", [
        text(
          "L'objectif d'un document technique est de vérifier la configuration des composantes du système d'information (systèmes, équipements réseaux, applications métier, etc.) en la confrontant, d'une part, aux politiques de sécurité de l'entreprise, et d'autre part aux meilleures pratiques préconisées par les éditeurs et constructeurs.\nL'analyse porte sur trois axes :\n- Architecture réseau : vérifier que l'architecture en place répond aux exigences de sécurité de l'entreprise.\n- Configuration des systèmes et des réseaux : s'assurer que les équipements sont à jour et déceler les paramètres obsolètes ou non sécurisés.\n- Architecture du système d'information : contrôler les échanges entre les systèmes et les cloisonnements éventuels.\nL'ensemble des vérifications réalisées et des données collectées permet de rédiger un rapport mettant en évidence les problématiques du système d'information.",
        ),
      ]),
      newChapter('Méthodologie', [
        text(
          "Le document technique se déroule en plusieurs étapes :\n- Collecte d'informations sur l'état actuel de l'infrastructure.\n- Vérification de la configuration des équipements réseau.\n- Compréhension de l'utilisation du système par les utilisateurs.\n- Rédaction du rapport comprenant un état des lieux ainsi que des préconisations visant à améliorer la sécurité, la stabilité et la rapidité du système.",
        ),
      ]),
      newChapter('Vos contacts', [
        text(`${author} met à votre disposition une équipe dédiée, qui travaille en étroite relation avec vous pour comprendre vos exigences et les attentes de vos équipes.`),
        table('contacts'),
        text(
          `Confidentialité : ${author} s'engage, dans le cadre de ses relations contractuelles, à respecter la réglementation en vigueur applicable au traitement de données à caractère personnel et, en particulier, le règlement (UE) 2016/679 du Parlement européen et du Conseil du 27 avril 2016 (RGPD).`,
        ),
      ]),
    ]),
    newChapter('Fonctionnement', [newBlock('fonction')]),
    // le niveau de conformité suit le fonctionnement
    conformityChapter(),
    newChapter('Photos des installations', [text('Photos des baies et des locaux techniques relevées lors de la visite.'), newBlock('images')]),
    newChapter('Schéma réseau', [{ id: uid(), type: 'images', columns: 1, width: 100, items: [] }]),
    newChapter("Inventaire du matériel", [], [
      newChapter('Réseaux et VLAN', [table('vlans')]),
      newChapter('Serveurs', [table('serveurs')]),
      newChapter('NAS', [table('nas')]),
      newChapter('Routeurs et pare-feu', [table('routeurs')]),
      newChapter('Switchs', [table('switch')]),
      newChapter('Wi-Fi', [table('wifi')]),
      // les graphiques (versions d'OS, état) sont ajoutés automatiquement sous ce tableau
      newChapter('Postes de travail', [table('postes')]),
      newChapter('Imprimantes', [table('peripheriques')]),
      newChapter('Matériel non identifié', [table('nonidentifie')]),
    ]),
    newChapter('Analyse de la sécurité', [], [
      newChapter('Pare-feu', [newBlock('text')]),
      newChapter('Antivirus', [newBlock('text')]),
      newChapter('Politique de mots de passe', [newBlock('text')]),
    ]),
    newChapter('Analyse des sauvegardes', [table('sauvegardes'), newBlock('text'), { id: uid(), type: 'constats', values: {}, group: 'Sauvegardes' }]),
    newChapter('Organisation et services', [], CHAPTER_TYPES.filter((t) => t.group === 'services').map((t) => t.build())),
    newChapter('Analyses complémentaires', [newBlock('text')], [], { enabled: false }),
    newChapter('Préconisations', [], [], { kind: 'recos' }),
  ];
}

/** Chapitre « Niveau de conformité par domaine » : le graphique tiré des points de contrôle. */
export function conformityChapter(): Chapter {
  return newChapter('Niveau de conformité par domaine', [
    { id: uid(), type: 'text', doc: docFromText('Pour chaque domaine vérifié, le graphique ci-dessous indique la part des points de contrôle conformes.') },
    { id: uid(), type: 'chart', source: 'domaines', tableId: null, column: 0, chartType: 'donut', caption: 'Niveau de conformité par domaine', width: 75 },
  ]);
}

// ---- Chapitres types (sous-chapitres « Organisation et services » des nouveaux audits) ----
// Le bouton « Ajouter un chapitre » ne crée plus qu'un chapitre vide.
interface ChapterType {
  id: string;
  label: string;
  group: 'services';
  build: () => Chapter;
}

const CHAPTER_TYPES: ChapterType[] = [
  { id: 'utilisateurs', label: 'Gestion des utilisateurs', group: 'services', build: () => newChapter('Gestion des utilisateurs', [text("Décrivez l'annuaire (Active Directory, Entra ID), les comptes à privilèges, les stratégies de groupe (GPO) et la gestion des droits d'accès aux données.")]) },
  { id: 'messagerie', label: 'Messagerie', group: 'services', build: () => newChapter('Messagerie', [newBlock('text')]) },
  { id: 'hebergement', label: 'Hébergement et noms de domaine', group: 'services', build: () => newChapter('Hébergement et noms de domaine', [newBlock('text'), table('domaines')]) },
  { id: 'logiciels', label: 'Logiciels métier', group: 'services', build: () => newChapter('Logiciels métier', [newBlock('text'), table('licences')]) },
  { id: 'divers', label: 'Divers', group: 'services', build: () => newChapter('Divers', [text('Onduleurs, écrans de salle de réunion, équipements industriels, téléphonie…')]) },
];


/** Copie complète d'un chapitre (nouveaux identifiants, graphiques reliés aux tableaux copiés). */
export function cloneChapter(src: Chapter, suffix = ' (copie)'): Chapter {
  const ids = new Map<string, string>();
  const walk = (c: Chapter, top: boolean): Chapter => ({
    ...c,
    id: uid(),
    custom: true, // une copie est un chapitre ajouté à la main

    title: top ? `${c.title}${suffix}` : c.title,
    blocks: c.blocks.map((b) => {
      const copy = structuredClone(b) as Block;
      copy.id = uid();
      ids.set(b.id, copy.id);
      if (copy.type === 'images') copy.items.forEach((it) => (it.id = uid()));
      return copy;
    }),
    children: c.children.map((k) => walk(k, false)),
  });
  const out = walk(structuredClone(src) as Chapter, true);
  const relink = (c: Chapter) => {
    c.blocks.forEach((b) => {
      if (b.type === 'chart' && b.tableId && ids.has(b.tableId)) b.tableId = ids.get(b.tableId)!;
    });
    c.children.forEach(relink);
  };
  relink(out);
  return out;
}

// ---- Avancement et recherche ----------------------------------------------
type Progress = 'empty' | 'partial' | 'done' | 'none';

function blockFilled(b: Block): boolean | null {
  switch (b.type) {
    case 'text':
    case 'callout':
      return !docIsEmpty(b.doc);
    case 'images':
      return b.items.length > 0;
    case 'table':
      return b.rows.some((r) => r.some((c) => (c ?? '').trim()));
    case 'fonction':
    case 'constats':
      return Object.values(b.values).some((v) => v.checked);
    default:
      return null; // graphiques et sauts de page : sans objet
  }
}

/** Avancement d'un chapitre, sous-chapitres compris. */
export function chapterProgress(c: Chapter, audit: Audit): Progress {
  const states: boolean[] = [];
  const walk = (x: Chapter) => {
    if (!x.enabled && x !== c) return;
    if (x.kind === 'recos') states.push(audit.recos.length > 0);
    x.blocks.forEach((b) => {
      const f = blockFilled(b);
      if (f !== null) states.push(f);
    });
    x.children.forEach(walk);
  };
  walk(c);
  if (states.length === 0) return 'none';
  if (states.every(Boolean)) return 'done';
  return states.some(Boolean) ? 'partial' : 'empty';
}

function docText(doc: RichDoc | null | undefined): string {
  const out: string[] = [];
  const walk = (n: any) => {
    if (!n) return;
    if (n.type === 'text' && n.text) out.push(n.text);
    if (Array.isArray(n.content)) {
      n.content.forEach(walk);
      if (n.type === 'paragraph' || n.type === 'listItem') out.push('\n');
    }
  };
  walk(doc);
  return out.join('').replace(/\n+/g, ' ').trim();
}

function blockText(b: Block): string {
  switch (b.type) {
    case 'text':
    case 'callout':
      return docText(b.doc);
    case 'images':
      return b.items.map((i) => i.caption).join(' ');
    case 'table':
      return [b.caption, ...b.headers, ...b.rows.flat()].join(' ');
    case 'chart':
      return b.caption;
    case 'fonction':
      return fonctionParagraphs(b.values).join(' ');
    case 'constats': {
      const { ko, ok, info } = constatLines(b.values, b.group);
      return [...info, ...ko, ...ok].join(' ');
    }
    default:
      return '';
  }
}

interface SearchHit {
  chapterId: string;
  title: string;
  excerpt: string;
}

/** Recherche plein texte dans les titres, les blocs et les préconisations. */
export function searchAudit(audit: Audit, query: string): SearchHit[] {
  const q = query.trim().toLowerCase();
  if (q.length < 2) return [];
  const hits: SearchHit[] = [];
  const excerpt = (s: string) => {
    const i = s.toLowerCase().indexOf(q);
    if (i === -1) return null;
    const start = Math.max(0, i - 30);
    return `${start > 0 ? '…' : ''}${s.slice(start, i + q.length + 50).trim()}${i + q.length + 50 < s.length ? '…' : ''}`;
  };
  const recosChapter = allChapters(audit.chapters).find((c) => c.kind === 'recos');
  for (const c of allChapters(audit.chapters)) {
    const inTitle = c.title.toLowerCase().includes(q);
    const inBody = c.blocks.map(blockText).map(excerpt).find(Boolean);
    if (inTitle || inBody) hits.push({ chapterId: c.id, title: c.title, excerpt: inBody ?? '' });
  }
  if (recosChapter) {
    for (const r of audit.recos) {
      const e = excerpt(`${r.title} — ${r.theme} ${docText(r.body)} ${docText(r.measures)}`);
      if (e) hits.push({ chapterId: recosChapter.id, title: `Préconisation : ${r.title}`, excerpt: e });
    }
  }
  return hits.slice(0, 40);
}

// ---- Points de contrôle -----------------------------------------------------
export const CHECK_STATES: { id: CheckState; label: string }[] = [
  { id: 'todo', label: 'À vérifier' },
  { id: 'ok', label: 'Conforme' },
  { id: 'ko', label: 'Non conforme' },
  { id: 'na', label: 'Sans objet' },
];

const CHECKLIST_SEED: Record<string, string[]> = {
  'Réseau': ['Le réseau est cloisonné (VLAN) entre postes, serveurs et invités', 'Le Wi-Fi invité est isolé du réseau interne', 'Les switchs sont manageables et leur firmware est à jour', "L'accès d'administration des équipements est restreint"],
  'Pare-feu': ["Le mot de passe d'administration n'est pas celui par défaut", "La version du pare-feu est supportée par l'éditeur", 'Le filtrage sortant est limité aux flux nécessaires', 'Les redirections de ports sont justifiées et restreintes', 'Les accès VPN sont nominatifs'],
  'Postes de travail': ["Les systèmes d'exploitation sont supportés", 'Les utilisateurs ne sont pas administrateurs de leur poste', 'Les mises à jour de sécurité sont appliquées', 'Les disques des portables sont chiffrés'],
  'Serveurs': ["Les systèmes d'exploitation sont supportés", 'Les mises à jour de sécurité sont appliquées', 'Les serveurs sont protégés par un onduleur', "L'accès physique aux serveurs est contrôlé"],
  'Comptes et mots de passe': ['Une politique de mots de passe est en place', "L'authentification multifacteur est activée sur les accès sensibles", "Les comptes d'administration sont distincts des comptes nominatifs", "Les comptes des anciens collaborateurs sont désactivés"],
  'Antivirus': ['Une protection est active sur tous les postes et serveurs', 'Les agents et signatures sont à jour', 'La protection est supervisée depuis une console centrale'],
  'Sauvegardes': ['Les sauvegardes suivent la règle 3-2-1', 'Une copie est externalisée ou hors ligne', 'Les sauvegardes sont chiffrées', 'Un test de restauration a été réalisé récemment', 'Les sauvegardes ne débordent pas sur les heures de production'],
  'Messagerie': ["L'authentification multifacteur protège les boîtes aux lettres", "L'enregistrement SPF est configuré", 'La signature DKIM est configurée', 'La politique DMARC est configurée', 'Un filtrage antispam et antiphishing est en place'],
};

export function defaultChecklist(): CheckItem[] {
  return Object.entries(CHECKLIST_SEED).flatMap(([domain, labels]) => labels.map((label) => ({ id: uid(), domain, label, state: 'todo' as CheckState, note: '' })));
}

/** Point unique des audits antérieurs au lot 15, remplacé par trois points SPF, DKIM et DMARC. */
export const ANCIEN_CONTROLE_MESSAGERIE = 'SPF, DKIM et DMARC sont configurés';
export const CONTROLES_MESSAGERIE = [
  { suffixe: 'spf', label: "L'enregistrement SPF est configuré" },
  { suffixe: 'dkim', label: 'La signature DKIM est configurée' },
  { suffixe: 'dmarc', label: 'La politique DMARC est configurée' },
] as const;
const cleControle = (s: string) => s.trim().toLowerCase();
const estAncienControleMessagerie = (c: CheckItem) => cleControle(c.domain) === 'messagerie' && cleControle(c.label) === cleControle(ANCIEN_CONTROLE_MESSAGERIE);
/** Les trois points qui remplacent l'ancien point unique : même état, la note va au premier ; identifiants stables. */
const eclater = (c: CheckItem): CheckItem[] => CONTROLES_MESSAGERIE.map((x, i) => ({ id: `${c.id}-${x.suffixe}`, domain: c.domain, label: x.label, state: c.state, note: i === 0 ? c.note : '' }));

/**
 * Liste des points telle qu'affichée : l'ancien point unique SPF/DKIM/DMARC apparaît en trois points
 * de même état. L'audit n'est pas modifié (fichier et rapport inchangés tant que rien n'est touché).
 */
export function vueChecklist(list: CheckItem[]): CheckItem[] {
  return list.some(estAncienControleMessagerie) ? list.flatMap((c) => (estAncienControleMessagerie(c) ? eclater(c) : [c])) : list;
}

/** Remplace dans l'audit l'ancien point unique par ses trois points (à la première modification). Renvoie vrai si fait. */
export function separerControleMessagerie(list: CheckItem[]): boolean {
  const i = list.findIndex(estAncienControleMessagerie);
  if (i === -1) return false;
  for (let j = i; j !== -1; j = list.findIndex(estAncienControleMessagerie)) list.splice(j, 1, ...eclater(list[j]));
  return true;
}

interface DomainScore {
  domain: string;
  ok: number;
  ko: number;
  todo: number;
  /** part de points conformes parmi les points évalués, de 0 à 100 ; null si rien n'est évalué */
  score: number | null;
}

/** Note par domaine, déduite des points de contrôle. */
export function domainScores(checklist: CheckItem[]): DomainScore[] {
  const domains = [...new Set(checklist.map((c) => c.domain))];
  return domains.map((domain) => {
    const items = checklist.filter((c) => c.domain === domain);
    const ok = items.filter((c) => c.state === 'ok').length;
    const ko = items.filter((c) => c.state === 'ko').length;
    const todo = items.filter((c) => c.state === 'todo').length;
    return { domain, ok, ko, todo, score: ok + ko > 0 ? Math.round((ok / (ok + ko)) * 100) : null };
  });
}

export const LEVELS: { id: Level; label: string }[] = [
  { id: 0, label: '—' },
  { id: 1, label: 'Faible' },
  { id: 2, label: 'Moyen' },
  { id: 3, label: 'Fort' },
];
export const levelLabel = (l: Level | undefined) => LEVELS.find((x) => x.id === (l ?? 0))?.label ?? '—';

function defaultDocControl(author: string, client: string, enabled = true): DocControl {
  const today = new Date().toLocaleDateString('fr-FR');
  return {
    enabled,
    diffusion: [
      [author, 'Service technique', 'Numérique'],
      [client, 'Direction', 'Numérique'],
    ],
    history: [['', 'V1.0', today, 'Création du document']],
    noPasswordNote: true,
  };
}

const sorted = (chapters: Chapter[]) => {
  sortSubchapters(chapters);
  ensureConstats(chapters);
  return chapters;
};

export function createAudit(config: Config, input: { clientName: string; clientAddress: string; date: string; brandMode: BrandMode; filialeId: string | null }): Audit {
  const author = authorFor(config, input.brandMode, input.filialeId);
  return {
    format: 1,
    id: uid(),
    createdAt: new Date().toISOString(),
    meta: {
      title: 'Document technique',
      clientName: input.clientName.trim(),
      clientAddress: input.clientAddress.trim(),
      date: input.date.trim(),
      brandMode: input.brandMode,
      filialeId: input.brandMode === 'one' ? input.filialeId : null,
      authorCompany: author.company,
      authorAddress: author.address,
      ordreSauvegardes: true,
      ordreConformite: true,
    },
    options: { toc: true, chapterBreak: true, backCover: true },
    chapters: sorted(defaultChapters(author.company)),
    recos: [],
    docControl: defaultDocControl(author.company, input.clientName.trim()),
    summary: { enabled: true, strengths: emptyDoc(), weaknesses: emptyDoc() },
    checklist: defaultChecklist(),
  };
}

/** Postes des tableaux « Postes de travail » : nom, système, état. */
export function postesOf(audit: Audit): PreviousSnapshot['postes'] {
  return allBlocks(audit).flatMap(({ block }) => {
    if (block.type !== 'table' || block.preset !== 'postes') return [];
    const name = block.headers.findIndex((h) => /^nom/i.test(h.trim()));
    const os = block.headers.findIndex(isOsHeader);
    return block.rows
      .filter((r) => r.some((c) => (c ?? '').trim()))
      .map((r) => ({ name: (r[name] ?? '').split('\n')[0].trim(), os: (r[os] ?? '').trim(), state: block.stateCol === null ? '' : (r[block.stateCol] ?? '').trim() }));
  });
}

/** Valeurs calculées proposées aux constats (champs « auto »). */
export function autoFacts(audit: Audit): Record<string, string> {
  const obsolete = postesOf(audit).filter((p) => p.state === 'Obsolète' || stateForOs(p.os) === 'Obsolète').length;
  const servers = allBlocks(audit).flatMap(({ block }) => {
    if (block.type !== 'table' || !block.preset.startsWith('serveurs')) return [];
    const os = block.headers.findIndex(isOsHeader);
    return os === -1 ? [] : block.rows.map((r) => (r[os] ?? '').trim());
  });
  const oldServers = servers.filter((os) => stateForOs(os) === 'Obsolète').length;
  return { ...(obsolete ? { 'postes-obsoletes': String(obsolete) } : {}), ...(oldServers ? { 'serveurs-obsoletes': String(oldServers) } : {}) };
}

const list = (items: string[], max = 8) => (items.length > max ? `${items.slice(0, max).join(', ')}… (${items.length - max} de plus)` : items.join(', '));

/** Ce qui a changé depuis le document précédent (après une reprise) : parc et points de contrôle. */
export function evolution(audit: Audit): string[] {
  const prev = audit.previous;
  if (!prev) return [];
  const out: string[] = [];
  const key = (s: string) => s.trim().toLowerCase();
  const now = postesOf(audit).filter((p) => p.name);
  const before = prev.postes.filter((p) => p.name);
  // index par nom normalisé (une seule normalisation par poste) : le premier poste d'un nom en
  // double est celui retenu, comme le faisait la recherche (find) qu'il remplace
  const nowKeys = now.map((p) => key(p.name));
  const beforeKeys = before.map((b) => key(b.name));
  const beforeByKey = new Map<string, (typeof before)[number]>();
  before.forEach((b, i) => void (beforeByKey.has(beforeKeys[i]) || beforeByKey.set(beforeKeys[i], b)));
  const nowSet = new Set(nowKeys);
  const added = now.filter((_, i) => !beforeByKey.has(nowKeys[i]));
  const removed = before.filter((_, i) => !nowSet.has(beforeKeys[i]));
  const changed = now.flatMap((p, i) => {
    const b = beforeByKey.get(nowKeys[i]);
    return b && b.os && p.os && b.os !== p.os ? [`${p.name} (${b.os} → ${p.os})`] : [];
  });
  if (added.length) out.push(`${added.length} poste${added.length > 1 ? 's ajoutés' : ' ajouté'} : ${list(added.map((p) => p.name))}.`);
  if (removed.length) out.push(`${removed.length} poste${removed.length > 1 ? 's retirés' : ' retiré'} : ${list(removed.map((p) => p.name))}.`);
  if (changed.length) out.push(`${changed.length} système${changed.length > 1 ? 's mis à jour' : ' mis à jour'} : ${list(changed)}.`);
  const wasObsolete = before.filter((p) => p.state === 'Obsolète').length;
  const isObsolete = now.filter((p) => p.state === 'Obsolète').length;
  if (wasObsolete !== isObsolete) out.push(`Postes obsolètes : ${wasObsolete} dans le document précédent, ${isObsolete} aujourd'hui.`);
  // audit déjà séparé (SPF/DKIM/DMARC) : l'ancien point unique de l'audit précédent compte pour ses
  // trois points, de même état ; sinon les deux côtés gardent l'ancien point (évolution inchangée)
  const prevChecks = audit.checklist.some((c) => estAncienControleMessagerie(c))
    ? prev.checks
    : prev.checks.flatMap((c) => (estAncienControleMessagerie(c as CheckItem) ? CONTROLES_MESSAGERIE.map((x) => ({ domain: c.domain, label: x.label, state: c.state })) : [c]));
  // points de contrôle par domaine et libellé normalisés (le premier en cas de doublon, comme un find)
  const checkByKey = new Map<string, Map<string, CheckState>>();
  for (const x of audit.checklist) {
    const labels = checkByKey.get(key(x.domain)) ?? checkByKey.set(key(x.domain), new Map()).get(key(x.domain))!;
    if (!labels.has(key(x.label))) labels.set(key(x.label), x.state);
  }
  const stateOf = (c: { domain: string; label: string }) => checkByKey.get(key(c.domain))?.get(key(c.label));
  const improved = prevChecks.filter((c) => c.state === 'ko' && stateOf(c) === 'ok');
  const degraded = prevChecks.filter((c) => c.state === 'ok' && stateOf(c) === 'ko');
  if (improved.length) out.push(`${improved.length} point${improved.length > 1 ? 's de contrôle corrigés' : ' de contrôle corrigé'} : ${list(improved.map((c) => c.label), 5)}.`);
  if (degraded.length) out.push(`${degraded.length} point${degraded.length > 1 ? 's de contrôle dégradés' : ' de contrôle dégradé'} : ${list(degraded.map((c) => c.label), 5)}.`);
  const rate = (checks: { state: string }[]) => {
    const ok = checks.filter((c) => c.state === 'ok').length;
    const ko = checks.filter((c) => c.state === 'ko').length;
    return ok + ko ? Math.round((ok / (ok + ko)) * 100) : null;
  };
  const r0 = rate(prevChecks);
  const r1 = rate(audit.checklist);
  if (r0 !== null && r1 !== null && r0 !== r1) out.push(`Conformité globale des points de contrôle : ${r0} % → ${r1} %.`);
  return out;
}

export const FOLLOW: { id: FollowStatus; label: string }[] = [
  { id: 'todo', label: 'À faire' },
  { id: 'doing', label: 'En cours' },
  { id: 'done', label: 'Réalisée' },
  { id: 'dropped', label: 'Abandonnée' },
];
export const followLabel = (f: FollowStatus | undefined) => FOLLOW.find((x) => x.id === (f ?? 'todo'))?.label ?? 'À faire';
/** Une préconisation reprise et soldée (réalisée ou abandonnée) sort de la liste courante. */
export const isClosed = (r: Reco) => !!r.previous && (r.follow === 'done' || r.follow === 'dropped');

/** Complète un audit lu sur disque (fichiers d'une version antérieure). */
export function normalizeAudit(a: any): Audit {
  const fixChapter = (c: any): Chapter => ({
    id: c.id || uid(),
    title: c.title || 'Chapitre',
    enabled: c.enabled !== false,
    kind: c.kind === 'recos' ? 'recos' : 'normal',
    blocks: Array.isArray(c.blocks) ? c.blocks : [],
    children: Array.isArray(c.children) ? c.children.map(fixChapter) : [],
    ...(typeof c.custom === 'boolean' ? { custom: c.custom } : {}),
  });
  if (a.docControl?.diffusion) a.docControl.diffusion.forEach((r: string[]) => r.forEach((c, i) => { if (/^[ÉE]lectronique$/i.test((c ?? '').trim())) r[i] = 'Numérique'; }));
  const chapters: Chapter[] = Array.isArray(a.chapters) ? a.chapters.map(fixChapter) : [];
  // audits d'une version antérieure : le niveau de conformité n'avait pas son chapitre
  const hasChart = (cs: Chapter[]): boolean => cs.some((c) => c.blocks.some((b) => b.type === 'chart' && b.source === 'domaines') || hasChart(c.children));
  const fonctionnement = () => chapters.findIndex((c) => c.title === 'Fonctionnement' || c.blocks.some((b) => b.type === 'fonction'));
  if (chapters.length && !hasChart(chapters)) {
    const after = fonctionnement() !== -1 ? fonctionnement() : chapters.findIndex((c) => c.title === 'Analyse des sauvegardes');
    const recos = chapters.findIndex((c) => c.kind === 'recos');
    chapters.splice(after !== -1 ? after + 1 : recos !== -1 ? recos : chapters.length, 0, conformityChapter());
  } else if (!a.meta?.ordreConformite) {
    // le niveau de conformité suit « Fonctionnement » ; déplacé une seule fois, rien n'est perdu
    // (le chapitre garde son contenu) et l'utilisateur peut ensuite le replacer où il veut
    const conformite = chapters.findIndex((c) => hasChart([{ ...c, children: [] }]));
    const fn = fonctionnement();
    if (conformite !== -1 && fn !== -1 && conformite !== fn && conformite !== fn + 1) {
      const [chapitre] = chapters.splice(conformite, 1);
      chapters.splice(fonctionnement() + 1, 0, chapitre);
    }
  }
  // audits d'une version antérieure : la page des sauvegardes présentait les constats avant le plan
  const backups = chapters.find((c) => c.title === 'Analyse des sauvegardes');
  if (backups && !a.meta?.ordreSauvegardes) {
    const rank = (b: Block) => (b.type === 'table' && b.preset === 'sauvegardes' ? 0 : b.type === 'text' ? 1 : b.type === 'constats' ? 2 : 3);
    const head = backups.blocks.filter((b) => rank(b) < 3).sort((x, y) => rank(x) - rank(y));
    backups.blocks = [...head, ...backups.blocks.filter((b) => rank(b) === 3)];
  }
  // tableaux des postes d'une version antérieure : les colonnes « Type » et « Utilisateur » ne sont gardées que si elles servent
  const dropEmpty = (cs: Chapter[]) =>
    cs.forEach((c) => {
      for (const b of c.blocks) {
        if (b.type !== 'table' || b.preset !== 'postes') continue;
        for (const title of ['Utilisateur', 'Type']) {
          const i = b.headers.findIndex((h) => h.trim().toLowerCase() === title.toLowerCase());
          if (i === -1 || b.rows.some((r) => (r[i] ?? '').trim())) continue;
          b.headers.splice(i, 1);
          b.rows.forEach((r) => r.splice(i, 1));
          if (b.stateCol !== null && b.stateCol > i) b.stateCol -= 1;
        }
      }
      dropEmpty(c.children);
    });
  dropEmpty(chapters);
  // les intitulés des colonnes ne sont jamais renommés : un ancien audit garde les siens
  ensureConstats(chapters);
  return {
    format: 1,
    id: a.id || uid(),
    createdAt: a.createdAt || new Date().toISOString(),
    meta: { title: 'Document technique', clientName: '', clientAddress: '', date: '', brandMode: 'groupe', filialeId: null, authorCompany: '', authorAddress: '', ...(a.meta || {}), ...(a.meta && !['all', 'one'].includes(a.meta.brandMode) ? { brandMode: 'groupe' as const } : {}), ordreSauvegardes: true, ordreConformite: true },
    options: { toc: true, chapterBreak: true, backCover: true, ...(a.options || {}) },
    chapters,
    recos: Array.isArray(a.recos) ? a.recos : [],
    // Les audits créés avant ces fonctions gardent leur mise en page : pages désactivées par défaut
    docControl: a.docControl ?? defaultDocControl(a.meta?.authorCompany ?? '', a.meta?.clientName ?? '', false),
    summary: a.summary ?? { enabled: false, strengths: emptyDoc(), weaknesses: emptyDoc() },
    checklist: Array.isArray(a.checklist) ? a.checklist : defaultChecklist(),
    ...(a.previous ? { previous: a.previous } : {}),
  };
}
