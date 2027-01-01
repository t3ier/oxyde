// Diagramme : modèle et opérations, sans React ni DOM. Une page mêle des formes et un schéma réseau
// (équipements, zones, VLAN) ; une liaison est attachée à un côté d'une forme ou d'un équipement (ou
// libre) et le suit quand on le déplace. Entre deux équipements, c'est une liaison du schéma.

import {
  PLAN,
  affecterZones,
  ajouterZone as nouvelleZone,
  ajusterZone,
  cadre as cadreNoeud,
  cadreZone,
  coller as collerNoeuds,
  copier as copierNoeuds,
  hoteDe,
  membres,
  relier,
  relire as relireSchema,
  supprimerElement,
  supprimerNoeuds,
  vide as schemaVide,
  type Copie as CopieReseau,
  type Schema,
  type Vlan,
  type Zone,
} from '../../documents/src/schema';
import { estEtape, gabarit } from './formes';

export type Cote = 'haut' | 'droite' | 'bas' | 'gauche';
export interface Point { x: number; y: number }
export interface Rect { x: number; y: number; l: number; h: number }
export interface Forme extends Rect {
  id: string;
  type: string;
  texte: string;
  /** Couleurs : un jeton de la charte (`schema-vlan-1`…), qui suit le thème, ou `#rrggbb` ; chaîne vide : aucune. */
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
export interface Page { id: string; nom: string; formes: Forme[]; liens: Lien[]; schema: Schema }
export interface Diagramme { format: 1; pages: Page[] }

export const PAS = 8;
export const aimanter = (v: number) => Math.round(v / PAS) * PAS;
let compteur = 0;
export const nouvelId = () => `${Date.now().toString(36)}${(compteur++).toString(36)}${Math.random().toString(36).slice(2, 6)}`;

export const pageVide = (nom: string, schema: Schema = schemaVide()): Page => ({ id: nouvelId(), nom, formes: [], liens: [], schema });
export const vide = (): Diagramme => ({ format: 1, pages: [pageVide('Page 1')] });
/** Rien à perdre sur cette page. */
export const pageSansContenu = (p: Page) => !p.formes.length && !p.liens.length && !p.schema.noeuds.length && !p.schema.zones.length && !p.schema.vlans.length;

/** Encre et traits d'origine des anciens fichiers : illisibles sur un fond sombre, ils passent aux jetons. */
const actualiser = (p: Page): Page => ({
  ...p,
  formes: p.formes.map((f) => ({ ...f, encre: f.encre === '#1b1e25' ? 'texte' : f.encre, trait: f.trait === '#3a3f4b' ? 'schema-lien' : f.trait })),
  liens: p.liens.map((l) => ({ ...l, trait: l.trait === '#3a3f4b' ? 'schema-lien' : l.trait })),
  schema: relireSchema(p.schema ?? schemaVide()),
});

/** Relit un fichier ; refuse ce qui n'est pas un diagramme plutôt que de l'écraser ensuite. */
export function relire(texte: string): Diagramme {
  const d = JSON.parse(texte.replace(/^\uFEFF/, '')) as Partial<Diagramme>;
  if (d?.format !== 1 || !Array.isArray(d.pages) || !d.pages.every((p) => Array.isArray(p.formes) && Array.isArray(p.liens))) {
    throw new Error("Ce fichier n'est pas un diagramme lisible.");
  }
  if (!d.pages.length) return vide();
  return { format: 1, pages: d.pages.map(actualiser) };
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

/** Place de chaque forme et de chaque équipement : ce qu'une liaison peut viser. */
export const places = (page: Page): Map<string, Rect> =>
  new Map<string, Rect>([...page.formes.map((f) => [f.id, f] as const), ...page.schema.noeuds.map((n) => [n.id, cadreNoeud(n, page.schema)] as const)]);

/** Les points d'une liaison, d'un bout à l'autre ; `null` si un bout vise une forme absente. */
export function trace(l: Lien, formes: Map<string, Rect>): Point[] | null {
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

/** Supprime ce qui est choisi, de toute nature, avec les liaisons qui y menaient. */
export function supprimer(page: Page, ids: Set<string>): Page {
  const s = page.schema;
  const noeuds = s.noeuds.filter((n) => ids.has(n.id)).map((n) => n.id);
  const autres = [...s.liens, ...s.zones].filter((x) => ids.has(x.id)).map((x) => x.id);
  const schema = autres.reduce(supprimerElement, noeuds.length ? supprimerNoeuds(s, noeuds) : s);
  const formes = page.formes.filter((f) => !ids.has(f.id));
  // un serveur supprimé emmène ses machines virtuelles : on regarde ce qui reste
  const restent = new Set([...formes, ...schema.noeuds].map((x) => x.id));
  const liens = page.liens.filter((l) => !ids.has(l.id) && [l.a, l.b].every((b) => !attache(b) || restent.has(b.forme)));
  return { ...page, formes, liens, schema };
}

/** La sélection et ce que contiennent ses zones et ses pièces, de proche en proche. */
export function contenu(page: Page, ids: Iterable<string>): Set<string> {
  const pris = avecGroupes(page, ids);
  const s = page.schema;
  const ou = places(page);
  const file = [...pris];
  const ajouter = (id: string) => {
    if (pris.has(id)) return;
    pris.add(id);
    file.push(id);
  };
  // `file` s'allonge pendant le parcours
  for (const id of file) {
    const zone = s.zones.find((z) => z.id === id);
    const forme = page.formes.find((f) => f.id === id);
    const dans = zone ? cadreZone(s, zone) : forme && gabarit(forme.type).conteneur ? forme : null;
    if (!dans) continue;
    page.formes.forEach((f) => inclus(f, dans) && ajouter(f.id));
    s.zones.forEach((z) => inclus(cadreZone(s, z), dans) && ajouter(z.id));
    if (zone) membres(s, id).forEach((n) => ajouter(n.id));
    else s.noeuds.forEach((n) => !hoteDe(s, n) && inclus(ou.get(n.id)!, dans) && ajouter(n.id));
  }
  return pris;
}

/** Ce qui bouge avec la sélection : son contenu, et le serveur d'une machine virtuelle. */
export function emmenes(page: Page, ids: Iterable<string>): Set<string> {
  const hotes = [...ids].flatMap((id) => {
    const n = page.schema.noeuds.find((x) => x.id === id);
    return [(n && hoteDe(page.schema, n)?.id) ?? id];
  });
  return contenu(page, hotes);
}

/** Décale ces éléments, tous du même écart, sans sortir du plan. */
export function translater(page: Page, ids: Set<string>, dx: number, dy: number): Page {
  const s = page.schema;
  const bouge = (n: Schema['noeuds'][number]) => ids.has(n.id) || ids.has(hoteDe(s, n)?.id ?? '');
  const c = cadre([...page.formes.filter((f) => ids.has(f.id)), ...s.noeuds.filter(bouge).map((n) => cadreNoeud(n, s)), ...s.zones.filter((z) => ids.has(z.id)).map((z) => cadreZone(s, z))]);
  const entre = (v: number, min: number, max: number) => Math.min(Math.max(v, Math.min(0, min)), Math.max(0, max));
  const ex = c ? entre(dx, PLAN.x - c.x, PLAN.l - c.x - c.l) : dx;
  const ey = c ? entre(dy, PLAN.y - c.y, PLAN.h - c.y - c.h) : dy;
  if (!ex && !ey) return page;
  const vers = <T extends Point>(p: T): T => ({ ...p, x: p.x + ex, y: p.y + ey });
  const bout = (b: Bout): Bout => (attache(b) ? b : vers(b));
  return {
    ...page,
    formes: page.formes.map((f) => (ids.has(f.id) ? vers(f) : f)),
    liens: page.liens.map((l) => (ids.has(l.id) ? { ...l, a: bout(l.a), b: bout(l.b) } : l)),
    schema: { ...s, noeuds: s.noeuds.map((n) => (bouge(n) ? vers(n) : n)), zones: s.zones.map((z) => (ids.has(z.id) ? vers(z) : z)) },
  };
}

/** Fin d'un déplacement : un équipement lâché dans une zone en fait partie (les zones d'avant le geste font foi). */
export function ranger(apres: Page, avant: Page, ids: Set<string>): Page {
  const seuls = apres.schema.noeuds.filter((n) => ids.has(n.id) && !(n.zone && ids.has(n.zone))).map((n) => n.id);
  const reference = { ...avant.schema, zones: avant.schema.zones.filter((z) => !ids.has(z.id)) };
  return seuls.length ? { ...apres, schema: affecterZones(apres.schema, seuls, reference) } : apres;
}

export const deplacer = (page: Page, ids: Set<string>, dx: number, dy: number): Page => {
  const tous = emmenes(page, ids);
  return ranger(translater(page, tous, dx, dy), page, tous);
};

/** Relie deux éléments : liaison du schéma entre deux équipements, trait libre sinon. Rend aussi l'id de la liaison. */
export function lier(page: Page, a: Bout, b: Bout): { page: Page; id: string | null } {
  const noeud = (x: Bout) => attache(x) && page.schema.noeuds.some((n) => n.id === x.forme);
  if (attache(a) && attache(b) && noeud(a) && noeud(b)) {
    const schema = relier(page.schema, a.forme, b.forme);
    return schema === page.schema ? { page, id: null } : { page: { ...page, schema }, id: schema.liens[schema.liens.length - 1].id };
  }
  const etape = (x: Bout) => attache(x) && estEtape(page.formes.find((f) => f.id === x.forme)?.type);
  const l: Lien = { id: nouvelId(), a, b, texte: '', trait: 'schema-lien', epaisseur: 1.5, tirets: false, debut: 'aucune', fin: etape(a) && etape(b) ? 'fleche' : 'aucune', route: 'angle' };
  return { page: { ...page, liens: [...page.liens, l] }, id: l.id };
}

// ---- zones autour de tout ce que porte la page
const MARGE_ZONE = { cote: 16, haut: 40 };
const autour = (r: Rect): Rect => ({ x: aimanter(r.x - MARGE_ZONE.cote), y: aimanter(r.y - MARGE_ZONE.haut), l: aimanter(r.l + 2 * MARGE_ZONE.cote), h: aimanter(r.h + MARGE_ZONE.haut + MARGE_ZONE.cote) });
const poserZone = (page: Page, id: string, r: Rect): Page => ({ ...page, schema: { ...page.schema, zones: page.schema.zones.map((z) => (z.id === id ? { ...z, ...r } : z)) } });

/** Nouvelle zone : autour de la sélection, sinon à une place libre de `vue`. */
export function ajouterZone(page: Page, ids: Set<string>, vue: Rect): { page: Page; id: string } {
  const formes = page.formes.filter((f) => ids.has(f.id));
  const noeuds = page.schema.noeuds.filter((n) => ids.has(n.id) && !hoteDe(page.schema, n)).map((n) => n.id);
  const schema = nouvelleZone(page.schema, placeLibre(page, vue, 400, 240, true), noeuds);
  const z = schema.zones[schema.zones.length - 1];
  const suite = { ...page, schema };
  if (!formes.length) return { page: suite, id: z.id };
  return { page: poserZone(suite, z.id, cadre([...(noeuds.length ? [z] : []), autour(cadre(formes)!)])!), id: z.id };
}

/** Ramène une zone à ses équipements et aux formes posées dedans. */
export function ajuster(page: Page, id: string): Page {
  const z = page.schema.zones.find((x) => x.id === id);
  if (!z) return page;
  const r = cadreZone(page.schema, z);
  const formes = page.formes.filter((f) => inclus(f, r));
  if (!formes.length) return { ...page, schema: ajusterZone(page.schema, id) };
  const schema = membres(page.schema, id).length ? ajusterZone(page.schema, id) : null;
  return poserZone(page, id, cadre([...(schema ? [schema.zones.find((x) => x.id === id)!] : []), autour(cadre(formes)!)])!);
}

/** Première place libre dans ce qu'on voit, sinon sous le dessin. */
export function placeLibre(page: Page, vue: Rect, l: number, h: number, horsZones = false): Point {
  const s = page.schema;
  const zones = [...s.zones.map((z) => cadreZone(s, z)), ...page.formes.filter((f) => gabarit(f.type).conteneur)];
  const pris: Rect[] = [
    ...page.formes.filter((f) => !gabarit(f.type).conteneur),
    ...s.noeuds.filter((n) => !hoteDe(s, n)).map((n) => cadreNoeud(n, s)),
    // le titre d'une zone ne se recouvre pas ; son intérieur accueille ce qu'on y pose
    ...zones.map((z) => (horsZones ? z : { ...z, h: 28 })),
  ];
  const e = 2 * PAS;
  const libre = (x: number, y: number) => pris.every((r) => x >= r.x + r.l + e || r.x >= x + l + e || y >= r.y + r.h + e || r.y >= y + h + e);
  const [x0, y0] = [aimanter(vue.x + 24), aimanter(vue.y + 24)];
  for (let y = y0; y + h <= vue.y + vue.h; y += 3 * PAS) {
    for (let x = x0; x + l <= vue.x + vue.l; x += 3 * PAS) if (libre(x, y)) return { x, y };
  }
  const c = cadre([...pris, ...zones]);
  return c ? { x: aimanter(c.x), y: aimanter(c.y + c.h) + 3 * PAS } : { x: x0, y: y0 };
}

// ---- copier / coller
export interface Copie { formes: Forme[]; liens: Lien[]; reseau: CopieReseau; zones: Zone[]; vlans: Vlan[] }

/** Copie de la sélection et du contenu de ses zones ; les liaisons entre éléments copiés suivent. */
export function copier(page: Page, ids: Set<string>): Copie {
  const s = page.schema;
  const pris = contenu(page, ids);
  const reseau = copierNoeuds(s, [...pris]);
  const copies = new Set([...page.formes.filter((f) => pris.has(f.id)), ...reseau.noeuds].map((x) => x.id));
  const cites = new Set([...reseau.noeuds, ...reseau.liens].flatMap((x) => x.vlans));
  return {
    formes: page.formes.filter((f) => pris.has(f.id)),
    liens: page.liens.filter((l) => [l.a, l.b].every((b) => !attache(b) || copies.has(b.forme)) && (pris.has(l.id) || (attache(l.a) && attache(l.b)))),
    reseau,
    zones: s.zones.filter((z) => pris.has(z.id)),
    vlans: s.vlans.filter((v) => cites.has(v.numero)),
  };
}
export const copieVide = (c: Copie) => !c.formes.length && !c.liens.length && !c.reseau.noeuds.length && !c.zones.length;

/** Colle une copie, avec de nouveaux identifiants ; rend la page et ce qui vient d'y être posé. */
export function coller(page: Page, c: Copie, decalage = 16): { page: Page; ids: Set<string> } {
  const noms = new Map<string, string>();
  const nouveau = (cle: string) => noms.get(cle) ?? (noms.set(cle, nouvelId()), noms.get(cle)!);
  const r = collerNoeuds(page.schema, c.reseau, decalage);
  r.nouveaux.forEach((id, ancien) => noms.set(ancien, id));
  const plus = <T extends Point>(p: T): T => ({ ...p, x: p.x + decalage, y: p.y + decalage });
  const formes = c.formes.map((f) => ({ ...plus(f), id: nouveau(f.id), groupe: f.groupe && nouveau(f.groupe) }));
  const bout = (b: Bout): Bout => (attache(b) ? { ...b, forme: nouveau(b.forme) } : plus(b));
  const liens = c.liens.map((l) => ({ ...l, id: nouvelId(), a: bout(l.a), b: bout(l.b) }));
  const zones = c.zones.map((z) => ({ ...plus(z), id: nouveau(z.id), nom: z.nom && `${z.nom} (copie)` }));
  // la copie d'un équipement va dans la copie de sa zone
  const rangs = new Map(c.reseau.noeuds.filter((n) => n.zone && noms.has(n.zone)).map((n) => [noms.get(n.id)!, noms.get(n.zone!)!]));
  const schema: Schema = {
    ...r.schema,
    noeuds: rangs.size ? r.schema.noeuds.map((n) => (rangs.has(n.id) ? { ...n, zone: rangs.get(n.id)! } : n)) : r.schema.noeuds,
    zones: [...r.schema.zones, ...zones],
    // collés dans une autre page, les VLAN cités y sont déclarés
    vlans: [...r.schema.vlans, ...c.vlans.filter((v) => !r.schema.vlans.some((x) => x.numero === v.numero)).map((v) => ({ ...v, id: nouvelId() }))],
  };
  return { page: { ...page, formes: [...page.formes, ...formes], liens: [...page.liens, ...liens], schema }, ids: new Set([...formes, ...liens, ...zones].map((x) => x.id).concat(r.ids)) };
}

export type Alignement = 'gauche' | 'centre' | 'droite' | 'haut' | 'milieu' | 'bas' | 'repartir-h' | 'repartir-v';
/** Ce qui s'aligne dans la sélection : formes et équipements (une machine virtuelle suit son serveur). */
export const alignables = (page: Page, ids: Set<string>) => {
  const ou = places(page);
  return [...page.formes, ...page.schema.noeuds.filter((n) => !hoteDe(page.schema, n))].filter((x) => ids.has(x.id)).map((x) => ({ id: x.id, ...ou.get(x.id)! }));
};
export function aligner(page: Page, ids: Set<string>, mode: Alignement): Page {
  const choix = alignables(page, ids).map(({ id, x, y, l, h }) => ({ id, x, y, l, h }));
  const c = cadre(choix);
  if (!c || choix.length < 2) return page;
  const vers = new Map<string, Point>();
  if (mode === 'repartir-h' || mode === 'repartir-v') {
    const [axe, taille] = mode === 'repartir-h' ? (['x', 'l'] as const) : (['y', 'h'] as const);
    const ordre = [...choix].sort((a, b) => a[axe] - b[axe]);
    const ecart = (c[taille] - ordre.reduce((s, f) => s + f[taille], 0)) / (ordre.length - 1);
    let v = c[axe];
    for (const f of ordre) {
      vers.set(f.id, { x: f.x, y: f.y, [axe]: Math.round(v) });
      v += f[taille] + ecart;
    }
  } else {
    for (const f of choix) {
      const x = mode === 'gauche' ? c.x : mode === 'droite' ? c.x + c.l - f.l : mode === 'centre' ? c.x + (c.l - f.l) / 2 : f.x;
      const y = mode === 'haut' ? c.y : mode === 'bas' ? c.y + c.h - f.h : mode === 'milieu' ? c.y + (c.h - f.h) / 2 : f.y;
      vers.set(f.id, { x: Math.round(x), y: Math.round(y) });
    }
  }
  const poser = <T extends { id: string }>(x: T): T => ({ ...x, ...vers.get(x.id) });
  return { ...page, formes: page.formes.map(poser), schema: { ...page.schema, noeuds: page.schema.noeuds.map(poser) } };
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
