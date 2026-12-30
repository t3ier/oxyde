// Mise en page d'un schéma réseau en plan libre : taille des boîtes et de leur texte,
// place des ports d'une liaison. Pur, sans couleur ni SVG : le dessin est fait par un seul module,
// `schemaRendu.tsx` (éditeur, export en image, insertion dans un document de l'audit).

/** Taille ordinaire d'une boîte sur le plan ; une boîte au texte plus long s'agrandit (`miseEnBoite`). */
export const BOITE = { l: 176, h: 64 };
/** Largeur la plus grande d'une boîte agrandie : au-delà, le texte passe à la ligne. */
export const BOITE_MAX_L = 320;

// Largeur du texte mesurée par une table, la même partout (éditeur, rapport, image) : avance de chaque
// caractère de Manrope (de l'espace au tilde), en millièmes de la taille de la police. Lettre
// accentuée : celle sans accent ; autre caractère : la moyenne.
const AVANCES = {
  ligne: [200, 314, 392, 921, 589, 902, 652, 214, 426, 426, 437, 577, 266, 420, 254, 388, 610, 390, 570, 553, 590, 578, 621, 502, 581, 621, 299, 306, 615, 750, 615, 524, 904, 634, 613, 716, 672, 570, 503, 705, 685, 234, 464, 594, 510, 841, 685, 724, 604, 724, 631, 617, 597, 702, 604, 936, 606, 556, 614, 407, 388, 407, 670, 660, 490, 556, 592, 554, 593, 585, 355, 592, 594, 234, 251, 496, 234, 848, 594, 592, 592, 593, 361, 525, 401, 594, 508, 768, 527, 528, 530, 420, 254, 420, 662],
  nom: [200, 345, 442, 928, 615, 901, 663, 245, 444, 444, 456, 574, 291, 420, 287, 418, 642, 422, 587, 572, 603, 584, 622, 523, 602, 622, 328, 331, 630, 750, 630, 544, 911, 659, 625, 731, 691, 580, 517, 723, 710, 265, 489, 630, 526, 851, 707, 741, 627, 741, 651, 644, 604, 714, 629, 963, 639, 593, 647, 418, 418, 418, 677, 660, 523, 570, 608, 569, 609, 597, 371, 608, 615, 265, 276, 524, 265, 882, 615, 610, 608, 609, 387, 536, 423, 615, 538, 791, 545, 549, 533, 439, 285, 439, 698],
};
const AVANCE_MOYENNE = { ligne: 544, nom: 564 };
/** Taille de la police : le nom en 12 px demi-gras (600), les lignes d'informations en 11 px, comme dans l'éditeur. */
const POLICE_PX = { nom: 12, ligne: 11 };
/** Largeur d'un texte du nom ou d'une ligne d'informations, en pixels. */
export function largeurTexte(texte: string, genre: 'nom' | 'ligne'): number {
  let milliemes = 0;
  for (const car of texte) {
    const simple = car.normalize('NFD')[0];
    const code = simple.charCodeAt(0);
    milliemes += code >= 32 && code <= 126 ? AVANCES[genre][code - 32] : AVANCE_MOYENNE[genre];
  }
  return (milliemes / 1000) * POLICE_PX[genre];
}
// place prise autour du texte : l'éditeur écrit le nom après l'icône (38 px du bord gauche), les
// lignes à 10 px ; le papier écrit tout à 14 px (en Segoe UI) ; on garde 10 px à droite et une
// petite marge pour la police du papier
const MARGE_NOM = 48;
const MARGE_LIGNE = 24;
/** Écart entre deux lignes du nom, entre deux lignes d'informations. */
export const INTERLIGNE = { nom: 16, ligne: 14 };
/** Longueur la plus grande d'une ligne du nom : au-delà, il passe à la ligne. */
export const NOM_MAX = 15;

/**
 * Coupe un texte en lignes qui `tiennent`, aux espaces ou après un tiret si possible (« Switch-RDC »
 * peut passer à la ligne après « Switch- ») ; un mot trop long est coupé net, au plus long qui tient.
 */
function couper(texte: string, tient: (ligne: string) => boolean): string[] {
  const lignes: string[] = [];
  let ligne = '';
  // chaque morceau dit s'il suit le précédent sans espace (après un tiret)
  const morceaux = texte.split(/\s+/).filter(Boolean).flatMap((mot) => mot.split(/(?<=-)(?=.)/).map((m, i) => ({ m, colle: i > 0 })));
  for (const { m, colle } of morceaux) {
    let reste = m;
    let attache = colle;
    while (reste) {
      const suite = ligne ? (attache ? ligne + reste : `${ligne} ${reste}`) : reste;
      if (tient(suite)) {
        ligne = suite;
        reste = '';
      } else if (ligne) {
        lignes.push(ligne);
        ligne = '';
      } else {
        // un mot plus long que la ligne : coupé net (au moins un caractère par ligne)
        const car = Array.from(reste);
        let n = 1;
        while (n < car.length && tient(car.slice(0, n + 1).join(''))) n++;
        lignes.push(car.slice(0, n).join(''));
        reste = car.slice(n).join('');
      }
      attache = false;
    }
  }
  if (ligne) lignes.push(ligne);
  return lignes.length ? lignes : [''];
}

const grille = (v: number) => Math.ceil(v / 8) * 8;

/**
 * Machines virtuelles dessinées dans la boîte de leur serveur : petites boîtes empilées
 * sous l'en-tête du serveur, à `marge` de ses bords et `ecart` l'une de l'autre. Dans une petite
 * boîte : l'icône (16 px, à 8 px du bord) puis le nom à 30 px, et les lignes d'informations à 10 px.
 */
export const VM = { marge: 8, ecart: 8 };
const MARGE_VM_NOM = 40;
/** Ligne de base du nom dans la petite boîte d'une machine virtuelle ; la première ligne d'informations est 15 px plus bas. */
export const VM_NOM_Y = 20;
/** Une machine virtuelle dans la boîte de son serveur : place relative au coin du serveur, taille, texte coupé en lignes. */
interface MiseVm {
  x: number;
  y: number;
  l: number;
  h: number;
  nom: string[];
  lignes: string[];
}
/** Une pastille dans une boîte (VLAN, rôle réseau) : place relative au coin de la boîte, largeur, texte. */
interface MisePastille {
  x: number;
  y: number;
  l: number;
  texte: string;
}
/** Pastilles d'une boîte : 16 px de haut, 6 px autour du texte (11 px), 4 px entre deux, à 10 px des bords. */
export const PASTILLE = { h: 16, marge: 6, ecart: 4 };
/** Taille d'une boîte, son texte coupé en lignes, ses pastilles et les machines virtuelles qu'elle contient (serveur). */
export interface Mise {
  l: number;
  h: number;
  nom: string[];
  lignes: string[];
  vms: MiseVm[];
  pastilles: MisePastille[];
}

/**
 * Taille d'une boîte et son texte coupé en lignes, la même partout (SCH-1). La boîte garde 176 × 64
 * tant que son texte y tient (`largeurTexte`). Le nom passe à la ligne au-delà de 15 caractères et
 * la boîte grandit en hauteur. Une ligne d'informations trop large élargit la boîte (jusqu'à
 * `BOITE_MAX_L`), puis passe à la ligne ; le texte n'est jamais coupé par « … ». Les pastilles vont
 * sous le texte, en rangées, et la boîte grandit pour elles.
 */
export function miseEnBoite(nom: string, lignes: string[], vms: { nom: string; lignes: string[] }[] = [], pastilles: string[] = []): Mise {
  const coupeNom = (t: string) => couper(t, (x) => Array.from(x).length <= NOM_MAX);
  const nomCoupe = coupeNom(nom);
  const nomsVm = vms.map((v) => coupeNom(v.nom));
  const largeursPastilles = pastilles.map((t) => Math.ceil(largeurTexte(t, 'ligne') + 2 * PASTILLE.marge));
  // une VM au texte plus large élargit son serveur
  const besoinVm = vms.flatMap((v, i) => [...nomsVm[i].map((t) => MARGE_VM_NOM + largeurTexte(t, 'nom')), ...v.lignes.map((t) => MARGE_LIGNE + largeurTexte(t, 'ligne'))].map((b) => b + 2 * VM.marge));
  const besoin = Math.max(...nomCoupe.map((t) => MARGE_NOM + largeurTexte(t, 'nom')), ...lignes.map((t) => MARGE_LIGNE + largeurTexte(t, 'ligne')), ...largeursPastilles.map((p) => p + 20), ...besoinVm);
  const l = Math.min(BOITE_MAX_L, Math.max(BOITE.l, grille(besoin)));
  const lignesCoupees = lignes.flatMap((t) => couper(t, (x) => MARGE_LIGNE + largeurTexte(x, 'ligne') <= l));
  const k = lignesCoupees.length;
  const decalage = INTERLIGNE.nom * (nomCoupe.length - 1);
  // pastilles : en rangées sous la dernière ligne de texte (nom à 24, lignes à 43), à 10 px des bords
  let [px, py] = [10, k ? 43 + decalage + INTERLIGNE.ligne * (k - 1) + 8 : 24 + decalage + 10];
  const places = pastilles.map((texte, i) => {
    const lp = largeursPastilles[i];
    if (px > 10 && px + lp > l - 10) [px, py] = [10, py + PASTILLE.h + PASTILLE.ecart];
    const p = { x: px, y: py, l: lp, texte };
    px += lp + PASTILLE.ecart;
    return p;
  });
  const basPastilles = places.length ? py + PASTILLE.h : 0;
  const h = Math.max(grille(BOITE.h + decalage + INTERLIGNE.ligne * Math.max(0, k - 2)), places.length ? grille(basPastilles + 10) : 0);
  if (!vms.length) return { l, h, nom: nomCoupe, lignes: lignesCoupees, vms: [], pastilles: places };
  // en-tête du serveur : sous sa dernière ligne de texte (et ses pastilles)
  const dernier = k ? Math.max(43 + decalage + INTERLIGNE.ligne * (k - 1), 45 + decalage + 13 * (k - 1)) : 31 + decalage;
  let y = places.length ? grille(basPastilles + 8) : grille(dernier + 10);
  const lv = l - 2 * VM.marge;
  const mises = vms.map((v, i) => {
    const lignesVm = v.lignes.flatMap((t) => couper(t, (x) => MARGE_LIGNE + largeurTexte(x, 'ligne') <= lv));
    const hv = grille(VM_NOM_Y + INTERLIGNE.nom * (nomsVm[i].length - 1) + (lignesVm.length ? 15 + INTERLIGNE.ligne * (lignesVm.length - 1) : 0) + 10);
    const m = { x: VM.marge, y, l: lv, h: hv, nom: nomsVm[i], lignes: lignesVm };
    y += hv + VM.ecart;
    return m;
  });
  return { l, h: Math.max(h, grille(y - VM.ecart + VM.marge)), nom: nomCoupe, lignes: lignesCoupees, vms: mises, pastilles: places };
}

/** Un rectangle du plan : coin haut gauche, largeur, hauteur. */
export interface Cadre {
  x: number;
  y: number;
  l: number;
  h: number;
}
/** Place d'une étiquette : son centre. */
interface Etiquette {
  x: number;
  y: number;
}

/**
 * Place des ports d'une liaison, sur la partie visible du trait entre les bords des deux boîtes :
 * chacun à son bout si les deux y tiennent, sinon côte à côte au milieu, quitte à déborder sur les
 * boîtes (dessinés par-dessus). `ta`, `tb` : taille de l'étiquette de chaque port, nulle s'il n'y en a pas.
 */
export function placerPorts(a: Cadre, b: Cadre, ta: { l: number; h: number } | null, tb: { l: number; h: number } | null): { a: Etiquette | null; b: Etiquette | null } {
  const [ax, ay, bx, by] = [a.x + a.l / 2, a.y + a.h / 2, b.x + b.l / 2, b.y + b.h / 2];
  const [dx, dy] = [bx - ax, by - ay];
  const L = Math.hypot(dx, dy);
  if (L === 0) return { a: ta && { x: ax, y: ay }, b: tb && { x: ax, y: ay } };
  const [ux, uy] = [dx / L, dy / L];
  // distance du centre au bord de la boîte, le long du trait
  const bord = (c: Cadre) => Math.min(ux ? c.l / 2 / Math.abs(ux) : Infinity, uy ? c.h / 2 / Math.abs(uy) : Infinity);
  let [debut, fin] = [bord(a), L - bord(b)];
  // boîtes qui se touchent : plus de partie visible, on part du milieu entre les centres
  if (fin < debut) debut = fin = (debut + fin) / 2;
  // place prise par une étiquette le long du trait, et écart minimal entre deux choses
  const etendue = (t: { l: number; h: number }) => Math.abs(ux) * t.l + Math.abs(uy) * t.h;
  const ECART = 4;
  const en = (d: number): Etiquette => ({ x: ax + ux * d, y: ay + uy * d });
  const [ea, eb] = [ta ? etendue(ta) : 0, tb ? etendue(tb) : 0];
  const v = fin - debut;
  // chacun au bout du trait, contre son équipement (6 px), s'il y tient sans toucher ni l'autre bout ni l'autre port
  const [pa, pb] = [debut + 6 + ea / 2, fin - 6 - eb / 2];
  const tientA = !ta || pa + ea / 2 <= fin - ECART;
  const tientB = !tb || pb - eb / 2 >= debut + ECART;
  const separes = !ta || !tb || pb - pa >= (ea + eb) / 2 + ECART;
  if (v > 0 && tientA && tientB && separes) return { a: ta && en(pa), b: tb && en(pb) };
  // sinon au milieu de la partie visible : seul, ou les deux côte à côte (A du côté de A)
  const milieu = (debut + fin) / 2;
  if (!ta || !tb) return { a: ta && en(milieu), b: tb && en(milieu) };
  const depart = milieu - (ea + eb + ECART) / 2;
  return { a: en(depart + ea / 2), b: en(depart + ea + ECART + eb / 2) };
}

/** Un texte raccourci à `n` caractères, terminé par « … » (titre d'une confirmation). */
export const court = (s: string, n = 22) => (s.length > n ? `${s.slice(0, n - 1)}…` : s);
