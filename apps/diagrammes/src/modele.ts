// Diagramme : modèle et opérations, sans React ni DOM. Une page porte des formes et des liaisons ;
// une liaison est attachée à un côté d'une forme (ou libre) et suit la forme quand on la déplace.

import { relire as relireSchema, vide as schemaVide, type Schema } from '../../documents/src/schema';

export type Cote = 'haut' | 'droite' | 'bas' | 'gauche';
export interface Point { x: number; y: number }
export interface Rect { x: number; y: number; l: number; h: number }
export interface Forme extends Rect {
  id: string;
  type: string;
  texte: string;
  /** Couleurs `#rrggbb` ; chaîne vide : aucune. */
  fond: string;
  trait: string;
  encre: string;
  epaisseur: number;
  tirets: boolean;
  corps: number;
  groupe?: string;
  /** Données d'un équipement (adresse, modèle…), gardées à l'import. */
  infos?: Record<string, string>;
}
export type Bout = { forme: string; cote: Cote | 'auto' } | Point;
export type Pointe = 'aucune' | 'fleche';
export interface Lien {
  id: string;
  a: Bout;
  b: Bout;
  texte: string;
  trait: string;
  epaisseur: number;
  tirets: boolean;
  debut: Pointe;
  fin: Pointe;
  route: 'angle' | 'droit';
  infos?: Record<string, string>;
}
/** Une page libre porte des formes et des liaisons ; une page « Schéma réseau » porte un schéma
 * (équipements, zones, VLAN) et laisse les deux listes vides. */
export interface Page { id: string; nom: string; formes: Forme[]; liens: Lien[]; schema?: Schema }
export interface Diagramme { format: 1; pages: Page[] }

export const PAS = 8;
export const aimanter = (v: number) => Math.round(v / PAS) * PAS;
let compteur = 0;
export const nouvelId = () => `${Date.now().toString(36)}${(compteur++).toString(36)}${Math.random().toString(36).slice(2, 6)}`;

export const pageVide = (nom: string): Page => ({ id: nouvelId(), nom, formes: [], liens: [] });
export const pageReseau = (nom: string, schema: Schema = schemaVide()): Page => ({ ...pageVide(nom), schema });
export const vide = (): Diagramme => ({ format: 1, pages: [pageVide('Page 1')] });
/** Rien à perdre sur cette page. */
export const pageSansContenu = (p: Page) => !p.formes.length && !p.liens.length && !p.schema?.noeuds.length && !p.schema?.zones.length && !p.schema?.vlans.length;

/** Relit un fichier ; refuse ce qui n'est pas un diagramme plutôt que de l'écraser ensuite. */
export function relire(texte: string): Diagramme {
  const d = JSON.parse(texte) as Partial<Diagramme>;
  if (d?.format !== 1 || !Array.isArray(d.pages) || !d.pages.every((p) => Array.isArray(p.formes) && Array.isArray(p.liens))) {
    throw new Error("Ce fichier n'est pas un diagramme lisible.");
  }
  if (!d.pages.length) return vide();
  return { format: 1, pages: d.pages.map((p) => (p.schema ? { ...p, schema: relireSchema(p.schema) } : p)) };
}

export const attache = (b: Bout): b is { forme: string; cote: Cote | 'auto' } => 'forme' in b;
export const centre = (r: Rect): Point => ({ x: r.x + r.l / 2, y: r.y + r.h / 2 });
export const contient = (r: Rect, p: Point) => p.x >= r.x && p.x <= r.x + r.l && p.y >= r.y && p.y <= r.y + r.h;
export const inclus = (r: Rect, dans: Rect) => r.x >= dans.x && r.y >= dans.y && r.x + r.l <= dans.x + dans.l && r.y + r.h <= dans.y + dans.h;

export function cadre(rects: Rect[]): Rect | null {
  if (!rects.length) return null;
  const x = Math.min(...rects.map((r) => r.x));
  const y = Math.min(...rects.map((r) => r.y));
  return { x, y, l: Math.max(...rects.map((r) => r.x + r.l)) - x, h: Math.max(...rects.map((r) => r.y + r.h)) - y };
}

export function ancre(r: Rect, cote: Cote): Point {
  const c = centre(r);
  return { haut: { x: c.x, y: r.y }, bas: { x: c.x, y: r.y + r.h }, gauche: { x: r.x, y: c.y }, droite: { x: r.x + r.l, y: c.y } }[cote];
}

/** Côté tourné vers un point. */
export function coteVers(r: Rect, p: Point): Cote {
  const c = centre(r);
  const dx = (p.x - c.x) / (r.l || 1);
  const dy = (p.y - c.y) / (r.h || 1);
  if (Math.abs(dx) > Math.abs(dy)) return dx > 0 ? 'droite' : 'gauche';
  return dy > 0 ? 'bas' : 'haut';
}

const SORTIE: Record<Cote, Point> = { haut: { x: 0, y: -1 }, bas: { x: 0, y: 1 }, gauche: { x: -1, y: 0 }, droite: { x: 1, y: 0 } };
const MARGE = 16;

/** Les points d'une liaison, d'un bout à l'autre ; `null` si un bout vise une forme absente. */
export function trace(l: Lien, formes: Map<string, Forme>): Point[] | null {
  const repere = (b: Bout): Point | null => (attache(b) ? (formes.has(b.forme) ? centre(formes.get(b.forme)!) : null) : b);
  const ca = repere(l.a);
  const cb = repere(l.b);
  if (!ca || !cb) return null;
  const bout = (b: Bout, autre: Point) => {
    if (!attache(b)) return { p: b as Point, d: null as Point | null };
    const f = formes.get(b.forme)!;
    const cote = b.cote === 'auto' ? coteVers(f, autre) : b.cote;
    return { p: ancre(f, cote), d: SORTIE[cote] };
  };
  const a = bout(l.a, cb);
  const b = bout(l.b, ca);
  if (l.route === 'droit') return [a.p, b.p];
  const a1 = a.d ? { x: a.p.x + a.d.x * MARGE, y: a.p.y + a.d.y * MARGE } : a.p;
  const b1 = b.d ? { x: b.p.x + b.d.x * MARGE, y: b.p.y + b.d.y * MARGE } : b.p;
  const horizontal = (d: Point | null, autre: Point | null) => (d ? d.x !== 0 : autre ? autre.x !== 0 : Math.abs(b1.x - a1.x) >= Math.abs(b1.y - a1.y));
  const ha = horizontal(a.d, b.d);
  const hb = horizontal(b.d, a.d);
  let milieu: Point[];
  if (ha && hb) {
    const x = (a1.x + b1.x) / 2;
    milieu = [{ x, y: a1.y }, { x, y: b1.y }];
  } else if (!ha && !hb) {
    const y = (a1.y + b1.y) / 2;
    milieu = [{ x: a1.x, y }, { x: b1.x, y }];
  } else milieu = [ha ? { x: b1.x, y: a1.y } : { x: a1.x, y: b1.y }];
  return simplifier([a.p, a1, ...milieu, b1, b.p]);
}

/** Retire les points confondus et ceux qui sont au milieu d'un segment droit. */
function simplifier(pts: Point[]): Point[] {
  const r: Point[] = [];
  for (const p of pts) {
    const q = r[r.length - 1];
    if (q && q.x === p.x && q.y === p.y) continue;
    const o = r[r.length - 2];
    if (o && ((o.x === q.x && q.x === p.x && (q.y - o.y) * (p.y - q.y) >= 0) || (o.y === q.y && q.y === p.y && (q.x - o.x) * (p.x - q.x) >= 0))) r.pop();
    r.push(p);
  }
  return r;
}

/** La sélection élargie aux groupes entiers. */
export function avecGroupes(page: Page, ids: Iterable<string>): Set<string> {
  const s = new Set(ids);
  const groupes = new Set(page.formes.filter((f) => s.has(f.id) && f.groupe).map((f) => f.groupe));
  page.formes.forEach((f) => f.groupe && groupes.has(f.groupe) && s.add(f.id));
  return s;
}

export function supprimer(page: Page, ids: Set<string>): Page {
  const formes = page.formes.filter((f) => !ids.has(f.id));
  const liens = page.liens.filter((l) => !ids.has(l.id) && ![l.a, l.b].some((b) => attache(b) && ids.has(b.forme)));
  return { ...page, formes, liens };
}

export function deplacer(page: Page, ids: Set<string>, dx: number, dy: number): Page {
  const bouger = (b: Bout): Bout => (attache(b) ? b : { x: b.x + dx, y: b.y + dy });
  return {
    ...page,
    formes: page.formes.map((f) => (ids.has(f.id) ? { ...f, x: f.x + dx, y: f.y + dy } : f)),
    liens: page.liens.map((l) => (ids.has(l.id) ? { ...l, a: bouger(l.a), b: bouger(l.b) } : l)),
  };
}

/** Copie de la sélection, avec de nouveaux identifiants ; les liaisons entre formes copiées suivent. */
export function copier(page: Page, ids: Set<string>, decalage = 16): { formes: Forme[]; liens: Lien[] } {
  const noms = new Map<string, string>();
  const groupes = new Map<string, string>();
  const nouveau = (m: Map<string, string>, cle: string) => m.get(cle) ?? (m.set(cle, nouvelId()), m.get(cle)!);
  const formes = page.formes
    .filter((f) => ids.has(f.id))
    .map((f) => ({ ...f, id: nouveau(noms, f.id), x: f.x + decalage, y: f.y + decalage, groupe: f.groupe && nouveau(groupes, f.groupe) }));
  const bout = (b: Bout): Bout | null => {
    if (!attache(b)) return { x: b.x + decalage, y: b.y + decalage };
    const id = noms.get(b.forme);
    return id ? { forme: id, cote: b.cote } : null;
  };
  const liens = page.liens.flatMap((l) => {
    const a = bout(l.a);
    const b = bout(l.b);
    const prise = ids.has(l.id) || [l.a, l.b].every((x) => attache(x) && ids.has(x.forme));
    return prise && a && b ? [{ ...l, id: nouvelId(), a, b }] : [];
  });
  return { formes, liens };
}

export type Alignement = 'gauche' | 'centre' | 'droite' | 'haut' | 'milieu' | 'bas' | 'repartir-h' | 'repartir-v';
export function aligner(page: Page, ids: Set<string>, mode: Alignement): Page {
  const choix = page.formes.filter((f) => ids.has(f.id));
  const c = cadre(choix);
  if (!c || choix.length < 2) return page;
  const places = new Map<string, Point>();
  if (mode === 'repartir-h' || mode === 'repartir-v') {
    const [axe, taille] = mode === 'repartir-h' ? (['x', 'l'] as const) : (['y', 'h'] as const);
    const ordre = [...choix].sort((a, b) => a[axe] - b[axe]);
    const vide = (c[taille] - ordre.reduce((s, f) => s + f[taille], 0)) / (ordre.length - 1);
    let v = c[axe];
    for (const f of ordre) {
      places.set(f.id, { x: f.x, y: f.y, [axe]: Math.round(v) });
      v += f[taille] + vide;
    }
  } else {
    for (const f of choix) {
      const x = mode === 'gauche' ? c.x : mode === 'droite' ? c.x + c.l - f.l : mode === 'centre' ? c.x + (c.l - f.l) / 2 : f.x;
      const y = mode === 'haut' ? c.y : mode === 'bas' ? c.y + c.h - f.h : mode === 'milieu' ? c.y + (c.h - f.h) / 2 : f.y;
      places.set(f.id, { x: Math.round(x), y: Math.round(y) });
    }
  }
  return { ...page, formes: page.formes.map((f) => ({ ...f, ...places.get(f.id) })) };
}

/** Premier plan ou arrière-plan : l'ordre du tableau est l'ordre d'empilement. */
export function empiler(page: Page, ids: Set<string>, devant: boolean): Page {
  const choisies = page.formes.filter((f) => ids.has(f.id));
  const autres = page.formes.filter((f) => !ids.has(f.id));
  return { ...page, formes: devant ? [...autres, ...choisies] : [...choisies, ...autres] };
}

// ---- annuler / rétablir
export interface Historique<T> { avant: T[]; present: T; apres: T[] }
export const historique = <T>(present: T): Historique<T> => ({ avant: [], present, apres: [] });
export const noter = <T>(h: Historique<T>, present: T): Historique<T> => ({ avant: [...h.avant.slice(-99), h.present], present, apres: [] });
export const annuler = <T>(h: Historique<T>): Historique<T> => (h.avant.length ? { avant: h.avant.slice(0, -1), present: h.avant[h.avant.length - 1], apres: [h.present, ...h.apres] } : h);
export const retablir = <T>(h: Historique<T>): Historique<T> => (h.apres.length ? { avant: [...h.avant, h.present], present: h.apres[0], apres: h.apres.slice(1) } : h);
