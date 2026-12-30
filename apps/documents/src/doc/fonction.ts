// Cases à cocher qui rédigent le rapport.
// Deux jeux de cases, modifiables dans le logiciel d'origine\Modeles :
//  - fonctionnement.json : décrit l'installation du client (bloc « Fonctionnement ») ;
//  - constats.json : constats d'audit, reliés à une préconisation et à un point de contrôle (bloc « Constats »).
import type { Priority, RecoCategory, RichDoc } from './types';

export interface FnField {
  id: string;
  label: string;
  type: 'select' | 'text' | 'number';
  options?: string[];
  /** ajoute un choix « Autre (à préciser) » avec une saisie libre */
  other?: boolean;
  /** valeur calculée depuis les tableaux de l'audit quand le champ est laissé vide */
  auto?: string;
  /** ce que la phrase écrit quand le choix « Inconnu » est pris ; vide : le champ est traité comme non rempli */
  inconnu?: string;
}

interface FnNote {
  kind: 'warning' | 'positive' | 'info';
  text: string;
  /** l'encadré n'apparaît que si le champ contient cette valeur */
  when?: { field: string; includes: string };
}

export interface RecoRef {
  title: string;
  theme: string;
  category: RecoCategory;
  priority: Priority;
  /** texte de départ de la préconisation quand la bibliothèque n'a pas de modèle de même titre (une ligne « - … » = une puce) */
  bodyText?: string;
  /** texte de départ des mesures à prendre, même règle */
  measuresText?: string;
}

export interface FnItem {
  id: string;
  group: string;
  label: string;
  text: string;
  fields?: FnField[];
  /** tuile de synthèse affichée en tête du bloc « Fonctionnement » */
  tile?: { value: string; label: string };
  /** encadré ajouté automatiquement quand la case est cochée */
  note?: FnNote;
  /** cases décochées quand celle-ci est cochée (choix incompatibles) */
  excludes?: string[];
  /** zone de commentaires libre de la rubrique (pas de case) : texte dans `fields.texte`, une ligne saisie = une ligne de la fiche */
  comment?: boolean;
  /** exemple affiché dans une zone de commentaires vide */
  placeholder?: string;
  // Constats uniquement
  /** ko = défaut (« Point d'attention »), ok = point conforme (« Point positif »), info = simple information (« À noter ») */
  state?: 'ko' | 'ok' | 'info';
  /** sous-titre affiché au-dessus de la case quand il change (rubriques longues) */
  section?: string;
  /** case retirée : plus proposée, encore affichée (et lisible) quand un ancien audit l'a cochée */
  retire?: boolean;
  reco?: RecoRef;
  check?: { domain: string; label: string };
}

interface FnValue {
  checked: boolean;
  fields: Record<string, string>;
  /**
   * exemplaires supplémentaires de la même case (un second pare-feu, une autre box…),
   * chacun avec ses propres champs. Le rapport écrit une phrase, une tuile et un encadré par exemplaire.
   */
  autres?: Record<string, string>[];
}
/** Les exemplaires d'une case cochée : le premier (`fields`), puis les `autres`. Case non cochée : aucun. */
export const exemplaires = (v: FnValue | undefined): FnValue[] => (v?.checked ? [v, ...(v.autres ?? []).map((fields) => ({ checked: true, fields }))] : []);
export type FnValues = Record<string, FnValue>;

/**
 * Serveur physique, Switch et Impression n'ont plus de champ « nombre », on ajoute des exemplaires.
 * Les valeurs d'un ancien audit (ou préremplies d'après les tableaux) qui portent encore `nombre` sur une case
 * qui ne le déclare plus sont converties : « nombre = N » donne N exemplaires (le premier garde ses champs, les
 * autres recopient les autres champs) ; N vide, 0 ou 1 : un seul. Renvoie vrai si quelque chose a changé.
 */
export function convertirNombres(values: FnValues): boolean {
  let change = false;
  for (const d of sets.fonction) {
    const v = values[d.id];
    if (!v || (d.fields ?? []).some((f) => f.id === 'nombre')) continue;
    const tous = [v.fields, ...(v.autres ?? [])];
    if (!tous.some((c) => c && 'nombre' in c)) continue;
    change = true;
    const sortie = tous.flatMap((c) => {
      const { nombre, ...reste } = c ?? {};
      const n = Math.max(1, Math.floor(Number(String(nombre ?? '').replace(',', '.'))) || 1);
      return Array.from({ length: n }, () => ({ ...reste }));
    });
    v.fields = sortie[0];
    if (sortie.length > 1) v.autres = sortie.slice(1);
    else delete v.autres;
  }
  return change;
}

/** Applique `convertirNombres` à chaque bloc « Fonctionnement » d'un audit (à son ouverture). */
export function convertirNombresAudit(audit: { chapters: { blocks: { type: string }[]; children: unknown[] }[] }): boolean {
  let change = false;
  const parcourir = (chapitres: typeof audit.chapters) => {
    for (const c of chapitres) {
      for (const b of c.blocks) if (b.type === 'fonction' && convertirNombres((b as unknown as { values: FnValues }).values ?? {})) change = true;
      parcourir(c.children as typeof audit.chapters);
    }
  };
  parcourir(audit.chapters);
  return change;
}
export type FnSet = 'fonction' | 'constats';

export const OTHER = '__autre';

const sets: Record<FnSet, FnItem[]> = { fonction: [], constats: [] };
const parse = (raw: unknown): FnItem[] => {
  const items = (raw as { items?: unknown })?.items;
  return Array.isArray(items) ? (items as FnItem[]).filter((i) => i && i.id && i.label && typeof i.text === 'string') : [];
};
export const setFnDefs = (raw: unknown) => void (sets.fonction = parse(raw));
let rubriques: Record<string, string[]> = {};
export const setConstatDefs = (raw: unknown) => {
  sets.constats = parse(raw);
  const r = (raw as { rubriques?: unknown })?.rubriques;
  rubriques = r && typeof r === 'object' ? (r as Record<string, string[]>) : {};
};

const norm = (s: string) => s.trim().toLowerCase();
/** Rubrique de constats rattachée à un chapitre, d'après son titre (null si aucune). */
export function constatGroupForTitle(title: string): string | null {
  const t = norm(title);
  for (const [group, titles] of Object.entries(rubriques)) if (Array.isArray(titles) && titles.some((x) => norm(x) === t)) return group;
  return null;
}

/** Coche ou décoche une case, en décochant les cases incompatibles. */
export function applyCheck(set: FnSet, values: FnValues, item: FnItem, checked: boolean): void {
  // tout ce que la case porte est gardé (ses exemplaires supplémentaires aussi) : décocher puis recocher ne perd rien
  values[item.id] = { ...values[item.id], checked, fields: values[item.id]?.fields ?? {} };
  if (!checked) return;
  for (const id of item.excludes ?? []) if (values[id]?.checked) values[id].checked = false;
  // l'exclusion vaut dans les deux sens, même si elle n'est déclarée que d'un côté
  for (const other of sets[set]) if (other.excludes?.includes(item.id) && values[other.id]?.checked) values[other.id].checked = false;
}
export const getDefs = (set: FnSet) => sets[set];
export const groupsOf = (set: FnSet) => [...new Set(sets[set].map((d) => d.group || 'Divers'))];

/** Valeur d'un champ telle qu'elle doit s'écrire dans la phrase. */
function fieldValue(v: FnValue | undefined, id: string): string {
  const raw = (v?.fields[id] ?? '').trim();
  if (raw === OTHER) return (v?.fields[`${id}_autre`] ?? '').trim();
  return raw;
}
const num = (s: string) => Number(s.replace(',', '.'));

/**
 * Remplit un modèle de phrase :
 *  {champ}                      valeur saisie
 *  {n:champ|singulier|pluriel}  nombre suivi du mot accordé (« 3 switchs »)
 *  {p:champ|singulier|pluriel}  mot accordé seul
 *  {s:champ}                    « s » si le nombre dépasse 1
 *  [ ... {champ} ... ]          segment retiré si un de ses champs est vide
 *  {exemplaires}                (tuile seulement) nombre d'exemplaires de la case
 * Renvoie null si `strict` et qu'un champ obligatoire manque.
 */
export function fill(template: string, v: FnValue | undefined, strict = false): string | null {
  let missingRequired = false;
  const resolve = (segment: string, optional: boolean): string | null => {
    let missing = false;
    let out = segment.replace(/\{s:([a-zA-Z0-9_]+)\}/g, (_m, id: string) => (num(fieldValue(v, id)) > 1 ? 's' : ''));
    out = out.replace(/\{(n:|p:)?([a-zA-Z0-9_]+)(?:\|([^|}]*)\|([^}]*))?\}/g, (_m, mode: string | undefined, id: string, one?: string, many?: string) => {
      const val = fieldValue(v, id);
      if (!val) {
        missing = true;
        return '…';
      }
      if (mode === 'n:') return `${val} ${num(val) > 1 ? many : one}`;
      if (mode === 'p:') return String(num(val) > 1 ? many : one);
      return val;
    });
    if (missing && !optional) missingRequired = true;
    return optional && missing ? null : out;
  };
  const withOptional = template.replace(/\[([^\]]*)\]/g, (_m, inner: string) => resolve(inner, true) ?? '');
  const out = (resolve(withOptional, false) ?? '').replace(/\s+([.,;])/g, '$1').replace(/\s{2,}/g, ' ').trim();
  return strict && missingRequired ? null : out;
}

/** Valeurs calculées depuis l'audit (ex. nombre de postes obsolètes), par nom. */
type Autos = Record<string, string>;

/** Complète les champs laissés vides par leur valeur calculée. */
function withAutos(item: FnItem, v: FnValue | undefined, autos: Autos): FnValue | undefined {
  const fields = (item.fields ?? []).filter((f) => f.auto && autos[f.auto] && !(v?.fields[f.id] ?? '').trim());
  if (!v || fields.length === 0) return v;
  return { ...v, fields: { ...v.fields, ...Object.fromEntries(fields.map((f) => [f.id, autos[f.auto!]])) } };
}

/** Choix « Inconnu » : la phrase écrit ce que le champ prévoit (`inconnu`), pas le mot du menu. */
const INCONNU = 'Inconnu';
function pourLaPhrase(item: FnItem, v: FnValue | undefined): FnValue | undefined {
  const inconnus = (item.fields ?? []).filter((f) => f.inconnu !== undefined && v?.fields[f.id] === INCONNU);
  if (!v || inconnus.length === 0) return v;
  return { ...v, fields: { ...v.fields, ...Object.fromEntries(inconnus.map((f) => [f.id, f.inconnu!])) } };
}

const sentenceFor = (item: FnItem, v: FnValue | undefined, autos: Autos = {}) => fill(item.text, pourLaPhrase(item, withAutos(item, v, autos))) ?? '';
// les zones de commentaires ne sont pas des cases : ni tuile, ni encadré, ni phrase modèle
const checkedItems = (set: FnSet, values: FnValues) => sets[set].filter((d) => !d.comment && values[d.id]?.checked);

/** Lignes d'une zone de commentaires : une par ligne saisie non vide. */
export const commentLines = (v: FnValue | undefined): string[] =>
  (v?.fields.texte ?? '')
    .split(/\r?\n/)
    .map((l) => l.trim())
    .filter(Boolean);

/** Phrases par rubrique, dans l'ordre du fichier de définition (commentaires compris). */
export function groupedSentences(set: FnSet, values: FnValues, onlyGroup?: string | null): { title: string; lines: string[] }[] {
  return groupsOf(set)
    .filter((g) => !onlyGroup || g === onlyGroup)
    .map((g) => ({
      title: g,
      lines: sets[set]
        .filter((d) => (d.group || 'Divers') === g)
        .flatMap((d) => (d.comment ? commentLines(values[d.id]) : exemplaires(values[d.id]).map((v) => sentenceFor(d, v))))
        .filter(Boolean),
    }))
    .filter((g) => g.lines.length > 0);
}

export const fonctionParagraphs = (values: FnValues): string[] => groupedSentences('fonction', values).map((g) => g.lines.join(' '));

const para = (t: string) => ({ type: 'paragraph', content: [{ type: 'text', text: t }] });
const bullets = (lines: string[]): RichDoc => ({ type: 'doc', content: [{ type: 'bulletList', content: lines.map((l) => ({ type: 'listItem', content: [para(l)] })) }] });

function fonctionDoc(values: FnValues): RichDoc {
  const paras = fonctionParagraphs(values);
  return { type: 'doc', content: paras.length ? paras.map(para) : [{ type: 'paragraph' }] };
}

interface Tile {
  value: string;
  label: string;
}

/** Une tuile qui cite {exemplaires} compte les exemplaires de la case (une seule tuile, ex. « 3 Switchs »). */
const COMPTE = /\{(?:[nps]:)?exemplaires\b/;
export function tilesFor(values: FnValues): Tile[] {
  return checkedItems('fonction', values)
    .filter((d) => d.tile)
    .flatMap((d) => {
      const tous = exemplaires(values[d.id]);
      const vs = COMPTE.test(d.tile!.value + d.tile!.label) ? [{ checked: true, fields: { ...tous[0].fields, exemplaires: String(tous.length) } }] : tous;
      return vs.map((v) => ({ value: fill(d.tile!.value, v, true), label: fill(d.tile!.label, v) ?? '' }));
    })
    .filter((t): t is Tile => !!t.value)
    .slice(0, 8);
}

/** Encadrés déclenchés par les cases cochées, regroupés par nature. */
export function notesFor(set: FnSet, values: FnValues): { kind: FnNote['kind']; lines: string[] }[] {
  const out: Record<string, string[]> = { warning: [], positive: [], info: [] };
  for (const d of checkedItems(set, values)) {
    const n = d.note;
    if (!n) continue;
    for (const v of exemplaires(values[d.id])) {
      if (n.when && !fieldValue(v, n.when.field).toLowerCase().includes(n.when.includes.toLowerCase())) continue;
      const ligne = fill(n.text, v) ?? n.text;
      // deux exemplaires qui donnent le même encadré ne l'écrivent qu'une fois
      if (!out[n.kind]?.includes(ligne)) out[n.kind]?.push(ligne);
    }
  }
  return (['warning', 'positive', 'info'] as const).filter((k) => out[k].length).map((kind) => ({ kind, lines: out[kind] }));
}

const calloutBlock = (kind: string, lines: string[]) => ({ type: 'callout', kind, doc: lines.length === 1 ? { type: 'doc', content: [para(lines[0])] } : bullets(lines) });

/** Blocs imprimés pour un bloc « Fonctionnement ». */
export function fonctionOutput(values: FnValues, display: 'fiches' | 'texte' = 'fiches'): unknown[] {
  const groups = groupedSentences('fonction', values);
  if (groups.length === 0) return [];
  const out: unknown[] = [];
  if (display === 'texte') out.push({ type: 'text', doc: fonctionDoc(values) });
  else {
    const tiles = tilesFor(values);
    if (tiles.length) out.push({ type: 'tiles', items: tiles });
    out.push({ type: 'cards', items: groups });
  }
  for (const n of notesFor('fonction', values)) out.push(calloutBlock(n.kind, n.lines));
  return out;
}

/** Constats cochés : défauts d'un côté, points conformes de l'autre. */
export function constatLines(values: FnValues, group?: string | null, autos: Autos = {}): { ko: string[]; ok: string[]; info: string[] } {
  const items = checkedItems('constats', values).filter((d) => !group || d.group === group);
  const line = (d: FnItem) => sentenceFor(d, values[d.id], autos);
  return { ko: items.filter((d) => d.state !== 'ok' && d.state !== 'info').map(line), ok: items.filter((d) => d.state === 'ok').map(line), info: items.filter((d) => d.state === 'info').map(line) };
}

/** Constats cochés un à un, avec la priorité de la préconisation qu'ils appellent (page de synthèse du rapport). */
export function constatItems(values: FnValues, group?: string | null, autos: Autos = {}): { state: 'ko' | 'ok' | 'info'; text: string; priority: Priority | null }[] {
  return checkedItems('constats', values)
    .filter((d) => !group || d.group === group)
    .map((d) => ({ state: d.state === 'ok' || d.state === 'info' ? d.state : ('ko' as const), text: sentenceFor(d, values[d.id], autos), priority: d.reco?.priority ?? null }))
    .filter((c) => c.text);
}

export function constatsOutput(values: FnValues, group?: string | null, autos: Autos = {}): unknown[] {
  const { ko, ok, info } = constatLines(values, group, autos);
  const out: unknown[] = [];
  if (info.length) out.push(calloutBlock('info', info));
  if (ko.length) out.push(calloutBlock('warning', ko));
  if (ok.length) out.push(calloutBlock('positive', ok));
  return out;
}
