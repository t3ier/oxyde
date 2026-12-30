// Page « Schéma réseau » : le dessin est celui de `schemaRendu.tsx` (le même à l'écran et à
// l'export) ; ici, seulement les gestes : choisir, déplacer, entourer, lier, menu au clic droit.
import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent as Souris, type PointerEvent as Pointeur } from 'react';

import { DessinSchema } from '../../../documents/src/schemaRendu';
import { PAS, affecterZones, dansLeCadre, deplacerNoeuds, etirerZone, hoteDe, relier, type Genre, type Schema } from '../../../documents/src/schema';
import type { Vue } from '../Toile';
import { bougerZone, supprimer } from './operations';

interface Geste {
  quoi: 'vue' | 'noeud' | 'zone' | 'coin' | 'cadre';
  id: string;
  /** Point de départ : sur le plan, ou à l'écran pour la vue. */
  x: number;
  y: number;
  vue: Vue;
  ids: string[];
  ctrl: boolean;
  /** Sélection et schéma au début du geste. */
  base: string[];
  avant: Schema;
  apres: Schema | null;
  bouge: boolean;
}

export interface EditeurReseau {
  schema: Schema;
  selection: Set<string>;
  selectionner: (s: Set<string>) => void;
  modifier: (s: Schema, etape?: string) => void;
  /** Équipement d'où part la liaison en cours (« Lier »), sinon rien. */
  liaison: string | null;
  lier: (id: string | null) => void;
}

export function ToileReseau(p: EditeurReseau & {
  vue: Vue;
  regler: (v: Vue) => void;
  deposer: (genre: Genre, en: { x: number; y: number }) => void;
  renommer: (id: string) => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const geste = useRef<Geste | null>(null);
  const [apercu, setApercu] = useState<Schema | null>(null);
  const [cadre, setCadre] = useState<{ x: number; y: number; l: number; h: number } | null>(null);
  const [menu, setMenu] = useState<{ id: string; quoi: 'noeud' | 'zone' | 'lien'; x: number; y: number } | null>(null);
  const espace = useRef(false);
  const schema = apercu ?? p.schema;
  const z = p.vue.z;
  const selection = [...p.selection];

  const point = (e: { clientX: number; clientY: number }) => {
    const r = svg.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - p.vue.x) / z, y: (e.clientY - r.top - p.vue.y) / z };
  };

  useEffect(() => {
    const touche = (e: KeyboardEvent) => e.code === 'Space' && (espace.current = e.type === 'keydown');
    window.addEventListener('keydown', touche);
    window.addEventListener('keyup', touche);
    return () => {
      window.removeEventListener('keydown', touche);
      window.removeEventListener('keyup', touche);
    };
  }, []);
  // l'équipement d'où partait la liaison a disparu : plus rien à lier
  const { liaison, lier, schema: courant } = p;
  useEffect(() => {
    if (liaison && !courant.noeuds.some((n) => n.id === liaison)) lier(null);
  }, [liaison, lier, courant]);
  useEffect(() => {
    if (!menu) return;
    const fermer = (e: Event) => !(e.target as HTMLElement).closest?.('.menu-contexte') && setMenu(null);
    const echap = (e: KeyboardEvent) => e.key === 'Escape' && setMenu(null);
    window.addEventListener('pointerdown', fermer, true);
    window.addEventListener('keydown', echap);
    return () => {
      window.removeEventListener('pointerdown', fermer, true);
      window.removeEventListener('keydown', echap);
    };
  }, [menu]);

  // la molette doit pouvoir empêcher le zoom de la fenêtre : écouteur non passif
  const molette = useRef<(e: WheelEvent) => void>(() => {});
  molette.current = (e) => {
    e.preventDefault();
    if (!e.ctrlKey) return p.regler({ ...p.vue, x: p.vue.x - (e.shiftKey ? e.deltaY : e.deltaX), y: p.vue.y - (e.shiftKey ? 0 : e.deltaY) });
    const r = svg.current!.getBoundingClientRect();
    const nz = Math.min(4, Math.max(0.2, z * Math.exp(-e.deltaY / 500)));
    const q = point(e);
    p.regler({ z: nz, x: e.clientX - r.left - q.x * nz, y: e.clientY - r.top - q.y * nz });
  };
  useLayoutEffect(() => {
    const el = svg.current!;
    const f = (e: WheelEvent) => molette.current(e);
    el.addEventListener('wheel', f, { passive: false });
    return () => el.removeEventListener('wheel', f);
  }, []);

  function commencer(e: Pointeur, quoi: Geste['quoi'], id = '') {
    svg.current!.setPointerCapture(e.pointerId);
    const q = quoi === 'vue' ? { x: e.clientX, y: e.clientY } : point(e);
    const ctrl = e.ctrlKey || e.shiftKey;
    const ids = quoi !== 'noeud' ? [] : p.selection.has(id) ? selection : ctrl ? [...selection, id] : [id];
    geste.current = { quoi, id, x: q.x, y: q.y, vue: p.vue, ids, ctrl, base: selection, avant: p.schema, apres: null, bouge: false };
  }

  function appui(e: Pointeur) {
    if (e.button === 1 || (e.button === 0 && espace.current)) return commencer(e, 'vue');
    if (e.button !== 0) return;
    // le champ en cours de saisie dans la fiche se valide avant le geste
    (document.activeElement as HTMLElement | null)?.blur?.();
    const cible = e.target as Element;
    const zone = cible.closest<SVGElement>('[data-zone]')?.dataset.zone;
    const noeud = cible.closest<SVGElement>('[data-noeud]')?.dataset.noeud;
    const lien = cible.closest<SVGElement>('[data-lien]')?.dataset.lien;
    if (zone && cible.closest('.uc-schema__coin')) return commencer(e, 'coin', zone);
    if (zone && cible.closest('.uc-schema__bandeau, [data-zone] > text')) return commencer(e, 'zone', zone);
    if (noeud) return commencer(e, 'noeud', noeud);
    if (lien) return p.selectionner(new Set([lien]));
    p.lier(null);
    if (!e.ctrlKey && !e.shiftKey) p.selectionner(new Set());
    commencer(e, 'cadre');
  }

  function bouger(e: Pointeur) {
    const g = geste.current;
    if (!g) return;
    if (g.quoi === 'vue') return p.regler({ ...g.vue, x: g.vue.x + e.clientX - g.x, y: g.vue.y + e.clientY - g.y });
    const q = point(e);
    const [dx, dy] = [q.x - g.x, q.y - g.y];
    // 4 px à l'écran avant de parler d'un glisser
    if (!g.bouge && Math.abs(dx) * z < 4 && Math.abs(dy) * z < 4) return;
    g.bouge = true;
    if (g.quoi === 'cadre') {
      const r = { x: Math.min(g.x, q.x), y: Math.min(g.y, q.y), l: Math.abs(dx), h: Math.abs(dy) };
      setCadre(r);
      p.selectionner(new Set([...(g.ctrl ? g.base : []), ...dansLeCadre(p.schema, r)]));
      return;
    }
    g.apres = g.quoi === 'noeud' ? deplacerNoeuds(p.schema, g.ids, dx, dy) : g.quoi === 'zone' ? bougerZone(p.schema, g.id, dx, dy) : etirerZone(p.schema, g.id, dx, dy);
    setApercu(g.apres);
  }

  function lacher() {
    const g = geste.current;
    geste.current = null;
    setCadre(null);
    setApercu(null);
    // le schéma a changé sous la souris (Suppr, annulation) : le geste est abandonné
    if (!g || g.quoi === 'vue' || g.quoi === 'cadre' || g.avant !== p.schema) return;
    if (g.apres) {
      // un équipement lâché dans une zone en fait partie (les zones d'avant le geste font foi)
      const deplaces = g.ids.map((id) => {
        const n = p.schema.noeuds.find((x) => x.id === id);
        return (n && hoteDe(p.schema, n)?.id) ?? id;
      });
      p.modifier(g.quoi === 'noeud' ? affecterZones(g.apres, deplaces, p.schema) : g.apres);
      p.selectionner(new Set(g.quoi === 'noeud' ? g.ids : [g.id]));
    } else if (g.quoi === 'noeud' && p.liaison && p.liaison !== g.id) {
      p.modifier(relier(p.schema, p.liaison, g.id));
      p.lier(null);
      p.selectionner(new Set([g.id]));
    } else if (g.quoi === 'noeud' && g.ctrl) {
      p.selectionner(new Set(p.selection.has(g.id) ? selection.filter((id) => id !== g.id) : [...selection, g.id]));
    } else p.selectionner(new Set([g.id]));
  }

  function ouvrirMenu(e: Souris) {
    e.preventDefault();
    const d = (e.target as Element).closest<SVGElement>('[data-noeud], [data-zone], [data-lien]')?.dataset;
    if (!d) return setMenu(null);
    const id = (d.noeud ?? d.zone ?? d.lien)!;
    p.lier(null);
    p.selectionner(new Set([id]));
    setMenu({ id, quoi: d.noeud ? 'noeud' : d.zone ? 'zone' : 'lien', x: e.clientX, y: e.clientY });
  }

  const agir = (faire: () => void) => () => {
    setMenu(null);
    faire();
  };

  return (
    <div className="toile">
      <svg
        ref={svg}
        onPointerDown={appui}
        onPointerMove={bouger}
        onPointerUp={lacher}
        onPointerCancel={lacher}
        onContextMenu={ouvrirMenu}
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const genre = e.dataTransfer.getData('text/genre') as Genre;
          if (genre) p.deposer(genre, point(e));
        }}
      >
        <defs>
          <pattern id="grille-reseau" width={PAS * 2 * z} height={PAS * 2 * z} x={p.vue.x} y={p.vue.y} patternUnits="userSpaceOnUse">
            <circle className="grille__point" cx="1" cy="1" r="1" />
          </pattern>
        </defs>
        <rect className="plan" width="100%" height="100%" />
        <rect width="100%" height="100%" fill="url(#grille-reseau)" />
        <g transform={`translate(${p.vue.x} ${p.vue.y}) scale(${z})`}>
          <DessinSchema schema={schema} editeur={{ selection, choix: selection.length === 1 ? selection[0] : null, liaison: p.liaison }} />
          {cadre && <rect className="lasso" x={cadre.x} y={cadre.y} width={cadre.l} height={cadre.h} strokeWidth={1 / z} />}
        </g>
      </svg>
      {!schema.noeuds.length && !schema.zones.length && <p className="toile__vide">Ajoutez un équipement depuis la liste de gauche.</p>}
      {p.liaison && <p className="avis avis--haut">Cliquez l'équipement à relier · Échap pour annuler</p>}
      {menu && (
        <div className="menu__liste menu-contexte" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 180), top: Math.min(menu.y, window.innerHeight - 120) }}>
          {menu.quoi === 'noeud' && (
            <button type="button" role="menuitem" onClick={agir(() => p.lier(menu.id))}>Lier</button>
          )}
          {menu.quoi !== 'lien' && (
            <button type="button" role="menuitem" onClick={agir(() => p.renommer(menu.id))}>Renommer</button>
          )}
          <button type="button" role="menuitem" onClick={agir(() => { p.modifier(supprimer(p.schema, [menu.id])); p.selectionner(new Set()); })}>Supprimer</button>
        </div>
      )}
    </div>
  );
}
