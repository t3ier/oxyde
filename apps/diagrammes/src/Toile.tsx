// La toile : formes, équipements, zones et liaisons d'une page, avec les mêmes gestes pour tous
// (choisir, déplacer, entourer, relier, menu au clic droit).
import { useEffect, useLayoutEffect, useRef, useState, type MouseEvent as Souris, type PointerEvent as Pointeur } from 'react';

import { dansLeCadre, etirerZone, hoteDe, type Genre } from '../../documents/src/schema';
import { DessinPage } from './dessin';
import { gabarit } from './formes';
import { PAS, aimanter, ancre, avecGroupes, cadre, contient, emmenes, inclus, lier, places, ranger, trace, translater, type Bout, type Cote, type Forme, type Page, type Point, type Rect } from './modele';
import { ordre, type Mesure } from './rendu';

export interface Vue { x: number; y: number; z: number }

// `apres` : le résultat du geste, lu au lâcher sans attendre que l'écran l'ait redessiné
type Geste = { avant: Page; apres?: Page; depart: Point; bouge: boolean } & (
  | { mode: 'vue'; vue: Vue }
  | { mode: 'deplacer'; id: string; ids: Set<string>; bascule: boolean }
  | { mode: 'taille'; forme: Forme; poignee: string }
  | { mode: 'coin'; id: string }
  | { mode: 'lien'; de: { forme: string; cote: Cote }; fin: Point }
  | { mode: 'cadre'; fin: Point; garde: Set<string> }
);

const COTES: Cote[] = ['haut', 'droite', 'bas', 'gauche'];
const POIGNEES = ['no', 'n', 'ne', 'e', 'se', 's', 'so', 'o'];
const place = (r: Rect, p: string): Point => ({
  x: p.includes('o') ? r.x : p.includes('e') ? r.x + r.l : r.x + r.l / 2,
  y: p.startsWith('n') ? r.y : p.startsWith('s') ? r.y + r.h : r.y + r.h / 2,
});
const entre = (a: Point, b: Point): Rect => ({ x: Math.min(a.x, b.x), y: Math.min(a.y, b.y), l: Math.abs(b.x - a.x), h: Math.abs(b.y - a.y) });
const touche = (a: Rect, b: Rect) => a.x < b.x + b.l && b.x < a.x + a.l && a.y < b.y + b.h && b.y < a.y + a.h;

export function redimensionner(f: Forme, poignee: string, dx: number, dy: number): Forme {
  let { x, y, l, h } = f;
  if (poignee.includes('e')) l = Math.max(PAS * 2, aimanter(f.l + dx));
  if (poignee.startsWith('s')) h = Math.max(PAS * 2, aimanter(f.h + dy));
  if (poignee.includes('o')) {
    l = Math.max(PAS * 2, aimanter(f.l - dx));
    x = f.x + f.l - l;
  }
  if (poignee.startsWith('n')) {
    h = Math.max(PAS * 2, aimanter(f.h - dy));
    y = f.y + f.h - h;
  }
  return { ...f, x, y, l, h };
}

/** L'élément de la page sous un point de l'écran : son id et ce qu'on en a saisi. */
function trouver(cible: Element): { id: string; zone: boolean; coin: boolean } | null {
  const d = cible.closest<SVGElement>('[data-forme], [data-noeud], [data-zone], [data-lien], [data-trait]')?.dataset;
  if (!d) return null;
  // l'intérieur d'une zone laisse passer : on y entoure des équipements ; son titre et son coin se saisissent
  if (d.zone && !cible.closest('.uc-schema__bandeau, .uc-schema__coin, [data-zone] > text')) return null;
  return { id: (d.forme ?? d.noeud ?? d.zone ?? d.lien ?? d.trait)!, zone: !!d.zone, coin: !!cible.closest('.uc-schema__coin') };
}

export function Toile(p: {
  page: Page;
  selection: Set<string>;
  selectionner: (s: Set<string>) => void;
  /** Enregistre un changement (une étape d'annulation). */
  modifier: (page: Page) => void;
  vue: Vue;
  regler: (v: Vue) => void;
  mesure: Mesure;
  deposerForme: (type: string, en: Point) => void;
  deposerEquipement: (genre: Genre, en: Point) => void;
  /** Forme ou liaison dont le texte est en cours de saisie sur la toile. */
  edition: string | null;
  editer: (id: string | null) => void;
  /** Ouvre la saisie du nom ou du texte, là où elle se fait. */
  renommer: (id: string) => void;
  /** Élément d'où part la liaison en cours (« Lier »). */
  liaison: string | null;
  lierDepuis: (id: string | null) => void;
  dupliquer: () => void;
  supprimer: () => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const geste = useRef<Geste | null>(null);
  const [apercu, setApercu] = useState<Page | null>(null);
  const [, redessiner] = useState(0);
  const [survol, setSurvol] = useState<string | null>(null);
  const [menu, setMenu] = useState<{ id: string; x: number; y: number } | null>(null);
  const espace = useRef(false);
  const page = apercu ?? p.page;
  const ou = places(page);
  const { fonds, dessus } = ordre(page);
  const z = p.vue.z;

  const montrer = (g: Geste, apres: Page) => {
    g.apres = apres;
    setApercu(apres);
  };
  const point = (e: { clientX: number; clientY: number }): Point => {
    const r = svg.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - p.vue.x) / z, y: (e.clientY - r.top - p.vue.y) / z };
  };
  // dans l'ordre du dessin, du dessus vers le dessous
  const noeuds = [...page.schema.noeuds].sort((a, b) => Number(!!hoteDe(page.schema, b)) - Number(!!hoteDe(page.schema, a)));
  const pleins = [...[...dessus].reverse(), ...noeuds].map((x) => x.id);
  const sous = (q: Point): string | undefined => [...pleins, ...[...fonds].reverse().map((f) => f.id)].find((id) => contient(ou.get(id)!, q));

  useEffect(() => {
    const appui = (e: KeyboardEvent) => e.code === 'Space' && (espace.current = e.type === 'keydown');
    const perdu = () => (espace.current = false);
    window.addEventListener('keydown', appui);
    window.addEventListener('keyup', appui);
    window.addEventListener('blur', perdu);
    return () => {
      window.removeEventListener('keydown', appui);
      window.removeEventListener('keyup', appui);
      window.removeEventListener('blur', perdu);
    };
  }, []);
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

  function appui(e: Pointeur) {
    const avant = p.page;
    const commencer = (g: Geste) => {
      svg.current!.setPointerCapture(e.pointerId);
      geste.current = g;
    };
    if (e.button === 1 || (e.button === 0 && espace.current)) return commencer({ mode: 'vue', avant, depart: { x: e.clientX, y: e.clientY }, vue: p.vue, bouge: false });
    if (e.button !== 0) return;
    // la saisie en cours (sur la toile ou dans la fiche) se valide avant le geste
    (document.activeElement as HTMLElement | null)?.blur?.();
    const el = e.target as Element;
    const depart = point(e);
    const commun = { avant, depart, bouge: false };
    const poignee = el.closest<SVGElement>('[data-poignee]')?.dataset.poignee;
    if (poignee && seule) return commencer({ ...commun, mode: 'taille', forme: seule, poignee });
    const prise = el.closest<SVGElement>('[data-attache]')?.dataset;
    if (prise) return commencer({ ...commun, mode: 'lien', de: { forme: prise.attache!, cote: prise.cote as Cote }, fin: depart });
    const cible = trouver(el);
    const plus = e.ctrlKey || e.shiftKey;
    if (!cible) {
      p.lierDepuis(null);
      const garde = plus ? new Set(p.selection) : new Set<string>();
      if (!plus) p.selectionner(garde);
      return commencer({ ...commun, mode: 'cadre', fin: depart, garde });
    }
    if (cible.coin) {
      p.selectionner(new Set([cible.id]));
      return commencer({ ...commun, mode: 'coin', id: cible.id });
    }
    // déjà choisi : rien ne change avant de savoir si c'est un clic ou un glisser
    const deja = p.selection.has(cible.id);
    const choix = deja || p.liaison ? p.selection : avecGroupes(page, [...(plus ? p.selection : []), cible.id]);
    if (choix !== p.selection) p.selectionner(choix);
    commencer({ ...commun, mode: 'deplacer', id: cible.id, ids: emmenes(page, p.liaison ? [cible.id] : choix), bascule: plus && deja });
  }

  function bouger(e: Pointeur) {
    const g = geste.current;
    const q = point(e);
    if (!g) {
      // les points d'attache sont hors de la boîte : elle reste active tant qu'on est près d'elle,
      // même par-dessus une pièce
      const m = 22 / z;
      const pres = (id: string | null | undefined) => {
        const r = id && pleins.includes(id) ? ou.get(id) : undefined;
        return r && contient({ x: r.x - m, y: r.y - m, l: r.l + 2 * m, h: r.h + 2 * m }, q) ? id : undefined;
      };
      const vu = pleins.find((id) => contient(ou.get(id)!, q)) ?? pres(survol) ?? pres(p.selection.size === 1 ? [...p.selection][0] : null) ?? sous(q) ?? null;
      if (vu !== survol) setSurvol(vu);
      return;
    }
    if (g.mode === 'vue') return p.regler({ ...g.vue, x: g.vue.x + e.clientX - g.depart.x, y: g.vue.y + e.clientY - g.depart.y });
    const [dx, dy] = [q.x - g.depart.x, q.y - g.depart.y];
    // 4 px à l'écran avant de parler d'un glisser
    if (!g.bouge && Math.abs(dx) * z < 4 && Math.abs(dy) * z < 4) return;
    g.bouge = true;
    if (g.mode === 'deplacer') montrer(g, translater(g.avant, g.ids, aimanter(dx), aimanter(dy)));
    else if (g.mode === 'coin') montrer(g, { ...g.avant, schema: etirerZone(g.avant.schema, g.id, dx, dy) });
    else if (g.mode === 'taille') {
      const nf = redimensionner(g.forme, g.poignee, dx, dy);
      montrer(g, { ...g.avant, formes: g.avant.formes.map((f) => (f.id === nf.id ? nf : f)) });
    } else {
      g.fin = q;
      if (g.mode === 'lien') setSurvol(sous(q) ?? null);
      redessiner((n) => n + 1);
    }
  }

  function lacher(e: Pointeur) {
    const g = geste.current;
    geste.current = null;
    setApercu(null);
    // la page a changé sous la souris (Suppr, annulation) ou le geste est interrompu : il est abandonné
    if (!g || g.mode === 'vue' || g.avant !== p.page || e.type === 'pointercancel') return;
    if (g.mode === 'deplacer') {
      if (g.apres) p.modifier(ranger(g.apres, g.avant, g.ids));
      else if (p.liaison) {
        if (ou.has(g.id) && g.id !== p.liaison) relierVers({ forme: p.liaison, cote: 'auto' }, { forme: g.id, cote: 'auto' });
        p.lierDepuis(null);
      } else if (g.bascule) {
        const groupe = avecGroupes(page, [g.id]);
        p.selectionner(new Set([...p.selection].filter((id) => !groupe.has(id))));
      } else if (!e.ctrlKey && !e.shiftKey) p.selectionner(avecGroupes(page, [g.id]));
    } else if (g.mode === 'taille' || g.mode === 'coin') {
      if (g.apres) p.modifier(g.apres);
    } else if (g.mode === 'cadre') {
      if (g.bouge) p.selectionner(entoures(entre(g.depart, g.fin), g.garde));
      else redessiner((n) => n + 1);
    } else if (g.mode === 'lien') {
      const cible = sous(g.fin);
      const r = ou.get(g.de.forme);
      // lâché sur son départ ou tout près : rien à relier
      const trop = !r || cible === g.de.forme || (!cible && contient({ x: r.x - 24, y: r.y - 24, l: r.l + 48, h: r.h + 48 }, g.fin));
      if (trop) return redessiner((n) => n + 1);
      // près d'un point d'attache : ce côté ; ailleurs sur la forme : côté choisi selon la position
      const vise = cible ? ou.get(cible)! : null;
      const cote = vise && COTES.find((c) => Math.hypot(ancre(vise, c).x - g.fin.x, ancre(vise, c).y - g.fin.y) < 14 / z);
      relierVers(g.de, cible ? { forme: cible, cote: cote ?? 'auto' } : { x: aimanter(g.fin.x), y: aimanter(g.fin.y) });
    }
  }

  function relierVers(a: Bout, b: Bout) {
    const r = lier(p.page, a, b);
    if (!r.id) return;
    p.modifier(r.page);
    p.selectionner(new Set([r.id]));
  }

  /** Ce que touche le cadre de sélection ; pièces, zones et liaisons seulement entières. */
  function entoures(r: Rect, garde: Set<string>): Set<string> {
    const s = new Set(garde);
    page.formes.forEach((f) => (gabarit(f.type).conteneur ? inclus(f, r) : touche(f, r)) && s.add(f.id));
    dansLeCadre(page.schema, r).forEach((id) => s.add(id));
    page.schema.zones.forEach((x) => inclus(x, r) && s.add(x.id));
    page.liens.forEach((l) => trace(l, ou)?.every((q) => contient(r, q)) && s.add(l.id));
    return avecGroupes(page, s);
  }

  function ouvrirMenu(e: Souris) {
    e.preventDefault();
    const cible = trouver(e.target as Element);
    if (!cible) return setMenu(null);
    p.lierDepuis(null);
    if (!p.selection.has(cible.id)) p.selectionner(avecGroupes(page, [cible.id]));
    setMenu({ id: cible.id, x: e.clientX, y: e.clientY });
  }
  const agir = (faire: () => void) => () => {
    setMenu(null);
    faire();
  };

  const g = geste.current;
  const lasso = g?.mode === 'cadre' && g.bouge ? entre(g.depart, g.fin) : null;
  const selection = lasso && g?.mode === 'cadre' ? entoures(lasso, g.garde) : p.selection;
  const unique = selection.size === 1 ? [...selection][0] : null;
  const seule = page.formes.find((f) => f.id === unique);
  const choisies = page.formes.filter((f) => selection.has(f.id));
  const actif = g && g.mode !== 'lien' ? null : p.liaison ? null : (survol ?? unique);
  const attaches = actif ? ou.get(actif) : undefined;
  const enEdition = p.edition ? (page.formes.find((f) => f.id === p.edition) ?? page.liens.find((l) => l.id === p.edition)) : undefined;
  const boiteTexte = enEdition && ('l' in enEdition ? enEdition : cadre((trace(enEdition, ou) ?? []).map((q) => ({ ...q, l: 0, h: 0 }))));
  const vide = !page.formes.length && !page.liens.length && !page.schema.noeuds.length && !page.schema.zones.length;

  return (
    <div className="toile">
      <svg
        ref={svg}
        className={p.liaison ? 'toile--lier' : undefined}
        onPointerDown={appui}
        onPointerMove={bouger}
        onPointerUp={lacher}
        onPointerCancel={lacher}
        onPointerLeave={() => !geste.current && setSurvol(null)}
        onContextMenu={ouvrirMenu}
        // un élément atteint avec Tab se choisit avec Entrée
        onKeyDown={(e) => {
          const cible = e.key === 'Enter' && trouver((e.target as Element).querySelector('.uc-schema__bandeau') ?? (e.target as Element));
          if (cible) p.selectionner(new Set([cible.id]));
        }}
        // le pointeur est capturé par la toile : le double-clic arrive ici, pas sur l'élément
        onDoubleClick={() => unique && p.renommer(unique)}
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const type = e.dataTransfer.getData('text/forme');
          const genre = e.dataTransfer.getData('text/genre') as Genre;
          if (type) p.deposerForme(type, point(e));
          else if (genre) p.deposerEquipement(genre, point(e));
        }}
      >
        <defs>
          <pattern id="grille" width={PAS * 2 * z} height={PAS * 2 * z} x={p.vue.x} y={p.vue.y} patternUnits="userSpaceOnUse">
            <circle className="grille__point" cx="1" cy="1" r="1" />
          </pattern>
        </defs>
        <rect className="plan" width="100%" height="100%" />
        {z >= 0.5 && <rect width="100%" height="100%" fill="url(#grille)" />}
        <g transform={`translate(${p.vue.x} ${p.vue.y}) scale(${z})`}>
          <DessinPage page={page} mesure={p.mesure} editeur={{ selection: [...selection], liaison: p.liaison, edition: p.edition }} />
          {choisies.map((f) => (
            <rect key={f.id} className="choix" x={f.x} y={f.y} width={f.l} height={f.h} strokeWidth={1.5 / z} />
          ))}
          {seule &&
            !p.liaison &&
            POIGNEES.map((c) => (
              <rect key={c} className={`poignee poignee--${c}`} data-poignee={c} x={place(seule, c).x - 4 / z} y={place(seule, c).y - 4 / z} width={8 / z} height={8 / z} strokeWidth={1 / z} />
            ))}
          {attaches &&
            COTES.map((c) => {
              const a = ancre(attaches, c);
              const ecart = 14 / z;
              return <circle key={c} className="attache" data-attache={actif!} data-cote={c} cx={a.x + (c === 'gauche' ? -ecart : c === 'droite' ? ecart : 0)} cy={a.y + (c === 'haut' ? -ecart : c === 'bas' ? ecart : 0)} r={5 / z} />;
            })}
          {g?.mode === 'lien' && g.bouge && ou.has(g.de.forme) && (
            <line className="provisoire" x1={ancre(ou.get(g.de.forme)!, g.de.cote).x} y1={ancre(ou.get(g.de.forme)!, g.de.cote).y} x2={g.fin.x} y2={g.fin.y} strokeWidth={1.5 / z} />
          )}
          {lasso && <rect className="lasso" x={lasso.x} y={lasso.y} width={lasso.l} height={lasso.h} strokeWidth={1 / z} />}
        </g>
      </svg>
      {vide && <p className="toile__vide">Ajoutez un équipement ou une forme depuis la liste de gauche.</p>}
      {p.liaison && <p className="avis avis--haut">Cliquez l'élément à relier · Échap pour annuler</p>}
      {menu && (
        <div className="menu__liste menu-contexte" role="menu" style={{ left: Math.min(menu.x, window.innerWidth - 210), top: Math.min(menu.y, window.innerHeight - 150) }}>
          {selection.size === 1 && ou.has(menu.id) && (
            <button type="button" role="menuitem" onClick={agir(() => p.lierDepuis(menu.id))}>Lier</button>
          )}
          {selection.size === 1 && (
            <button type="button" role="menuitem" onClick={agir(() => p.renommer(menu.id))}>{enTexte(page, menu.id) ? 'Écrire' : 'Renommer'}</button>
          )}
          {!estLiaison(page, menu.id) && <button type="button" role="menuitem" onClick={agir(p.dupliquer)}>Dupliquer</button>}
          <button type="button" role="menuitem" onClick={agir(p.supprimer)}>Supprimer</button>
        </div>
      )}
      {enEdition && boiteTexte && (
        <textarea
          key={enEdition.id}
          className="saisie"
          aria-label="Texte"
          autoFocus
          defaultValue={enEdition.texte}
          style={{ left: p.vue.x + (boiteTexte.x + boiteTexte.l / 2) * z - Math.max(160, boiteTexte.l * z) / 2, top: p.vue.y + (boiteTexte.y + boiteTexte.h / 2) * z - 34, width: Math.max(160, boiteTexte.l * z) }}
          onFocus={(e) => e.target.select()}
          onKeyDown={(e) => {
            e.stopPropagation();
            if (e.key === 'Escape' || (e.key === 'Enter' && !e.shiftKey)) {
              e.preventDefault();
              e.currentTarget.blur();
            }
          }}
          onBlur={(e) => {
            const texte = e.target.value;
            if (texte !== enEdition.texte) {
              p.modifier({ ...p.page, formes: p.page.formes.map((f) => (f.id === enEdition.id ? { ...f, texte } : f)), liens: p.page.liens.map((l) => (l.id === enEdition.id ? { ...l, texte } : l)) });
            }
            p.editer(null);
          }}
        />
      )}
    </div>
  );
}

/** Forme ou liaison libre : elle porte un texte ; un équipement ou une zone porte un nom. */
export const enTexte = (page: Page, id: string) => page.formes.some((f) => f.id === id) || estLiaison(page, id);
const estLiaison = (page: Page, id: string) => page.liens.some((l) => l.id === id) || page.schema.liens.some((l) => l.id === id);
