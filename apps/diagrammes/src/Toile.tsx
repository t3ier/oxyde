// La page en cours : dessin, sélection, déplacement, redimensionnement, liaisons et texte.
import { useEffect, useLayoutEffect, useRef, useState, type PointerEvent as PointeurReact } from 'react';

import { gabarit } from './formes';
import { PAS, aimanter, ancre, attache, avecGroupes, cadre, contient, deplacer, inclus, nouvelId, trace, type Bout, type Cote, type Forme, type Lien, type Page, type Point, type Rect } from './modele';
import { ordre, points, svgForme, svgLien, type Mesure } from './rendu';

export interface Vue { x: number; y: number; z: number }

type Geste =
  | { mode: 'vue'; depart: Point; vue: Vue }
  | { mode: 'deplacer'; depart: Point; ids: Set<string> }
  | { mode: 'taille'; depart: Point; forme: Forme; poignee: string }
  | { mode: 'lien'; de: Bout; fin: Point }
  | { mode: 'cadre'; depart: Point; fin: Point; garde: Set<string> };

const COTES: Cote[] = ['haut', 'droite', 'bas', 'gauche'];
const POIGNEES = ['no', 'n', 'ne', 'e', 'se', 's', 'so', 'o'];
const place = (r: Rect, p: string): Point => ({
  x: p.includes('o') ? r.x : p.includes('e') ? r.x + r.l : r.x + r.l / 2,
  y: p.startsWith('n') ? r.y : p.startsWith('s') ? r.y + r.h : r.y + r.h / 2,
});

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

/** Valide la saisie en cours (son `onBlur` écrit le texte) avant tout autre geste. */
const validerSaisie = () => (document.activeElement as HTMLElement | null)?.matches('.saisie') && (document.activeElement as HTMLElement).blur();

export function Toile(p: {
  page: Page;
  selection: Set<string>;
  selectionner: (s: Set<string>) => void;
  /** Enregistre un changement (une étape d'annulation). */
  modifier: (page: Page) => void;
  vue: Vue;
  regler: (v: Vue) => void;
  mesure: Mesure;
  deposer: (type: string, en: Point) => void;
  edition: string | null;
  editer: (id: string | null) => void;
}) {
  const svg = useRef<SVGSVGElement>(null);
  const geste = useRef<Geste | null>(null);
  const [apercu, setApercu] = useState<Page | null>(null);
  const [, redessiner] = useState(0);
  const [survol, setSurvol] = useState<string | null>(null);
  const espace = useRef(false);
  const page = apercu ?? p.page;
  const formes = new Map(page.formes.map((f) => [f.id, f]));
  const { fonds, liens, dessus } = ordre(page);
  const z = p.vue.z;

  const point = (e: { clientX: number; clientY: number }): Point => {
    const r = svg.current!.getBoundingClientRect();
    return { x: (e.clientX - r.left - p.vue.x) / z, y: (e.clientY - r.top - p.vue.y) / z };
  };
  const sous = (q: Point) => [...dessus].reverse().find((f) => contient(f, q)) ?? [...fonds].reverse().find((f) => contient(f, q));

  useEffect(() => {
    const touche = (e: KeyboardEvent) => e.code === 'Space' && (espace.current = e.type === 'keydown');
    window.addEventListener('keydown', touche);
    window.addEventListener('keyup', touche);
    return () => {
      window.removeEventListener('keydown', touche);
      window.removeEventListener('keyup', touche);
    };
  }, []);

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

  const commencer = (e: PointeurReact, g: Geste) => {
    e.stopPropagation();
    svg.current!.setPointerCapture(e.pointerId);
    geste.current = g;
  };

  const surForme = (e: PointeurReact, id: string) => {
    if (e.button !== 0 || espace.current) return;
    validerSaisie();
    const deja = p.selection.has(id);
    let s = e.shiftKey || e.ctrlKey ? new Set(p.selection) : deja ? new Set(p.selection) : new Set<string>();
    if ((e.shiftKey || e.ctrlKey) && deja) s.delete(id);
    else s.add(id);
    s = avecGroupes(page, s);
    p.selectionner(s);
    // une zone emmène les formes qu'elle contient
    const emmenes = new Set(s);
    for (const f of page.formes) {
      if (s.has(f.id) && gabarit(f.type).conteneur) page.formes.forEach((g) => g !== f && inclus(g, f) && emmenes.add(g.id));
    }
    commencer(e, { mode: 'deplacer', depart: point(e), ids: emmenes });
  };

  const surFond = (e: PointeurReact) => {
    validerSaisie();
    if (e.button === 1 || espace.current) return commencer(e, { mode: 'vue', depart: { x: e.clientX, y: e.clientY }, vue: p.vue });
    if (e.button !== 0) return;
    const garde = e.shiftKey || e.ctrlKey ? new Set(p.selection) : new Set<string>();
    p.selectionner(garde);
    const q = point(e);
    commencer(e, { mode: 'cadre', depart: q, fin: q, garde });
  };

  const bouger = (e: PointeurReact) => {
    const g = geste.current;
    if (!g) {
      // les points d'attache sont hors de la forme : elle reste active tant qu'on est près d'elle,
      // même par-dessus une zone
      const q = point(e);
      const m = 22 / z;
      const pres = (id: string | null | undefined) => {
        const f = dessus.find((x) => x.id === id);
        return f && contient({ x: f.x - m, y: f.y - m, l: f.l + 2 * m, h: f.h + 2 * m }, q) ? f.id : undefined;
      };
      const directe = [...dessus].reverse().find((f) => contient(f, q))?.id;
      setSurvol(directe ?? pres(survol) ?? pres(p.selection.size === 1 ? [...p.selection][0] : null) ?? sous(q)?.id ?? null);
      return;
    }
    if (g.mode === 'vue') return p.regler({ ...g.vue, x: g.vue.x + e.clientX - g.depart.x, y: g.vue.y + e.clientY - g.depart.y });
    const q = point(e);
    if (g.mode === 'deplacer') {
      const [dx, dy] = [aimanter(q.x - g.depart.x), aimanter(q.y - g.depart.y)];
      setApercu(dx || dy ? deplacer(p.page, g.ids, dx, dy) : null);
    } else if (g.mode === 'taille') {
      const nf = redimensionner(g.forme, g.poignee, q.x - g.depart.x, q.y - g.depart.y);
      setApercu({ ...p.page, formes: p.page.formes.map((f) => (f.id === nf.id ? nf : f)) });
    } else {
      g.fin = q;
      if (g.mode === 'lien') setSurvol(sous(q)?.id ?? null);
      redessiner((n) => n + 1);
    }
  };

  const finir = () => {
    const g = geste.current;
    geste.current = null;
    if (!g) return;
    if (apercu) {
      p.modifier(apercu);
      setApercu(null);
    } else if (g.mode === 'cadre') {
      const r = { x: Math.min(g.depart.x, g.fin.x), y: Math.min(g.depart.y, g.fin.y), l: Math.abs(g.fin.x - g.depart.x), h: Math.abs(g.fin.y - g.depart.y) };
      const s = new Set(g.garde);
      page.formes.forEach((f) => inclus(f, r) && s.add(f.id));
      page.liens.forEach((l) => trace(l, formes)?.every((q) => contient(r, q)) && s.add(l.id));
      p.selectionner(avecGroupes(page, s));
    } else if (g.mode === 'lien') {
      const cible = sous(g.fin);
      const depart = attache(g.de) ? g.de.forme : null;
      if (cible?.id === depart && cible) return redessiner((n) => n + 1);
      if (!cible && depart) {
        const f = formes.get(depart)!;
        if (Math.hypot(g.fin.x - (f.x + f.l / 2), g.fin.y - (f.y + f.h / 2)) < Math.max(f.l, f.h) / 2 + 24) return redessiner((n) => n + 1);
      }
      // près d'un point d'attache : ce côté ; ailleurs sur la forme : côté choisi selon la position
      const cote = cible && COTES.find((c) => Math.hypot(ancre(cible, c).x - g.fin.x, ancre(cible, c).y - g.fin.y) < 14 / z);
      const b: Bout = cible ? { forme: cible.id, cote: cote ?? 'auto' } : { x: aimanter(g.fin.x), y: aimanter(g.fin.y) };
      const lien: Lien = { id: nouvelId(), a: g.de, b, texte: '', trait: '#3a3f4b', epaisseur: 1.5, tirets: false, debut: 'aucune', fin: 'aucune', route: 'angle' };
      p.modifier({ ...p.page, liens: [...p.page.liens, lien] });
      p.selectionner(new Set([lien.id]));
    }
  };

  const seule = p.selection.size === 1 ? formes.get([...p.selection][0]) : undefined;
  const attaches = survol ? formes.get(survol) : seule;
  const g = geste.current;
  const choisies = page.formes.filter((f) => p.selection.has(f.id));
  const enEdition = p.edition ? (formes.get(p.edition) ?? page.liens.find((l) => l.id === p.edition)) : undefined;
  const boiteTexte = enEdition && ('l' in enEdition ? enEdition : cadre((trace(enEdition, formes) ?? []).map((q) => ({ ...q, l: 0, h: 0 }))));

  const dessinForme = (f: Forme) => (
    <g key={f.id} data-id={f.id} onPointerDown={(e) => surForme(e, f.id)}>
      <rect x={f.x} y={f.y} width={f.l} height={f.h} fill="transparent" />
      <g dangerouslySetInnerHTML={{ __html: svgForme(p.edition === f.id ? { ...f, texte: '' } : f, p.mesure) }} />
    </g>
  );

  return (
    <div className="toile">
      <svg
        ref={svg}
        onPointerDown={surFond}
        onPointerMove={bouger}
        onPointerUp={finir}
        // le pointeur est capturé par la page : le double-clic arrive ici, pas sur la forme
        onDoubleClick={(e) => {
          const id = sous(point(e))?.id ?? (p.selection.size === 1 ? [...p.selection][0] : undefined);
          if (id) p.editer(id);
        }}
        onDragOver={(e) => e.preventDefault()}
        onDrop={(e) => {
          e.preventDefault();
          const type = e.dataTransfer.getData('text/forme');
          if (type) p.deposer(type, point(e));
        }}
      >
        <defs>
          <pattern id="grille" width={PAS * 2 * z} height={PAS * 2 * z} x={p.vue.x} y={p.vue.y} patternUnits="userSpaceOnUse">
            <circle cx="0.5" cy="0.5" r="0.8" fill="#c9ceda" />
          </pattern>
        </defs>
        <rect width="100%" height="100%" fill="#ffffff" />
        <rect width="100%" height="100%" fill="url(#grille)" />
        <g transform={`translate(${p.vue.x} ${p.vue.y}) scale(${z})`}>
          {fonds.map(dessinForme)}
          {liens.map((l) => {
            const t = trace(l, formes);
            if (!t) return null;
            return (
              <g key={l.id} data-id={l.id} onPointerDown={(e) => surForme(e, l.id)}>
                {p.selection.has(l.id) && <polyline className="halo" points={points(t)} strokeWidth={l.epaisseur + 6} />}
                <polyline points={points(t)} fill="none" stroke="transparent" strokeWidth={12 / z} />
                <g dangerouslySetInnerHTML={{ __html: svgLien(p.edition === l.id ? { ...l, texte: '' } : l, formes, p.mesure) }} />
              </g>
            );
          })}
          {dessus.map(dessinForme)}
          {choisies.map((f) => (
            <rect key={f.id} className="choix" x={f.x} y={f.y} width={f.l} height={f.h} strokeWidth={1.5 / z} />
          ))}
          {seule &&
            POIGNEES.map((c) => (
              <rect key={c} className={`poignee poignee--${c}`} x={place(seule, c).x - 4 / z} y={place(seule, c).y - 4 / z} width={8 / z} height={8 / z} strokeWidth={1 / z} onPointerDown={(e) => commencer(e, { mode: 'taille', depart: point(e), forme: seule, poignee: c })} />
            ))}
          {attaches &&
            COTES.map((c) => {
              const a = ancre(attaches, c);
              const ecart = 14 / z;
              const q = { x: a.x + (c === 'gauche' ? -ecart : c === 'droite' ? ecart : 0), y: a.y + (c === 'haut' ? -ecart : c === 'bas' ? ecart : 0) };
              return <circle key={c} className="attache" cx={q.x} cy={q.y} r={5 / z} onPointerDown={(e) => commencer(e, { mode: 'lien', de: { forme: attaches.id, cote: c }, fin: point(e) })} />;
            })}
          {g?.mode === 'lien' && attache(g.de) && formes.has(g.de.forme) && g.de.cote !== 'auto' && (
            <line className="provisoire" x1={ancre(formes.get(g.de.forme)!, g.de.cote).x} y1={ancre(formes.get(g.de.forme)!, g.de.cote).y} x2={g.fin.x} y2={g.fin.y} strokeWidth={1.5 / z} />
          )}
          {g?.mode === 'cadre' && <rect className="lasso" x={Math.min(g.depart.x, g.fin.x)} y={Math.min(g.depart.y, g.fin.y)} width={Math.abs(g.fin.x - g.depart.x)} height={Math.abs(g.fin.y - g.depart.y)} strokeWidth={1 / z} />}
        </g>
      </svg>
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
