// Le seul dessin d'un diagramme : des chaînes SVG, posées à l'écran par l'éditeur et réunies en un
// document pour les exports SVG, PNG et PDF.
import { gabarit } from './formes';
import { attache, cadre, trace, type Forme, type Lien, type Page, type Point, type Rect } from './modele';

export const POLICE = 'Segoe UI';
export type Mesure = (texte: string, corps: number) => number;
/** Mesure sans navigateur (essais) : largeur moyenne d'un caractère. */
export const mesureSimple: Mesure = (t, corps) => t.length * corps * 0.52;

export const echapper = (t: string) => t.replace(/[&<>"]/g, (c) => `&${{ '&': 'amp', '<': 'lt', '>': 'gt', '"': 'quot' }[c]};`);
const couleur = (c: string) => (/^#[0-9a-fA-F]{6}$/.test(c) ? c : 'none');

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

function svgTexte(t: string[], x: number, y: number, corps: number, encre: string, gras = false): string {
  const interligne = corps * 1.3;
  return t
    .map((l, i) => `<text x="${x}" y="${Math.round((y + i * interligne + corps * 0.95) * 10) / 10}" text-anchor="middle" font-family="${POLICE}" font-size="${corps}"${gras ? ' font-weight="600"' : ''} fill="${couleur(encre)}">${echapper(l)}</text>`)
    .join('');
}

/** Une forme à sa place : corps, symbole, texte. */
export function svgForme(f: Forme, mesure: Mesure): string {
  const g = gabarit(f.type);
  const trait = `stroke="${couleur(f.trait)}" stroke-width="${f.epaisseur}"${f.tirets ? ' stroke-dasharray="6 4"' : ''}`;
  let s = `<g fill="${couleur(f.fond)}" ${trait}>${g.trace(f.l, f.h)}</g>`;
  if (g.symbole) {
    const cote = 36;
    s += `<g transform="translate(${(f.l - cote) / 2} 12) scale(${cote / 24})" fill="none" stroke="${couleur(f.trait || f.encre)}" stroke-width="1.4" stroke-linecap="round" stroke-linejoin="round">${g.symbole}</g>`;
  }
  if (f.texte) {
    const t = lignes(f.texte, f.l - 12, f.corps, mesure);
    const hauteur = t.length * f.corps * 1.3;
    const y = g.texte === 'titre' ? 8 : g.texte === 'bas' ? 52 : (f.h - hauteur) / 2;
    s += svgTexte(t, f.l / 2, y, f.corps, f.encre, g.texte === 'titre');
  }
  return `<g transform="translate(${f.x} ${f.y})">${s}</g>`;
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
function pointe(depuis: Point, vers: Point, c: string, epaisseur: number): string {
  const a = Math.atan2(vers.y - depuis.y, vers.x - depuis.x);
  const t = 8 + epaisseur * 1.5;
  const coin = (ecart: number) => `${(vers.x - t * Math.cos(a + ecart)).toFixed(1)} ${(vers.y - t * Math.sin(a + ecart)).toFixed(1)}`;
  return `<polygon points="${vers.x} ${vers.y} ${coin(0.42)} ${coin(-0.42)}" fill="${c}"/>`;
}

export const points = (pts: Point[]) => pts.map((p) => `${p.x},${p.y}`).join(' ');

export function svgLien(l: Lien, formes: Map<string, Forme>, mesure: Mesure): string {
  const pts = trace(l, formes);
  if (!pts || pts.length < 2) return '';
  const c = couleur(l.trait);
  let s = `<polyline points="${points(pts)}" fill="none" stroke="${c}" stroke-width="${l.epaisseur}" stroke-linejoin="round"${l.tirets ? ' stroke-dasharray="6 4"' : ''}/>`;
  if (l.fin === 'fleche') s += pointe(pts[pts.length - 2], pts[pts.length - 1], c, l.epaisseur);
  if (l.debut === 'fleche') s += pointe(pts[1], pts[0], c, l.epaisseur);
  if (l.texte) {
    const t = l.texte.split('\n');
    const m = milieu(pts);
    const large = Math.max(...t.map((x) => mesure(x, 11))) + 8;
    const haut = t.length * 14.3 + 2;
    s += `<rect x="${m.x - large / 2}" y="${m.y - haut / 2}" width="${large}" height="${haut}" fill="#ffffff"/>${svgTexte(t, m.x, m.y - haut / 2, 11, '#1b1e25')}`;
  }
  return s;
}

/** Ordre d'empilement : les zones, les liaisons, puis le reste. */
export function ordre(page: Page): { fonds: Forme[]; liens: Lien[]; dessus: Forme[] } {
  return { fonds: page.formes.filter((f) => gabarit(f.type).conteneur), liens: page.liens, dessus: page.formes.filter((f) => !gabarit(f.type).conteneur) };
}

export function etendue(page: Page): Rect {
  const formes = new Map(page.formes.map((f) => [f.id, f]));
  const libres = page.liens.flatMap((l) => trace(l, formes) ?? (([l.a, l.b].filter((b) => !attache(b))) as Point[]));
  return cadre([...page.formes, ...libres.map((p) => ({ ...p, l: 0, h: 0 }))]) ?? { x: 0, y: 0, l: 320, h: 200 };
}

/** Le document SVG d'une page, cadré sur son contenu, sur fond blanc. */
export function svgPage(page: Page, mesure: Mesure, marge = 24): { svg: string; l: number; h: number } {
  const e = etendue(page);
  const [x, y, l, h] = [e.x - marge, e.y - marge, Math.ceil(e.l + 2 * marge), Math.ceil(e.h + 2 * marge)];
  const formes = new Map(page.formes.map((f) => [f.id, f]));
  const { fonds, liens, dessus } = ordre(page);
  const corps = [...fonds.map((f) => svgForme(f, mesure)), ...liens.map((li) => svgLien(li, formes, mesure)), ...dessus.map((f) => svgForme(f, mesure))].join('');
  return { svg: `<svg xmlns="http://www.w3.org/2000/svg" width="${l}" height="${h}" viewBox="${x} ${y} ${l} ${h}"><rect x="${x}" y="${y}" width="${l}" height="${h}" fill="#ffffff"/>${corps}</svg>`, l, h };
}
