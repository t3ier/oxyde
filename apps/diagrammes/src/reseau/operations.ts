// Ce que l'éditeur fait d'un schéma et qui n'est pas déjà dans `schema.ts` : suppression d'une
// sélection mêlée, clavier, export. Sans React (sauf le rendu de l'export).
import { createElement } from 'react';
import { renderToStaticMarkup } from 'react-dom/server';

import { SvgSchema, cadrage, type Couleurs } from '../../../documents/src/schemaRendu';
import { PAS, PLAN, cadreZone, coller, copier, deplacerNoeuds, deplacerZone, hoteDe, supprimerElement, supprimerNoeuds, type Copie, type Schema } from '../../../documents/src/schema';

/** Supprime ce qui est choisi : équipements (ensemble, VM comprises), liaisons et zones. */
export function supprimer(s: Schema, ids: string[]): Schema {
  const noeuds = ids.filter((id) => s.noeuds.some((n) => n.id === id));
  const autres = ids.filter((id) => !noeuds.includes(id));
  return autres.reduce(supprimerElement, noeuds.length ? supprimerNoeuds(s, noeuds) : s);
}

/** Déplace une zone et son contenu sans les écraser contre le bord du plan. */
export function bougerZone(s: Schema, id: string, dx: number, dy: number): Schema {
  const z = s.zones.find((x) => x.id === id);
  if (!z) return s;
  const r = cadreZone(s, z);
  const borne = (d: number, debut: number, taille: number, plan: number) => Math.max(Math.min(0, -debut), Math.min(d, Math.max(0, plan - debut - taille)));
  return deplacerZone(s, id, borne(dx, r.x, r.l, PLAN.l), borne(dy, r.y, r.h, PLAN.h));
}

export interface PressePapiers { copie: Copie; collages: number }

const FLECHES: Record<string, [number, number]> = { arrowleft: [-PAS, 0], arrowright: [PAS, 0], arrowup: [0, -PAS], arrowdown: [0, PAS] };

/** Raccourcis propres au schéma ; faux si la touche n'en est pas un. */
export function clavier(
  e: KeyboardEvent,
  s: Schema,
  selection: Set<string>,
  selectionner: (ids: Set<string>) => void,
  modifier: (s: Schema, etape?: string) => void,
  presse: { current: PressePapiers | null },
): boolean {
  const k = e.key.toLowerCase();
  const ids = [...selection];
  const equipements = ids.filter((id) => s.noeuds.some((n) => n.id === id));
  if (e.ctrlKey) {
    if (k === 'a') selectionner(new Set(s.noeuds.filter((n) => !hoteDe(s, n)).map((n) => n.id)));
    else if ((k === 'c' || k === 'x') && equipements.length) {
      presse.current = { copie: copier(s, equipements), collages: 0 };
      if (k === 'x') {
        modifier(supprimerNoeuds(s, equipements));
        selectionner(new Set());
      }
    } else if (k === 'v' && presse.current) {
      presse.current.collages += 1;
      const r = coller(s, presse.current.copie, presse.current.collages * 2 * PAS);
      modifier(r.schema);
      selectionner(new Set(r.ids));
    } else if (k === 'd' && equipements.length) {
      const r = coller(s, copier(s, equipements), 2 * PAS);
      modifier(r.schema);
      selectionner(new Set(r.ids));
    } else return false;
    return true;
  }
  if (!ids.length) return false;
  if (k === 'delete' || k === 'backspace') {
    modifier(supprimer(s, ids));
    selectionner(new Set());
  } else if (FLECHES[k]) {
    const [dx, dy] = FLECHES[k];
    const zone = s.zones.find((z) => z.id === ids[0]);
    modifier(zone ? bougerZone(s, zone.id, dx, dy) : deplacerNoeuds(s, ids, dx, dy), `fleches:${ids.join()}`);
  } else return false;
  return true;
}

/** Les jetons du dessin dans le thème clair ; police du système, lisible par l'image et le PDF. */
function couleursClaires(): { couleurs: Couleurs; fermer: () => void } {
  const sonde = document.createElement('div');
  sonde.setAttribute('data-uc-theme', 'clair');
  sonde.hidden = true;
  document.body.append(sonde);
  const lu = getComputedStyle(sonde);
  return { couleurs: (j) => (j === 'police' ? "'Segoe UI', Arial, sans-serif" : lu.getPropertyValue(`--uc-${j}`).trim()), fermer: () => sonde.remove() };
}

/** Le document SVG d'un schéma, autonome, en thème clair : image et PDF. */
export function svgReseau(s: Schema): { svg: string; l: number; h: number } {
  const r = cadrage(s);
  if (!r) return { svg: '<svg xmlns="http://www.w3.org/2000/svg" width="320" height="200"/>', l: 320, h: 200 };
  const { couleurs, fermer } = couleursClaires();
  try {
    return { svg: renderToStaticMarkup(createElement(SvgSchema, { schema: s, couleurs })), l: r.l, h: r.h };
  } finally {
    fermer();
  }
}
