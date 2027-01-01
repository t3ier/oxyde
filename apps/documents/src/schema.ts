// Schéma réseau d'un client (format 2) : logique pure. Plan libre : équipements reliés deux à deux,
// rangés dans des zones qui s'agrandissent pour leur contenu ; VLAN déclarés une fois et cités par
// numéro. Le dessin est fait par `schemaRendu.tsx`, pour l'écran comme pour l'export.
import type { NomIcone } from './composants/Icone';
import { nouvelId } from './identifiant';
import { BOITE, miseEnBoite, largeurTexte, type Mise } from './plan';

export { BOITE };

/** Type d'un équipement (« Type » à l'écran ; `genre` dans les fichiers). `vm` : machine virtuelle, dans la boîte du serveur qui la porte. */
export type Genre = 'internet' | 'box' | 'routeur' | 'parefeu' | 'switch' | 'wifi' | 'serveur' | 'vm' | 'nas' | 'poste' | 'imprimante' | 'telephone' | 'camera' | 'onduleur' | 'autre';
/** Rôle réseau d'un équipement, écrit en pastille dans sa boîte. */
export type Badge = 'passerelle' | 'dhcp' | 'dns' | 'ad' | 'sauvegarde';
/** Type d'une liaison : il fixe son trait (couleur, épaisseur, tirets : `schemaRendu.tsx`). */
export type TypeLien = 'cuivre' | 'fibre' | 'agregat' | 'wifi' | 'wan' | 'vpn' | 'virtuel';
/** Nature d'une zone de sécurité : elle fixe sa teinte. `libre` : zone sans nature (site, baie…). */
export type GenreZone = 'lan' | 'serveurs' | 'dmz' | 'wan' | 'invites' | 'gestion' | 'libre';

export interface Noeud {
  id: string;
  genre: Genre;
  nom: string;
  /** Rôle en quelques mots (« Cœur de réseau », « Contrôleur principal ») : première ligne sous le nom. */
  role: string;
  modele: string;
  ip: string;
  mac: string;
  /** Numéros des VLAN de l'équipement (déclarés dans `Schema.vlans`, sinon un avertissement le dit). */
  vlans: number[];
  badges: Badge[];
  /** Coin haut gauche de la boîte. Pour une VM dans un serveur : place de repli seulement (elle est dessinée dans la boîte du serveur). */
  x: number;
  y: number;
  /** Machine virtuelle : id du serveur qui la porte (dessinée dans sa boîte, sans liaison). Absent : boîte libre. */
  hote?: string;
  /** Zone qui contient l'équipement : elle s'agrandit pour lui et l'emmène quand on la déplace. */
  zone?: string;
}
export interface Lien {
  id: string;
  a: string;
  portA: string;
  b: string;
  portB: string;
  type: TypeLien;
  /** Texte facultatif écrit au milieu du trait (« 1 Gbit/s », « Lien opérateur »). */
  etiquette: string;
  /** VLAN qui passent par la liaison (trunk). */
  vlans: number[];
}
export interface Zone {
  id: string;
  nom: string;
  genre: GenreZone;
  /** Rectangle posé à la main ; la zone affichée l'agrandit au besoin pour tout son contenu (`cadreZone`). */
  x: number;
  y: number;
  l: number;
  h: number;
}
/** Un VLAN déclaré : numéro (1 à 4094), nom, couleur prise dans la palette (1 à `COULEURS_VLAN.length`). */
export interface Vlan {
  id: string;
  numero: number;
  nom: string;
  couleur: number;
}
export interface Schema {
  format: 2;
  /** D'où vient cette version : « Version du … » ou « Saisie ». */
  origine: string;
  noeuds: Noeud[];
  liens: Lien[];
  zones: Zone[];
  vlans: Vlan[];
}

/** Types d'équipement avec leur icône, dans l'ordre du menu. */
export const GENRES: { id: Genre; libelle: string; icone: NomIcone }[] = [
  { id: 'internet', libelle: 'Internet', icone: 'internet' },
  { id: 'box', libelle: 'Box Internet', icone: 'box' },
  { id: 'routeur', libelle: 'Routeur', icone: 'routeur' },
  { id: 'parefeu', libelle: 'Pare-feu', icone: 'parefeu' },
  { id: 'switch', libelle: 'Switch', icone: 'switch' },
  { id: 'wifi', libelle: 'Borne Wi-Fi', icone: 'wifi' },
  { id: 'serveur', libelle: 'Serveur', icone: 'serveur' },
  { id: 'vm', libelle: 'Machine virtuelle', icone: 'machine-virtuelle' },
  { id: 'nas', libelle: 'NAS', icone: 'nas' },
  { id: 'poste', libelle: 'Poste', icone: 'poste' },
  { id: 'imprimante', libelle: 'Imprimante', icone: 'imprimante' },
  { id: 'telephone', libelle: 'Téléphone', icone: 'telephone' },
  { id: 'camera', libelle: 'Caméra', icone: 'camera' },
  { id: 'onduleur', libelle: 'Onduleur', icone: 'onduleur' },
  { id: 'autre', libelle: 'Autre', icone: 'equipement' },
];
export const genre = (id: Genre) => GENRES.find((g) => g.id === id) ?? GENRES.find((g) => g.id === 'autre')!;

export const BADGES: { id: Badge; libelle: string; court: string }[] = [
  { id: 'passerelle', libelle: 'Passerelle', court: 'Passerelle' },
  { id: 'dhcp', libelle: 'Serveur DHCP', court: 'DHCP' },
  { id: 'dns', libelle: 'Serveur DNS', court: 'DNS' },
  { id: 'ad', libelle: 'Contrôleur de domaine', court: 'AD' },
  { id: 'sauvegarde', libelle: 'Sauvegarde', court: 'Sauvegarde' },
];
export const TYPES_LIEN: { id: TypeLien; libelle: string }[] = [
  { id: 'cuivre', libelle: 'Cuivre' },
  { id: 'fibre', libelle: 'Fibre' },
  { id: 'agregat', libelle: 'Agrégat de liens' },
  { id: 'wifi', libelle: 'Wi-Fi' },
  { id: 'wan', libelle: 'WAN / Internet' },
  { id: 'vpn', libelle: 'VPN' },
  { id: 'virtuel', libelle: 'Virtuel' },
];
export const GENRES_ZONE: { id: GenreZone; libelle: string }[] = [
  { id: 'lan', libelle: 'LAN' },
  { id: 'serveurs', libelle: 'Serveurs' },
  { id: 'dmz', libelle: 'DMZ' },
  { id: 'wan', libelle: 'WAN' },
  { id: 'invites', libelle: 'Invités' },
  { id: 'gestion', libelle: 'Gestion' },
  { id: 'libre', libelle: 'Libre (sans nature)' },
];
/** Couleurs proposées pour un VLAN, dans l'ordre : leur jeton est `--uc-schema-vlan-<n>` (n = rang + 1). */
export const COULEURS_VLAN = ['Bleu', 'Vert', 'Violet', 'Rouge', 'Sarcelle', 'Brun', 'Rose', 'Ardoise'];
/** Liaisons physiques entre deux prises : ports attendus aux deux bouts. */
const AVEC_PORTS: TypeLien[] = ['cuivre', 'fibre', 'agregat'];

/** Limites du plan (coin haut gauche `x`, `y` ; coin bas droit `l`, `h`) : assez loin pour ne jamais gêner. */
export const PLAN = { x: -12000, y: -12000, l: 12000, h: 12000 };
export const PAS = 8;
const ZONE_MIN = { l: 120, h: 80 };
/** Bandeau du titre d'une zone, et marges autour de son contenu (une zone s'agrandit pour lui). */
export const ZONE_BANDEAU = 28;
const ZONE_MARGE = { cote: 16, haut: ZONE_BANDEAU + 12, bas: 16 };

export const vide = (): Schema => ({ format: 2, origine: 'Saisie', noeuds: [], liens: [], zones: [], vlans: [] });

const aimanter = (v: number) => Math.round(v / PAS) * PAS;
const entre = (v: number, min: number, max: number) => Math.min(Math.max(v, min), max);
/** Position d'une boîte (de taille `t`, ordinaire par défaut) ramenée sur la grille et dans le plan. */
export const placer = (x: number, y: number, t: { l: number; h: number } = BOITE) => ({ x: entre(aimanter(x), PLAN.x, PLAN.l - t.l), y: entre(aimanter(y), PLAN.y, PLAN.h - t.h) });

// ---- zoom du plan (jamais enregistré dans le schéma)
export const ZOOM_MIN = 0.25;
export const ZOOM_MAX = 3;
/** Crans des boutons « − » et « + » et des raccourcis. */
export const CRANS_ZOOM = [0.25, 0.33, 0.5, 0.67, 0.75, 0.9, 1, 1.1, 1.25, 1.5, 1.75, 2, 2.5, 3];
/** Le zoom ramené dans la plage permise. */
export const bornerZoom = (z: number) => entre(Number.isFinite(z) ? z : 1, ZOOM_MIN, ZOOM_MAX);
/** Le cran suivant (`sens` 1) ou précédent (-1) ; sur place si l'on est au bout. */
export function cranDeZoom(z: number, sens: 1 | -1): number {
  const e = 1e-6;
  const cran = sens > 0 ? CRANS_ZOOM.find((c) => c > z + e) : [...CRANS_ZOOM].reverse().find((c) => c < z - e);
  return bornerZoom(cran ?? z);
}
/** Le zoom qui fait tenir un contenu de `contenu` (plan) dans une fenêtre de `fenetre` (écran), marge `marge` comprise ; jamais au-delà de 100 %. */
export function zoomAjuste(fenetre: { l: number; h: number }, contenu: { l: number; h: number }, marge = 16): number {
  if (contenu.l <= 0 || contenu.h <= 0) return 1;
  return bornerZoom(Math.min(1, (fenetre.l - 2 * marge) / contenu.l, (fenetre.h - 2 * marge) / contenu.h));
}
/** Défilement qui garde le même point du plan sous le pointeur quand le zoom passe de `avant` à `apres` (`defilement` : celui d'avant). */
export function defilementApresZoom(avant: number, apres: number, defilement: { x: number; y: number }, pointeur: { x: number; y: number }): { x: number; y: number } {
  const [px, py] = [(defilement.x + pointeur.x) / avant, (defilement.y + pointeur.y) / avant];
  return { x: Math.max(0, px * apres - pointeur.x), y: Math.max(0, py * apres - pointeur.y) };
}

/** Nom d'une version : `AAAAMMJJ-HHMMSS`, heure du poste (le seul que l'hôte accepte). */
export function nomVersion(d: Date): string {
  const p = (n: number, taille = 2) => String(n).padStart(taille, '0');
  return `${p(d.getFullYear(), 4)}${p(d.getMonth() + 1)}${p(d.getDate())}-${p(d.getHours())}${p(d.getMinutes())}${p(d.getSeconds())}`;
}
/** « 27 nov. 2026, 10:15 » d'un nom de version. */
export function dateVersion(version: string): string {
  const [, a, m, j, h, min] = /^(\d{4})(\d\d)(\d\d)-(\d\d)(\d\d)/.exec(version) ?? [];
  if (!a) return version;
  return new Date(+a, +m - 1, +j, +h, +min).toLocaleString('fr-FR', { day: 'numeric', month: 'short', year: 'numeric', hour: '2-digit', minute: '2-digit' });
}

// ---- relecture
const texte = (v: unknown) => (typeof v === 'string' ? v : '');
const nombre = (v: unknown, defaut = 0) => (typeof v === 'number' && Number.isFinite(v) ? v : defaut);
const numeroValide = (n: number) => Number.isInteger(n) && n >= 1 && n <= 4094;
const numeros = (v: unknown) => (Array.isArray(v) ? [...new Set(v.filter((n): n is number => typeof n === 'number' && Number.isInteger(n)))] : []);
const parmi = <T extends string>(v: unknown, liste: readonly { id: T }[], defaut: T): T => (liste.some((x) => x.id === v) ? (v as T) : defaut);

/**
 * Les numéros de VLAN d'un texte libre (« 10, 20 », « VLAN 30 / 40 ») et ce qui n'en est pas un
 * (« trunk », « 10-20 ») : rien ne se perd. Un numéro va de 1 à 4094.
 */
function lireNumerosVlan(t: string): { numeros: number[]; reste: string } {
  const morceaux = t.replace(/\bvlan\b/gi, ' ').split(/[\s,;/]+/).filter(Boolean);
  const nums: number[] = [];
  const reste: string[] = [];
  for (const m of morceaux) {
    const n = /^\d{1,4}$/.test(m) ? Number(m) : NaN;
    if (numeroValide(n)) {
      if (!nums.includes(n)) nums.push(n);
    } else reste.push(m);
  }
  return { numeros: nums, reste: reste.join(', ') };
}

/**
 * Un schéma relu du disque, au format 2 quel que soit son format (relire deux fois ne change rien).
 * Champs absents : valeurs par défaut. **Format 1** (sans `format`, ou 1), sans perte : le texte
 * `vlan` d'un équipement devient des numéros, chacun déclaré une fois (id `vlan-<n>`, sans nom) et
 * le reste va dans son rôle ; une liaison devient « Cuivre » ; une zone devient « Libre » et contient
 * les équipements dont le centre y était (la plus petite, s'il y en a plusieurs) ; les VM reliées à
 * leur serveur y sont rangées (`rattacherVms`).
 */
export function relire(brut: unknown): Schema {
  const s = (brut ?? {}) as Record<string, unknown>;
  const format1 = s.format !== 2;
  const restes = new Map<string, string>();
  const tous = new Set<number>();
  const noeuds = (Array.isArray(s.noeuds) ? s.noeuds : []).map((x): Noeud => {
    const n = (x ?? {}) as Record<string, unknown>;
    const id = texte(n.id);
    let vlans = numeros(n.vlans);
    let role = texte(n.role);
    if (format1 || typeof n.vlan === 'string') {
      const lu = lireNumerosVlan(texte(n.vlan));
      vlans = [...new Set([...vlans, ...lu.numeros])];
      if (lu.reste) restes.set(id, lu.reste);
    }
    if (restes.has(id)) role = [role, `VLAN ${restes.get(id)}`].filter(Boolean).join(' · ');
    vlans.forEach((v) => tous.add(v));
    const noeud: Noeud = {
      id,
      genre: parmi(n.genre, GENRES, 'autre'),
      nom: texte(n.nom),
      role,
      modele: texte(n.modele),
      ip: texte(n.ip),
      mac: texte(n.mac),
      vlans,
      badges: Array.isArray(n.badges) ? BADGES.map((b) => b.id).filter((b) => (n.badges as unknown[]).includes(b)) : [],
      x: nombre(n.x),
      y: nombre(n.y),
    };
    if (typeof n.hote === 'string') noeud.hote = n.hote;
    if (!format1 && typeof n.zone === 'string') noeud.zone = n.zone;
    return noeud;
  });
  const liens = (Array.isArray(s.liens) ? s.liens : []).map((x): Lien => {
    const l = (x ?? {}) as Record<string, unknown>;
    return { id: texte(l.id), a: texte(l.a), portA: texte(l.portA), b: texte(l.b), portB: texte(l.portB), type: parmi(l.type, TYPES_LIEN, 'cuivre'), etiquette: texte(l.etiquette), vlans: numeros(l.vlans) };
  });
  const zones = (Array.isArray(s.zones) ? s.zones : []).map((x): Zone => {
    const z = (x ?? {}) as Record<string, unknown>;
    return { id: texte(z.id), nom: texte(z.nom), genre: parmi(z.genre, GENRES_ZONE, 'libre'), x: nombre(z.x), y: nombre(z.y), l: nombre(z.l, ZONE_MIN.l), h: nombre(z.h, ZONE_MIN.h) };
  });
  let vlans: Vlan[] = (Array.isArray(s.vlans) ? s.vlans : []).map((x) => {
    const v = (x ?? {}) as Record<string, unknown>;
    return { id: texte(v.id) || nouvelId(), numero: nombre(v.numero), nom: texte(v.nom), couleur: entre(Math.round(nombre(v.couleur, 1)), 1, COULEURS_VLAN.length) };
  });
  if (format1) {
    // chaque numéro cité est déclaré une fois, avec un identifiant stable (relire deux fois donne le même schéma)
    const declares = new Set(vlans.map((v) => v.numero));
    const nouveaux = [...tous].filter((n) => !declares.has(n)).sort((a, b) => a - b);
    vlans = [...vlans, ...nouveaux.map((numero, i) => ({ id: `vlan-${numero}`, numero, nom: '', couleur: ((vlans.length + i) % COULEURS_VLAN.length) + 1 }))];
  }
  const ids = new Set(zones.map((z) => z.id));
  let schema = rattacherVms({ format: 2, origine: texte(s.origine) || 'Saisie', noeuds: noeuds.map((n) => (n.zone && !ids.has(n.zone) ? sansZone(n) : n)), liens, zones, vlans });
  if (format1 && zones.length) schema = affecterZones(schema, schema.noeuds.map((n) => n.id));
  return schema;
}
const sansZone = (n: Noeud): Noeud => {
  const { zone: _, ...reste } = n;
  return reste;
};

/**
 * Une VM sans `hote` reliée à un serveur est mise dans ce serveur et cette liaison retirée (la
 * première seulement). Une VM reliée à aucun serveur reste libre. Même schéma s'il n'y a rien à faire.
 */
function rattacherVms(s: Schema): Schema {
  const estServeur = (id: string) => s.noeuds.some((n) => n.id === id && n.genre === 'serveur');
  let liens = s.liens;
  let change = false;
  const noeuds = s.noeuds.map((n) => {
    if (n.genre !== 'vm' || n.hote) return n;
    const l = liens.find((x) => (x.a === n.id && estServeur(x.b)) || (x.b === n.id && estServeur(x.a)));
    if (!l) return n;
    liens = liens.filter((x) => x !== l);
    change = true;
    return { ...n, hote: l.a === n.id ? l.b : l.a };
  });
  return change ? { ...s, noeuds, liens } : s;
}

/** Nom d'un nouvel équipement de type `g` : son type, numéroté à partir du deuxième. */
function nomNouveau(s: Schema, g: Genre) {
  const numero = s.noeuds.filter((n) => n.genre === g).length;
  const libelle = genre(g).libelle;
  return numero ? `${libelle} ${numero + 1}` : libelle;
}
const noeudNeuf = (id: string, g: Genre, nom: string, p: { x: number; y: number }): Noeud => ({ id, genre: g, nom, role: '', modele: '', ip: '', mac: '', vlans: [], badges: [], ...p });

/** Nouvel équipement, posé vers `vers` sans jamais recouvrir un autre ; posé dans une zone, il en fait partie. */
export function ajouterNoeud(s: Schema, g: Genre, vers: { x: number; y: number }): Schema {
  let p = placer(vers.x, vers.y);
  // à droite du précédent, puis à la ligne : jamais deux boîtes l'une sur l'autre
  // borné : au bas du plan, plus aucune place libre ne se trouve et la boîte en recouvre une
  for (let essai = 0; essai < 200 && s.noeuds.some((n) => n.x === p.x && n.y === p.y); essai++) p = p.x < vers.x + 4 * (BOITE.l + 3 * PAS) ? placer(p.x + BOITE.l + 3 * PAS, p.y) : placer(vers.x, p.y + BOITE.h + 3 * PAS);
  const n = noeudNeuf(nouvelId(), g, nomNouveau(s, g), p);
  return affecterZones({ ...s, noeuds: [...s.noeuds, n] }, [n.id], s);
}

/** Type proposé pour une nouvelle liaison : WAN vers Internet, virtuel vers une machine virtuelle, sinon cuivre. */
function typePropose(a?: Noeud, b?: Noeud): TypeLien {
  const genres = [a?.genre, b?.genre];
  return genres.includes('internet') ? 'wan' : genres.includes('vm') ? 'virtuel' : 'cuivre';
}
/** Relie deux équipements ; rien si c'est le même, s'ils le sont déjà, ou entre une machine virtuelle et le serveur qui la porte (elle est dans sa boîte). */
export function relier(s: Schema, a: string, b: string): Schema {
  const [na, nb] = [s.noeuds.find((n) => n.id === a), s.noeuds.find((n) => n.id === b)];
  if ((na && hoteDe(s, na)?.id === b) || (nb && hoteDe(s, nb)?.id === a)) return s;
  if (a === b || s.liens.some((l) => (l.a === a && l.b === b) || (l.a === b && l.b === a))) return s;
  return { ...s, liens: [...s.liens, { id: nouvelId(), a, portA: '', b, portB: '', type: typePropose(na, nb), etiquette: '', vlans: [] }] };
}

/** Retire un équipement (et ses liaisons), une liaison ou une zone (son contenu reste). */
export function retirer(s: Schema, id: string): Schema {
  return {
    ...s,
    noeuds: s.noeuds.filter((n) => n.id !== id).map((n) => (n.zone === id ? sansZone(n) : n)),
    liens: s.liens.filter((l) => l.id !== id && l.a !== id && l.b !== id),
    zones: s.zones.filter((z) => z.id !== id),
  };
}

// ---- zones
type Rect = { x: number; y: number; l: number; h: number };
const chevauche = (a: Rect, b: Rect, marge: number) => a.x < b.x + b.l + marge && b.x < a.x + a.l + marge && a.y < b.y + b.h + marge && b.y < a.y + a.h + marge;
const contient = (r: Rect, p: { x: number; y: number }) => p.x >= r.x && p.x <= r.x + r.l && p.y >= r.y && p.y <= r.y + r.h;
/** Rectangle qui englobe des rectangles. */
const englobe = (rs: Rect[]): Rect => {
  const [x0, y0] = [Math.min(...rs.map((r) => r.x)), Math.min(...rs.map((r) => r.y))];
  return { x: x0, y: y0, l: Math.max(...rs.map((r) => r.x + r.l)) - x0, h: Math.max(...rs.map((r) => r.y + r.h)) - y0 };
};

/** Équipements d'une zone ; une VM dans un serveur suit son serveur, pas une zone. */
export function membres(s: Schema, zone: string): Noeud[] {
  return s.noeuds.filter((n) => n.zone === zone && !hoteDe(s, n));
}
/** Identifiants des équipements d'une zone. */
export const dansLaZone = (s: Schema, z: Zone): string[] => membres(s, z.id).map((n) => n.id);
/** Rectangle du contenu d'une zone, marges et bandeau du titre compris ; nul si elle est vide. */
function contenuZone(s: Schema, z: Zone): Rect | null {
  const m = membres(s, z.id);
  if (!m.length) return null;
  const r = englobe(m.map((n) => cadre(n, s)));
  return { x: r.x - ZONE_MARGE.cote, y: r.y - ZONE_MARGE.haut, l: r.l + 2 * ZONE_MARGE.cote, h: r.h + ZONE_MARGE.haut + ZONE_MARGE.bas };
}
/** Rectangle affiché d'une zone : celui posé à la main, agrandi pour son contenu et son nom (jamais plus petit que le contenu). */
export function cadreZone(s: Schema, z: Zone): Rect {
  const c = contenuZone(s, z);
  const r = c ? englobe([z, c]) : { x: z.x, y: z.y, l: z.l, h: z.h };
  return { ...r, l: Math.max(r.l, Math.ceil(largeurTexte(z.nom, 'nom') + 24)) };
}
/** Une zone ramenée à son contenu (« Ajuster au contenu ») ; vide, elle ne change pas. */
export function ajusterZone(s: Schema, id: string): Schema {
  const z = s.zones.find((x) => x.id === id);
  const c = z && contenuZone(s, z);
  if (!z || !c) return s;
  const r = { x: aimanter(c.x), y: aimanter(c.y), l: Math.max(ZONE_MIN.l, aimanter(c.l)), h: Math.max(ZONE_MIN.h, aimanter(c.h)) };
  return { ...s, zones: s.zones.map((x) => (x.id === id ? { ...x, ...r } : x)) };
}
/**
 * Range les équipements `ids` dans la plus petite zone dont le rectangle affiché dans `reference`
 * (le schéma d'avant le geste) contient le centre de leur boîte ; aucune sinon. Pas pour une VM dans un serveur.
 */
export function affecterZones(s: Schema, ids: string[], reference: Schema = s): Schema {
  const vises = new Set(ids);
  const rects = reference.zones.map((z) => ({ id: z.id, r: cadreZone(reference, z) })).sort((a, b) => a.r.l * a.r.h - b.r.l * b.r.h);
  let change = false;
  const noeuds = s.noeuds.map((n) => {
    if (!vises.has(n.id) || hoteDe(s, n)) return n;
    const zone = rects.find((z) => contient(z.r, centre(n, s)))?.id;
    if (zone === n.zone) return n;
    change = true;
    return zone ? { ...n, zone } : sansZone(n);
  });
  return change ? { ...s, noeuds } : s;
}
/** Met un équipement dans une zone (nulle : hors de toute zone). */
export function changerZone(s: Schema, id: string, zone: string | null): Schema {
  return { ...s, noeuds: s.noeuds.map((n) => (n.id !== id ? n : zone && s.zones.some((z) => z.id === zone) ? { ...n, zone } : sansZone(n))) };
}

/** Déplace une zone de (dx, dy) avec ses équipements (et les VM de ses serveurs). */
export function deplacerZone(s: Schema, id: string, dx: number, dy: number): Schema {
  const suivis = new Set(s.noeuds.filter((n) => n.zone === id).map((n) => n.id));
  return {
    ...s,
    zones: s.zones.map((z) => (z.id === id ? { ...z, x: entre(aimanter(z.x + dx), PLAN.x, PLAN.l - z.l), y: entre(aimanter(z.y + dy), PLAN.y, PLAN.h - z.h) } : z)),
    noeuds: s.noeuds.map((n) => {
      const h = hoteDe(s, n);
      if (!suivis.has(n.id) && !(h && suivis.has(h.id))) return n;
      return { ...n, ...placer(n.x + dx, n.y + dy, h ? taille(n) : taille(n, s)) };
    }),
  };
}

/** Change la taille posée à la main d'une zone par son coin bas droit. */
export function etirerZone(s: Schema, id: string, dl: number, dh: number): Schema {
  return { ...s, zones: s.zones.map((z) => (z.id === id ? { ...z, l: entre(aimanter(z.l + dl), ZONE_MIN.l, PLAN.l - z.x), h: entre(aimanter(z.h + dh), ZONE_MIN.h, PLAN.h - z.y) } : z)) };
}

const ZONE_NOUVELLE = { l: 400, h: 240 };

/**
 * Nouvelle zone. Avec des équipements choisis (`ids`), elle les entoure et les contient. Sinon elle se
 * pose à la première place libre à partir de `vers` (jamais sur une zone ni un équipement : elle
 * prendrait leurs membres) et n'en réaffecte aucun.
 */
export function ajouterZone(s: Schema, vers: { x: number; y: number }, ids: string[] = []): Schema {
  const id = nouvelId();
  const nom = `Zone ${s.zones.length + 1}`;
  const pris = s.noeuds.filter((n) => ids.includes(n.id) && !hoteDe(s, n));
  if (pris.length) {
    const zone: Zone = { id, nom, genre: 'libre', x: 0, y: 0, l: ZONE_MIN.l, h: ZONE_MIN.h };
    const suite = { ...s, zones: [...s.zones, zone], noeuds: s.noeuds.map((n) => (pris.includes(n) ? { ...n, zone: id } : n)) };
    return ajusterZone(suite, id);
  }
  const { l, h } = ZONE_NOUVELLE;
  const occupes: Rect[] = [...s.zones.map((z) => cadreZone(s, z)), ...s.noeuds.filter((n) => !hoteDe(s, n)).map((n) => cadre(n, s))];
  const libre = (x: number, y: number) => !occupes.some((r) => chevauche({ x, y, l, h }, r, 2 * PAS));
  const depart = { x: entre(aimanter(vers.x), PLAN.x, PLAN.l - l), y: entre(aimanter(vers.y), PLAN.y, PLAN.h - h) };
  let p = depart;
  // depuis la vue vers la droite puis vers le bas ; à défaut, tout le plan ; à défaut, la vue
  cherche: for (const [x0, y0] of [[depart.x, depart.y], [0, 0]]) {
    for (let y = y0; y + h <= PLAN.h; y += 5 * PAS) {
      for (let x = x0; x + l <= PLAN.l; x += 5 * PAS) {
        if (libre(x, y)) {
          p = { x, y };
          break cherche;
        }
      }
    }
  }
  return { ...s, zones: [...s.zones, { id, nom, genre: 'libre', x: p.x, y: p.y, l, h }] };
}

// ---- VLAN
/** Ajoute un VLAN : le premier multiple de 10 libre, la première couleur libre. */
export function ajouterVlan(s: Schema): Schema {
  const pris = new Set(s.vlans.map((v) => v.numero));
  let numero = 10;
  while (pris.has(numero)) numero += 10;
  const couleurs = new Set(s.vlans.map((v) => v.couleur));
  const couleur = COULEURS_VLAN.findIndex((_, i) => !couleurs.has(i + 1)) + 1 || (s.vlans.length % COULEURS_VLAN.length) + 1;
  return { ...s, vlans: [...s.vlans, { id: nouvelId(), numero, nom: '', couleur }] };
}
/** Change un VLAN ; un nouveau numéro est reporté sur ce qui citait l'ancien (sauf s'il est déjà celui d'un autre VLAN). */
export function changerVlan(s: Schema, id: string, champs: Partial<Omit<Vlan, 'id'>>): Schema {
  const v = s.vlans.find((x) => x.id === id);
  if (!v) return s;
  const suite = { ...s, vlans: s.vlans.map((x) => (x.id === id ? { ...x, ...champs } : x)) };
  const nouveau = champs.numero;
  if (nouveau === undefined || nouveau === v.numero || s.vlans.some((x) => x.id !== id && x.numero === v.numero) || s.vlans.some((x) => x.id !== id && x.numero === nouveau)) return suite;
  const remplacer = (liste: number[]) => (liste.includes(v.numero) ? [...new Set(liste.map((n) => (n === v.numero ? nouveau : n)))] : liste);
  return { ...suite, noeuds: suite.noeuds.map((n) => ({ ...n, vlans: remplacer(n.vlans) })), liens: suite.liens.map((l) => ({ ...l, vlans: remplacer(l.vlans) })) };
}
/** Retire la déclaration d'un VLAN ; ce qui le cite le garde (un avertissement le dit). */
export const retirerVlan = (s: Schema, id: string): Schema => ({ ...s, vlans: s.vlans.filter((v) => v.id !== id) });
/** VLAN d'un numéro, s'il est déclaré. */
export const vlanDe = (s: Schema, numero: number) => s.vlans.find((v) => v.numero === numero);
/** Déclare le VLAN `numero` (avec son nom, première couleur libre) s'il ne l'est pas encore ; sinon le schéma ne change pas. */
export function declarerVlan(s: Schema, numero: number, nom: string): Schema {
  if (vlanDe(s, numero)) return s;
  const propose = ajouterVlan(s).vlans.at(-1)!;
  return { ...s, vlans: [...s.vlans, { ...propose, numero, nom: nom.trim() }] };
}
/** Coche ou décoche un numéro de VLAN dans une liste (gardée dans l'ordre des numéros). */
export const basculerVlan = (liste: number[], numero: number): number[] => (liste.includes(numero) ? liste.filter((n) => n !== numero) : [...liste, numero].sort((a, b) => a - b));
/** Numéro proposé pour un VLAN de plus : le premier multiple de 10 ni déclaré ni cité. */
export function numeroVlanLibre(s: Schema): number {
  const pris = new Set([...s.vlans.map((v) => v.numero), ...s.noeuds.flatMap((n) => n.vlans), ...s.liens.flatMap((l) => l.vlans)]);
  let numero = 10;
  while (pris.has(numero)) numero += 10;
  return numero;
}

// ---- boîtes
/** Lignes sous le nom dans une boîte : rôle, adresse IP, modèle, si remplis. */
export const lignes = (n: Noeud) => [n.role.trim(), n.ip.trim(), n.modele.trim()].filter(Boolean);
/** Pastilles d'une boîte : ses VLAN (par numéro) puis ses rôles réseau. */
export const pastilles = (n: Noeud) => [...[...n.vlans].sort((a, b) => a - b).map((v) => `VLAN ${v}`), ...BADGES.filter((b) => n.badges.includes(b.id)).map((b) => b.court)];
/** Nom écrit dans la boîte : celui de l'équipement, ou son type s'il n'en a pas. */
export const nomAffiche = (n: Noeud) => n.nom.trim() || genre(n.genre).libelle;
/** Lignes d'une boîte libre, avec « Non rattachée » pour une VM hors de tout serveur. */
export const lignesDe = (s: Schema, n: Noeud) => (n.genre === 'vm' && !hoteDe(s, n) ? [...lignes(n), 'Non rattachée'] : lignes(n));
/** Lignes d'une VM dans son serveur : ses pastilles tiennent en une ligne (sa petite boîte n'en a pas). */
const lignesVm = (n: Noeud) => [...lignes(n), pastilles(n).join(' · ')].filter(Boolean);
/** Mise en boîte d'un équipement libre avec ses VM (un serveur grandit pour elles). */
const mise = (s: Schema, n: Noeud): Mise =>
  miseEnBoite(
    nomAffiche(n),
    lignesDe(s, n),
    machinesVirtuelles(s, n.id).map((v) => ({ nom: nomAffiche(v), lignes: lignesVm(v) })),
    pastilles(n),
  );
/** Taille de la boîte d'un équipement et son texte coupé en lignes. Avec `s` : un serveur compte ses VM, une VM a sa petite boîte. */
export function taille(n: Noeud, s?: Schema): Mise {
  if (!s) return miseEnBoite(nomAffiche(n), lignes(n), [], pastilles(n));
  const h = hoteDe(s, n);
  if (!h) return mise(s, n);
  const m = mise(s, h).vms[machinesVirtuelles(s, h.id).findIndex((v) => v.id === n.id)];
  return { l: m.l, h: m.h, nom: m.nom, lignes: m.lignes, vms: [], pastilles: [] };
}
/** Rectangle d'un équipement sur le plan (une VM : dans la boîte de son serveur). */
export function cadre(n: Noeud, s: Schema): Rect {
  const h = hoteDe(s, n);
  if (!h) {
    const t = taille(n, s);
    return { x: n.x, y: n.y, l: t.l, h: t.h };
  }
  const m = mise(s, h).vms[machinesVirtuelles(s, h.id).findIndex((v) => v.id === n.id)];
  return { x: h.x + m.x, y: h.y + m.y, l: m.l, h: m.h };
}
/** Centre de la boîte d'un équipement : les liaisons y aboutissent (avec `s`, vraie place d'une VM et vraie taille d'un serveur). */
export function centre(n: Noeud, s?: Schema) {
  const c = s ? cadre(n, s) : { x: n.x, y: n.y, ...taille(n) };
  return { x: c.x + c.l / 2, y: c.y + c.h / 2 };
}

// ---- machines virtuelles
/** Serveurs du schéma, seuls à pouvoir porter une VM. */
export const serveurs = (s: Schema) => s.noeuds.filter((n) => n.genre === 'serveur');
/** Serveur qui porte une VM (`hote`), s'il est dans le schéma ; sinon rien. */
export function hoteDe(s: Schema, n: Noeud): Noeud | undefined {
  if (n.genre !== 'vm' || !n.hote || n.hote === n.id) return undefined;
  return s.noeuds.find((x) => x.id === n.hote && x.genre === 'serveur');
}
/** VM d'un serveur, dans l'ordre du schéma (celui de leur empilement). */
export function machinesVirtuelles(s: Schema, serveur: string): Noeud[] {
  return s.noeuds.filter((n) => n.genre === 'vm' && n.hote === serveur && hoteDe(s, n));
}
/** Place d'une VM sortie de son serveur : sous lui, la n-ième à droite des autres. */
const sousLeServeur = (s: Schema, srv: Noeud, rang: number) => placer(srv.x + rang * (BOITE.l + 3 * PAS), srv.y + taille(srv, s).h + 5 * PAS);
/** Nouvelle VM dans la boîte de son serveur (à la suite des autres) ; rien si ce n'est pas un serveur du schéma. */
export function ajouterVm(s: Schema, serveur: string): Schema {
  const srv = s.noeuds.find((n) => n.id === serveur && n.genre === 'serveur');
  if (!srv) return s;
  const vm: Noeud = { ...noeudNeuf(nouvelId(), 'vm', nomNouveau(s, 'vm'), sousLeServeur(s, srv, machinesVirtuelles(s, srv.id).length)), hote: srv.id };
  const suite = { ...s, noeuds: [...s.noeuds, vm] };
  return { ...suite, noeuds: suite.noeuds.map((n) => (n.id === srv.id ? { ...n, ...placer(n.x, n.y, taille(n, suite)) } : n)) };
}
/** Met une VM dans un autre serveur, ou l'en sort (nul : boîte libre sous son ancien serveur). Une liaison directe avec son nouveau serveur est retirée. */
export function changerHote(s: Schema, vm: string, serveur: string | null): Schema {
  const n = s.noeuds.find((x) => x.id === vm && x.genre === 'vm');
  if (!n) return s;
  const ancien = hoteDe(s, n);
  if (serveur) {
    if (ancien?.id === serveur || !s.noeuds.some((x) => x.id === serveur && x.genre === 'serveur')) return s;
    const suite = { ...s, noeuds: s.noeuds.map((x) => (x.id === vm ? { ...x, hote: serveur } : x)), liens: s.liens.filter((l) => !((l.a === vm && l.b === serveur) || (l.b === vm && l.a === serveur))) };
    return { ...suite, noeuds: suite.noeuds.map((x) => (x.id === serveur ? { ...x, ...placer(x.x, x.y, taille(x, suite)) } : x)) };
  }
  if (!ancien && !n.hote) return s;
  return liberer(s, [vm]);
}
/** Sort des VM de leur serveur : boîtes libres sous lui, côte à côte (dans sa zone). */
function liberer(s: Schema, ids: string[]): Schema {
  const places = new Map<string, { x: number; y: number; zone?: string }>();
  const rangs = new Map<string, number>();
  for (const n of s.noeuds) {
    if (!ids.includes(n.id)) continue;
    const h = hoteDe(s, n);
    if (!h) continue;
    const rang = rangs.get(h.id) ?? 0;
    rangs.set(h.id, rang + 1);
    places.set(n.id, { ...sousLeServeur({ ...s, noeuds: s.noeuds.filter((x) => !ids.includes(x.id)) }, h, rang), ...(h.zone ? { zone: h.zone } : {}) });
  }
  return {
    ...s,
    noeuds: s.noeuds.map((n) => {
      if (!ids.includes(n.id)) return n;
      const { hote: _, ...libre } = n;
      return { ...libre, ...(places.get(n.id) ?? {}) };
    }),
  };
}
/** Change le type d'un équipement ; une VM qui n'en est plus une sort de son serveur, un serveur qui n'en est plus un libère ses VM. */
export function changerGenre(s: Schema, id: string, g: Genre): Schema {
  const n = s.noeuds.find((x) => x.id === id);
  if (!n || n.genre === g) return s;
  const sorties = n.genre === 'vm' ? [id] : n.genre === 'serveur' ? machinesVirtuelles(s, id).map((v) => v.id) : [];
  const suite = sorties.length ? liberer(s, sorties) : s;
  return { ...suite, noeuds: suite.noeuds.map((x) => (x.id === id ? { ...x, genre: g } : x)) };
}
/** Supprime un élément ; un serveur emmène ses VM (et leurs liaisons). */
export function supprimerElement(s: Schema, id: string): Schema {
  const n = s.noeuds.find((x) => x.id === id);
  const vm = n?.genre === 'serveur' ? machinesVirtuelles(s, id).map((m) => m.id) : [];
  return [id, ...vm].reduce(retirer, s);
}

// ---- sélection de plusieurs équipements (jamais enregistrée)
/**
 * Déplace les équipements `ids` ensemble de (dx, dy) : le groupe reste entier dans le plan, chacun
 * sur la grille. Une VM dans un serveur ne bouge pas seule : son serveur bouge et elle le suit.
 */
export function deplacerNoeuds(s: Schema, ids: string[], dx: number, dy: number): Schema {
  const vises = new Set(ids.map((id) => {
    const n = s.noeuds.find((x) => x.id === id);
    return (n && hoteDe(s, n)?.id) ?? id;
  }));
  const groupe = s.noeuds.filter((n) => vises.has(n.id) && !hoteDe(s, n));
  if (!groupe.length) return s;
  const cadres = groupe.map((n) => cadre(n, s));
  const [x0, y0] = [Math.min(...cadres.map((c) => c.x)), Math.min(...cadres.map((c) => c.y))];
  const [x1, y1] = [Math.max(...cadres.map((c) => c.x + c.l)), Math.max(...cadres.map((c) => c.y + c.h))];
  const [ddx, ddy] = [entre(aimanter(dx), PLAN.x - x0, Math.max(0, PLAN.l - x1)), entre(aimanter(dy), PLAN.y - y0, Math.max(0, PLAN.h - y1))];
  const bougent = new Set(groupe.map((n) => n.id));
  return {
    ...s,
    noeuds: s.noeuds.map((n) => {
      // le même écart pour tous : un alignement fin survit au déplacement
      if (bougent.has(n.id)) return { ...n, x: n.x + ddx, y: n.y + ddy };
      // place de repli d'une machine virtuelle : elle suit son serveur
      const h = hoteDe(s, n);
      return h && bougent.has(h.id) ? { ...n, ...placer(n.x + ddx, n.y + ddy, taille(n)) } : n;
    }),
  };
}
/** Équipements dont la boîte touche le rectangle `r` (sélection à la souris), hors VM dans un serveur. */
export function dansLeCadre(s: Schema, r: Rect): string[] {
  return s.noeuds.filter((n) => !hoteDe(s, n) && chevauche(r, cadre(n, s), 0)).map((n) => n.id);
}
/** VM qui partent avec les serveurs `ids` sans être elles-mêmes dans `ids`. */
export function vmsEmportees(s: Schema, ids: string[]): Noeud[] {
  const vus = new Set(ids);
  return s.noeuds.filter((n) => vus.has(n.id) && n.genre === 'serveur').flatMap((n) => machinesVirtuelles(s, n.id)).filter((vm, i, toutes) => !vus.has(vm.id) && toutes.findIndex((x) => x.id === vm.id) === i);
}
/** Supprime plusieurs équipements (avec leurs liaisons et les VM des serveurs). */
export function supprimerNoeuds(s: Schema, ids: string[]): Schema {
  return ids.reduce(supprimerElement, s);
}

// ---- copier / coller (presse-papiers propre à l'éditeur, en mémoire)
/** Ce que Ctrl+C retient : les équipements et les liaisons à recréer. */
export interface Copie {
  noeuds: Noeud[];
  liens: Lien[];
}
/**
 * Copie des équipements `ids`, avec les VM des serveurs copiés et les liaisons entre eux. Une VM
 * copiée sans son serveur garde son `hote`. Les liaisons vers un équipement non copié sont ignorées.
 */
export function copier(s: Schema, ids: string[]): Copie {
  const vus = new Set(ids);
  for (const n of s.noeuds) if (vus.has(n.id) && n.genre === 'serveur') for (const v of machinesVirtuelles(s, n.id)) vus.add(v.id);
  const noeuds = s.noeuds.filter((n) => vus.has(n.id));
  const liens = s.liens.filter((l) => vus.has(l.a) && vus.has(l.b));
  return structuredClone({ noeuds, liens });
}
/** Suffixe du nom d'un équipement collé. */
export const SUFFIXE_COPIE = ' (copie)';
/**
 * Colle une copie : nouveaux identifiants, noms suffixés, décalage de `decalage` ; liaisons recréées
 * entre les copies. Une VM va dans la copie de son serveur, ou seule dans son serveur d'origine s'il
 * existe encore (sinon libre). Une copie reste dans la zone de l'original si elle existe encore.
 * Rend le schéma, les ids des copies sans les VM venues avec leur serveur, et l'id de copie de chaque original.
 */
export function coller(s: Schema, c: Copie, decalage: number): { schema: Schema; ids: string[]; nouveaux: Map<string, string> } {
  if (!c.noeuds.length) return { schema: s, ids: [], nouveaux: new Map() };
  const nouveaux = new Map(c.noeuds.map((n) => [n.id, nouvelId()]));
  const existe = new Set(s.noeuds.map((n) => n.id));
  const serveurExiste = (id: string) => s.noeuds.some((n) => n.id === id && n.genre === 'serveur');
  const zones = new Set(s.zones.map((z) => z.id));
  const noeuds = c.noeuds.map((n): Noeud => {
    const { hote, zone, ...reste } = n;
    const copie: Noeud = { ...reste, id: nouveaux.get(n.id)!, nom: `${n.nom.trim() || genre(n.genre).libelle}${SUFFIXE_COPIE}`, ...(zone && zones.has(zone) ? { zone } : {}) };
    const dans = hote && n.genre === 'vm' ? (nouveaux.get(hote) ?? (serveurExiste(hote) ? hote : undefined)) : undefined;
    return dans ? { ...copie, hote: dans } : copie;
  });
  const vers = (id: string) => nouveaux.get(id) ?? (existe.has(id) ? id : null);
  const liens = c.liens.flatMap((l) => {
    const [a, b] = [vers(l.a), vers(l.b)];
    return a && b ? [{ ...l, id: nouvelId(), a, b }] : [];
  });
  const suite = { ...s, noeuds: [...s.noeuds, ...noeuds], liens: [...s.liens, ...liens] };
  // une VM collée dans un serveur existant ne le déplace pas
  const libres = noeuds.filter((n) => !hoteDe(suite, n)).map((n) => n.id);
  const copiesServeurs = new Set(noeuds.map((n) => n.id));
  const ids = noeuds.filter((n) => !(n.hote && copiesServeurs.has(n.hote))).map((n) => n.id);
  return { schema: libres.length ? deplacerNoeuds(suite, libres, decalage, decalage) : suite, ids, nouveaux };
}

// ---- annuler / rétablir
/** États d'avant (`passe`) et états annulés (`futur`), en mémoire seulement. */
export interface Historique {
  passe: Schema[];
  futur: Schema[];
  /** Nature de la dernière modification : une suite de frappes dans le même champ ne fait qu'une étape. */
  cle: string | null;
}
export const HISTORIQUE_MAX = 50;
export const historiqueVide = (): Historique => ({ passe: [], futur: [], cle: null });
/** Note `avant` comme état d'« Annuler » ; même `cle` non nulle que la précédente : même étape. */
export function noterEtape(h: Historique, avant: Schema, cle: string | null = null): Historique {
  if (cle !== null && cle === h.cle && h.passe.length) return { ...h, futur: [] };
  return { passe: [...h.passe, avant].slice(-HISTORIQUE_MAX), futur: [], cle };
}
/** Annule : rend l'état d'avant, `actuel` devenant rétablissable. Nul s'il n'y a rien à annuler. */
export function annuler(h: Historique, actuel: Schema): { h: Historique; schema: Schema } | null {
  const schema = h.passe.at(-1);
  if (!schema) return null;
  return { schema, h: { passe: h.passe.slice(0, -1), futur: [...h.futur, actuel], cle: null } };
}
/** Rétablit ce qu'on vient d'annuler. Nul si rien à rétablir. */
export function retablir(h: Historique, actuel: Schema): { h: Historique; schema: Schema } | null {
  const schema = h.futur.at(-1);
  if (!schema) return null;
  return { schema, h: { passe: [...h.passe, actuel].slice(-HISTORIQUE_MAX), futur: h.futur.slice(0, -1), cle: null } };
}

// ---- avertissements de qualité des données
/** Un point à vérifier ; `cible` : l'élément à choisir (équipement, liaison) ou `vlan:<id>`. */
interface Avertissement {
  cle: string;
  texte: string;
  cible: string;
}
const IPV4 = /^(\d{1,3})\.(\d{1,3})\.(\d{1,3})\.(\d{1,3})(?:\/(\d{1,2}))?$/;
/** Adresse IPv4 (avec ou sans masque « /24 ») bien écrite ; une adresse IPv6 (avec « : ») n'est pas contrôlée. */
function ipValide(ip: string): boolean {
  if (ip.includes(':')) return true;
  const m = IPV4.exec(ip);
  return !!m && m.slice(1, 5).every((o) => Number(o) <= 255) && (m[5] === undefined || Number(m[5]) <= 32);
}
/** Ce qui semble faux ou incomplet : équipements sans nom ou isolés (une VM dans son serveur ne l'est jamais), IP mal écrites ou en double, VLAN non déclarés, en double ou hors plage, liaisons physiques sans port. */
export function avertissements(s: Schema): Avertissement[] {
  const liste: Avertissement[] = [];
  const nom = (n: Noeud) => `« ${nomAffiche(n)} »`;
  const relies = new Set(s.liens.flatMap((l) => [l.a, l.b]));
  for (const n of s.noeuds) if (!n.nom.trim()) liste.push({ cle: `sans-nom:${n.id}`, texte: `${genre(n.genre).libelle} sans nom`, cible: n.id });
  for (const n of s.noeuds) if (!relies.has(n.id) && !hoteDe(s, n)) liste.push({ cle: `isole:${n.id}`, texte: `${nom(n)} n’est relié à rien`, cible: n.id });
  for (const n of s.noeuds) if (n.ip.trim() && !ipValide(n.ip.trim())) liste.push({ cle: `ip:${n.id}`, texte: `Adresse IP mal écrite sur ${nom(n)} : ${n.ip.trim()}`, cible: n.id });
  const parIp = new Map<string, Noeud[]>();
  for (const n of s.noeuds) {
    const ip = n.ip.trim().split('/')[0];
    if (ip) parIp.set(ip, [...(parIp.get(ip) ?? []), n]);
  }
  for (const [ip, ns] of parIp) if (ns.length > 1) liste.push({ cle: `ip-double:${ip}`, texte: `Adresse IP ${ip} en double : ${ns.map(nom).join(', ')}`, cible: ns[0].id });
  const declares = new Set(s.vlans.map((v) => v.numero));
  const extremites = (l: Lien) => [l.a, l.b].map((id) => s.noeuds.find((n) => n.id === id)).map((n) => (n ? nomAffiche(n) : '?')).join(' – ');
  for (const n of s.noeuds) for (const v of n.vlans) if (!declares.has(v)) liste.push({ cle: `vlan:${n.id}:${v}`, texte: `VLAN ${v} de ${nom(n)} non déclaré`, cible: n.id });
  for (const l of s.liens) for (const v of l.vlans) if (!declares.has(v)) liste.push({ cle: `vlan:${l.id}:${v}`, texte: `VLAN ${v} de la liaison ${extremites(l)} non déclaré`, cible: l.id });
  for (const v of s.vlans) {
    if (!numeroValide(v.numero)) liste.push({ cle: `vlan-numero:${v.id}`, texte: `VLAN au numéro ${v.numero} : un numéro va de 1 à 4094`, cible: `vlan:${v.id}` });
    else if (s.vlans.find((x) => x.numero === v.numero) !== v) liste.push({ cle: `vlan-double:${v.id}`, texte: `VLAN ${v.numero} déclaré deux fois`, cible: `vlan:${v.id}` });
  }
  for (const l of s.liens) {
    if (!AVEC_PORTS.includes(l.type)) continue;
    const manque = [!l.portA.trim() && l.a, !l.portB.trim() && l.b].filter(Boolean) as string[];
    if (manque.length) {
      const cote = manque.length === 2 ? 'aux deux bouts' : `côté « ${nomAffiche(s.noeuds.find((n) => n.id === manque[0]) ?? noeudNeuf('', 'autre', '?', { x: 0, y: 0 }))} »`;
      liste.push({ cle: `port:${l.id}`, texte: `Liaison ${extremites(l)} sans port ${cote}`, cible: l.id });
    }
  }
  return liste;
}
