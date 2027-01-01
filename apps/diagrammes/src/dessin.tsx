// Le dessin d'une page : formes et schéma réseau réunis. Un seul, pour l'écran et pour les exports.
import { renderToStaticMarkup } from 'react-dom/server';

import { DessinSchema, cadrage, type Couleurs } from '../../documents/src/schemaRendu';
import { places, trace, type Forme, type Page, type Rect } from './modele';
import { etendue, ordre, points, svgEtiquette, svgForme, svgLien, type Mesure } from './rendu';

const ECRAN: Couleurs = (j) => `var(--uc-${j})`;
const html = (svg: string) => ({ dangerouslySetInnerHTML: { __html: svg } });

export interface EtatEditeur {
  selection: string[];
  liaison: string | null;
  /** Élément dont le texte est en cours de saisie : il n'est pas dessiné. */
  edition: string | null;
}

export function DessinPage({ page, mesure, couleurs = ECRAN, editeur }: { page: Page; mesure: Mesure; couleurs?: Couleurs; editeur?: EtatEditeur }) {
  const ou = places(page);
  const { fonds, dessus } = ordre(page);
  const forme = (f: Forme) => (
    <g key={f.id} className="forme" data-forme={f.id} aria-current={editeur?.liaison === f.id || undefined}>
      {/* une forme sans fond se prend quand même */}
      {editeur && <rect x={f.x} y={f.y} width={f.l} height={f.h} fill="transparent" />}
      <g {...html(svgForme(editeur?.edition === f.id ? { ...f, texte: '' } : f, mesure, couleurs))} />
    </g>
  );
  const traits = page.liens.map((l) => {
    const pts = editeur && trace(l, ou);
    return (
      <g key={l.id} data-trait={l.id}>
        {pts && editeur.selection.includes(l.id) && <polyline className="halo" points={points(pts)} strokeWidth={l.epaisseur + 6} />}
        {pts && <polyline points={points(pts)} fill="none" stroke="transparent" strokeWidth={14} />}
        <g {...html(svgLien(l, ou, couleurs))} />
      </g>
    );
  });
  return (
    <g fontFamily={couleurs('police')}>
      <DessinSchema schema={page.schema} couleurs={couleurs} editeur={editeur} fonds={fonds.map((f) => ({ r: f, dessin: forme(f) }))} traits={traits} autour={etendue(page)} />
      {dessus.map(forme)}
      <g className="etiquettes" {...html(page.liens.filter((l) => l.id !== editeur?.edition).map((l) => svgEtiquette(l, ou, couleurs)).join(''))} />
    </g>
  );
}

/** Ce qu'occupe le dessin d'une page, légende comprise ; nul pour une page vide. */
export const emprise = (page: Page): Rect | null => cadrage(page.schema, etendue(page));

/** Le document SVG d'une page, autonome, cadré sur son contenu. */
export function documentSvg(page: Page, mesure: Mesure, couleurs: Couleurs): { svg: string; l: number; h: number } {
  const r = emprise(page) ?? { x: 0, y: 0, l: 320, h: 200 };
  const svg = renderToStaticMarkup(
    <svg xmlns="http://www.w3.org/2000/svg" viewBox={`${r.x} ${r.y} ${r.l} ${r.h}`} width={r.l} height={r.h}>
      <rect x={r.x} y={r.y} width={r.l} height={r.h} fill={couleurs('fond-2')} />
      <DessinPage page={page} mesure={mesure} couleurs={couleurs} />
    </svg>,
  );
  return { svg, l: r.l, h: r.h };
}

/** Le document d'une page pour l'image et le PDF : thème clair, police du système. */
export function svgDePage(page: Page, mesure: Mesure) {
  const sonde = document.createElement('div');
  sonde.setAttribute('data-uc-theme', 'clair');
  sonde.hidden = true;
  document.body.append(sonde);
  const lu = getComputedStyle(sonde);
  try {
    return documentSvg(page, mesure, (j) => (j === 'police' ? "'Segoe UI', Arial, sans-serif" : lu.getPropertyValue(`--uc-${j}`).trim()));
  } finally {
    sonde.remove();
  }
}

