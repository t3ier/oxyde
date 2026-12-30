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

function svgTexte(t: string[], x: number, y: number, corps: number, encre: string, gras = false, ancre = 'middle'): string {
  const interligne = corps * 1.3;
  return t
    .map((l, i) => `<text x="${x}" y="${Math.round((y + i * interligne + corps * 0.95) * 10) / 10}" text-anchor="${ancre}" font-family="${POLICE}" font-size="${corps}"${gras ? ' font-weight="600"' : ''} fill="${couleur(encre)}">${echapper(l)}</text>`)
    .join('');
}

/** Ombre portée en tracé (un filtre SVG deviendrait une image dans le PDF). */
const ombre = (corps: string) => `<g transform="translate(0 2)" fill="#1a1d24" fill-opacity="0.07" stroke="none">${corps.replace(/ fill="[^"]*"/g, '')}</g>`;

export const BANDEAU = 30;

/** Une forme à sa place : ombre, corps, symbole, texte. */
export function svgForme(f: Forme, mesure: Mesure): string {
  const g = gabarit(f.type);
  const trait = `stroke="${couleur(f.trait)}" stroke-width="${f.epaisseur}" stroke-linejoin="round"${f.tirets ? ' stroke-dasharray="6 4"' : ''}`;
  const dessin = g.trace(f.l, f.h);
  let s = couleur(f.fond) !== 'none' && !g.conteneur ? ombre(dessin) : '';
  s += `<g fill="${couleur(f.fond)}" ${trait}>${dessin}</g>`;
  if (g.conteneur) {
    // bandeau du titre, aux coins hauts arrondis
    const c = couleur(f.trait);
    if (c !== 'none') s += `<path fill="${c}" d="M0 ${BANDEAU}V8Q0 0 8 0H${f.l - 8}Q${f.l} 0 ${f.l} 8V${BANDEAU}Z"/>`;
    s += svgTexte([f.texte], 12, (BANDEAU - f.corps * 1.3) / 2, f.corps, c === 'none' ? f.encre : '#ffffff', true, 'start');
  } else if (g.texte === 'carte' && g.symbole) {
    const teinte = g.teinte!;
    s += `<rect x="10" y="${f.h / 2 - 18}" width="36" height="36" rx="8" fill="${teinte}" fill-opacity="0.12"/>`;
    s += `<g transform="translate(16 ${f.h / 2 - 12})" fill="none" stroke="${teinte}" stroke-width="1.7" stroke-linecap="round" stroke-linejoin="round">${g.symbole}</g>`;
    const [titre = '', ...reste] = f.texte.split('\n');
    const large = f.l - 64;
    const nom = lignes(titre, large, f.corps, mesure);
    const infos = reste.flatMap((r) => lignes(r, large, f.corps - 1, mesure));
    let y = (f.h - nom.length * f.corps * 1.3 - infos.length * (f.corps - 1) * 1.3) / 2;
    s += svgTexte(nom, 56, y, f.corps, f.encre, true, 'start');
    y += nom.length * f.corps * 1.3;
    s += svgTexte(infos, 56, y, f.corps - 1, '#646973', false, 'start');
  } else if (f.texte) {
    const t = lignes(f.texte, f.l - 16, f.corps, mesure);
    s += svgTexte(t, f.l / 2, (f.h - t.length * f.corps * 1.3) / 2, f.corps, f.encre, f.type !== 'texte' && f.type !== 'note');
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
  let s = `<path d="${cheminArrondi(pts)}" fill="none" stroke="${c}" stroke-width="${l.epaisseur}" stroke-linecap="round"${l.tirets ? ' stroke-dasharray="6 5"' : ''}/>`;
  if (l.fin === 'fleche') s += pointe(pts[pts.length - 2], pts[pts.length - 1], c, l.epaisseur);
  if (l.debut === 'fleche') s += pointe(pts[1], pts[0], c, l.epaisseur);
  if (l.texte) {
    const t = l.texte.split('\n');
    const m = milieu(pts);
    const large = Math.max(...t.map((x) => mesure(x, 10.5))) + 14;
    const haut = t.length * 13.65 + 6;
    s += `<rect x="${m.x - large / 2}" y="${m.y - haut / 2}" width="${large}" height="${haut}" rx="${Math.min(9, haut / 2)}" fill="#ffffff" stroke="#d3d8e2" stroke-width="1"/>${svgTexte(t, m.x, m.y - haut / 2 + 3, 10.5, '#4a4f59')}`;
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
