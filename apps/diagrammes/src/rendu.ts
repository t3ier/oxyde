// Le dessin des formes et des liaisons libres, dans le style d'un schéma réseau : des chaînes SVG,
// réunies au schéma par `dessin.tsx` pour l'écran comme pour les exports.
import { JETONS, type Couleurs } from '../../documents/src/schemaRendu';
import { gabarit } from './formes';
import { attache, cadre, places, trace, type Forme, type Lien, type Page, type Point, type Rect } from './modele';

export type Mesure = (texte: string, corps: number) => number;
/** Mesure sans navigateur (essais) : largeur moyenne d'un caractère. */
export const mesureSimple: Mesure = (t, corps) => t.length * corps * 0.52;

export const echapper = (t: string) => t.replace(/[&<>"]/g, (c) => `&${{ '&': 'amp', '<': 'lt', '>': 'gt', '"': 'quot' }[c]};`);
const HEXA = /^#[0-9a-fA-F]{6}$/;
const couleur = (v: string, c: Couleurs) => (HEXA.test(v) ? v : JETONS.includes(v) ? c(v) : 'none');
/** L'encre ordinaire suit le thème ; sur un fond choisi en dur, elle prend le ton qui s'y lit. */
const encreDe = (f: Forme, c: Couleurs) => {
  if (f.encre !== 'texte' || !HEXA.test(f.fond)) return couleur(f.encre, c);
  const [r, v, b] = [1, 3, 5].map((i) => parseInt(f.fond.slice(i, i + 2), 16));
  return 0.3 * r + 0.59 * v + 0.11 * b > 140 ? '#1b1e25' : '#ffffff';
};

/** Coupe aux espaces pour tenir dans la largeur ; les retours à la ligne saisis sont gardés. */
export function lignes(texte: string, largeur: number, corps: number, mesure: Mesure): string[] {
  return texte.split('\n').flatMap((paragraphe) => {
    const r: string[] = [];
    let ligne = '';
    for (const mot of paragraphe.split(' ')) {
      const suite = ligne ? `${ligne} ${mot}` : mot;
      if (ligne && mesure(suite, corps) > largeur) {
        r.push(ligne);
        ligne = mot;
      } else ligne = suite;
    }
    r.push(ligne);
    return r;
  });
}

function svgTexte(t: string[], x: number, y: number, corps: number, encre: string, gras = false, ancre = 'middle'): string {
  const interligne = corps * 1.3;
  return t
    .map((l, i) => `<text x="${x}" y="${Math.round((y + i * interligne + corps * 0.95) * 10) / 10}" text-anchor="${ancre}" font-size="${corps}"${gras ? ' font-weight="600"' : ''} fill="${encre}">${echapper(l)}</text>`)
    .join('');
}

const BANDEAU = 28;

/** Une forme à sa place : corps, symbole, texte. */
export function svgForme(f: Forme, mesure: Mesure, c: Couleurs): string {
  const g = gabarit(f.type);
  const encre = encreDe(f, c);
  const trait = couleur(f.trait, c);
  let s = `<g fill="${couleur(f.fond, c)}" stroke="${trait}" stroke-width="${f.epaisseur}" stroke-linejoin="round"${f.tirets ? ' stroke-dasharray="6 4"' : ''}>${g.trace(f.l, f.h)}</g>`;
  if (g.conteneur) {
    // le bandeau du titre, comme celui d'une zone
    if (trait !== 'none') s += `<path fill="${trait}" d="M0 ${BANDEAU}V6Q0 0 6 0H${f.l - 6}Q${f.l} 0 ${f.l} 6V${BANDEAU}Z"/>`;
    const titre = trait === 'none' || f.trait === 'bord' ? encre : HEXA.test(f.trait) ? '#ffffff' : c('sur-anthracite');
    s += svgTexte([f.texte], 10, (BANDEAU - f.corps * 1.3) / 2, f.corps, titre, true, 'start');
  } else if (g.texte === 'carte' && g.symbole) {
    s += `<g transform="translate(10 10) scale(${20 / 24})" fill="none" stroke="${c('atone')}" stroke-width="1.8" stroke-linecap="round" stroke-linejoin="round">${g.symbole}</g>`;
    const [titre = '', ...reste] = f.texte.split('\n');
    const nom = lignes(titre, f.l - 48, f.corps, mesure);
    const infos = reste.flatMap((r) => lignes(r, f.l - 20, f.corps - 1, mesure));
    s += svgTexte(nom, 38, 12, f.corps, encre, true, 'start');
    s += svgTexte(infos, 10, Math.max(33, 15 + nom.length * f.corps * 1.3), f.corps - 1, f.encre === 'texte' && !HEXA.test(f.fond) ? c('texte-2') : encre, false, 'start');
  } else if (f.texte) {
    const t = lignes(f.texte, f.l - 16, f.corps, mesure);
    s += svgTexte(t, f.l / 2, (f.h - t.length * f.corps * 1.3) / 2, f.corps, encre, f.type !== 'texte' && f.type !== 'note');
  }
  return `<g transform="translate(${f.x} ${f.y})">${s}</g>`;
}

/** Ligne brisée aux angles arrondis. */
export function cheminArrondi(pts: Point[], rayon = 8): string {
  let d = `M${pts[0].x} ${pts[0].y}`;
  for (let i = 1; i < pts.length - 1; i++) {
    const [a, b, c] = [pts[i - 1], pts[i], pts[i + 1]];
    const vers = (q: Point) => {
      const long = Math.hypot(q.x - b.x, q.y - b.y);
      const k = long ? Math.min(rayon, long / 2) / long : 0;
      return { x: Math.round((b.x + (q.x - b.x) * k) * 10) / 10, y: Math.round((b.y + (q.y - b.y) * k) * 10) / 10 };
    };
    const [e, s] = [vers(a), vers(c)];
    d += `L${e.x} ${e.y}Q${b.x} ${b.y} ${s.x} ${s.y}`;
  }
  const fin = pts[pts.length - 1];
  return `${d}L${fin.x} ${fin.y}`;
}

function milieu(pts: Point[]): Point {
  const longueurs = pts.slice(1).map((p, i) => Math.hypot(p.x - pts[i].x, p.y - pts[i].y));
  let reste = longueurs.reduce((a, b) => a + b, 0) / 2;
  for (let i = 0; i < longueurs.length; i++) {
    if (reste <= longueurs[i]) {
      const k = longueurs[i] ? reste / longueurs[i] : 0;
      return { x: pts[i].x + (pts[i + 1].x - pts[i].x) * k, y: pts[i].y + (pts[i + 1].y - pts[i].y) * k };
    }
    reste -= longueurs[i];
  }
  return pts[0];
}

/** Pointe de flèche tracée (les marqueurs SVG ne prennent pas la couleur du trait partout). */
function pointe(depuis: Point, vers: Point, teinte: string, epaisseur: number): string {
  const a = Math.atan2(vers.y - depuis.y, vers.x - depuis.x);
  const t = 8 + epaisseur * 1.5;
  const coin = (ecart: number) => `${(vers.x - t * Math.cos(a + ecart)).toFixed(1)} ${(vers.y - t * Math.sin(a + ecart)).toFixed(1)}`;
  return `<polygon points="${vers.x} ${vers.y} ${coin(0.42)} ${coin(-0.42)}" fill="${teinte}"/>`;
}

export const points = (pts: Point[]) => pts.map((p) => `${p.x},${p.y}`).join(' ');

export function svgLien(l: Lien, ou: Map<string, Rect>, c: Couleurs): string {
  const pts = trace(l, ou);
  if (!pts || pts.length < 2) return '';
  const teinte = couleur(l.trait, c);
  let s = `<path d="${cheminArrondi(pts)}" fill="none" stroke="${teinte}" stroke-width="${l.epaisseur}" stroke-linecap="round"${l.tirets ? ' stroke-dasharray="6 5"' : ''}/>`;
  if (l.fin === 'fleche') s += pointe(pts[pts.length - 2], pts[pts.length - 1], teinte, l.epaisseur);
  if (l.debut === 'fleche') s += pointe(pts[1], pts[0], teinte, l.epaisseur);
  return s;
}

/** Le texte d'une liaison libre, au milieu du trait, comme l'étiquette d'une liaison du schéma. */
export function svgEtiquette(l: Lien, ou: Map<string, Rect>, c: Couleurs): string {
  const pts = l.texte ? trace(l, ou) : null;
  if (!pts) return '';
  const t = l.texte.split('\n');
  const m = milieu(pts);
  return `<g stroke="${c('fond-2')}" stroke-width="4" stroke-linejoin="round" paint-order="stroke">${svgTexte(t, m.x, m.y - (t.length * 11 * 1.3) / 2, 11, c('texte-2'), true)}</g>`;
}

/** Les pièces et cadres passent sous les liaisons, le reste au-dessus. */
export function ordre(page: Page): { fonds: Forme[]; dessus: Forme[] } {
  return { fonds: page.formes.filter((f) => gabarit(f.type).conteneur), dessus: page.formes.filter((f) => !gabarit(f.type).conteneur) };
}

/** Ce qu'occupent les formes et les liaisons libres ; nul s'il n'y en a pas. */
export function etendue(page: Page): Rect | null {
  const ou = places(page);
  const libres = page.liens.flatMap((l) => trace(l, ou) ?? [l.a, l.b].filter((b): b is Point => !attache(b)));
  return cadre([...page.formes, ...libres.map((p) => ({ ...p, l: 0, h: 0 }))]);
}
