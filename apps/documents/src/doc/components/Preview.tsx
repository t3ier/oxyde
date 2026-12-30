import { memo, useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState } from 'react';
import type { Audit, Config, PreviewResult, RenderPayload } from '../types';
import { Alerte, IconButton } from './ui';

const ZOOMS = [0.5, 0.75, 1, 1.25, 1.5, 2];
/** pages (numérotées à partir de 1) demandées au premier calcul, avant de savoir lesquelles sont à l'écran */
const PREMIERES_PAGES = [1, 2, 3, 4];

interface Props {
  sessionId: string;
  audit: Audit;
  config: Config;
  /** construit les données du rapport ; fonction stable (appelée dans le délai de l'aperçu, une fois par rafale) */
  construire: (audit: Audit, config: Config) => RenderPayload;
  focusChapter: string | null;
  /** compteur des clics sur un chapitre (barre, pied de page, recherche…) : un clic sur le chapitre déjà ouvert ramène aussi l'aperçu à son titre */
  aller?: number;
  /** clic dans l'aperçu : ouvre le chapitre situé à cet endroit */
  onPick: (chapterId: string) => void;
  /** chapitre qui reçoit une zone cliquable (absent : tous) ; fonction stable */
  canPick?: (chapterId: string) => boolean;
  /** les données du rapport ne peuvent pas être calculées (message), ou de nouveau (null) */
  onCalcError?: (message: string | null) => void;
}

interface Page {
  tid: string;
  w: number;
  h: number;
  /** image de la page ; vide : pas encore reçue (« à demander » quand la page approche de l'écran) */
  url: string;
}

interface Zone {
  id: string;
  title: string;
  /** haut et hauteur du titre, en points de la page */
  top: number;
  height: number;
  /** bord gauche du titre (absent : marges de la feuille de style) */
  left?: number;
}

/** Repère d'un chapitre ; `top`, `bottom` et `x` (cadre exact du titre) depuis le gabarit 18. */
type Repere = PreviewResult['marks'][number] & { top?: number; bottom?: number; x?: number };
/** Marge autour du cadre du titre, en points : couvre les jambages des lettres. */
const MARGE_ZONE = 3;

/** Données construites pour un état de l'audit. */
interface Construit {
  audit: Audit;
  config: Config;
  payload: RenderPayload;
  json: string;
  titles: Map<string, string>;
}

const texte = (e: unknown) => (e instanceof Error ? e.message : String(e));
const AUCUNE_ZONE: Zone[] = [];

/**
 * Une page de l'aperçu. Le SVG reçu est dessiné une fois dans une image fixe : le défilement ne
 * redessine plus rien. Seules les pages proches de l'écran sont dessinées, les autres libèrent leur mémoire.
 */
const PageView = memo(function PageView({ page, index, zoom, zones, onOpen, onNear }: { page: Page; index: number; zoom: number; zones: Zone[]; onOpen: (chapterId: string) => void; onNear: (index: number, near: boolean) => void }) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const [near, setNear] = useState(false);
  // proportions de la page, calculées : posées par le DOM (COD-2)
  useLayoutEffect(() => void box.current?.style.setProperty('aspect-ratio', `${page.w} / ${page.h}`), [page.w, page.h]);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const io = new IntersectionObserver(
      ([e]) => {
        setNear(e.isIntersecting);
        onNear(index, e.isIntersecting);
      },
      { root: el.closest('.preview-scroll'), rootMargin: '120% 0px' },
    );
    io.observe(el);
    return () => {
      io.disconnect();
      onNear(index, false);
    };
  }, [index, onNear]);
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    if (!near || !page.url) {
      c.width = 0;
      c.height = 0;
      return;
    }
    let stale = false;
    const img = new Image();
    img.onload = () => {
      if (stale || !box.current) return;
      const px = Math.min(2600, Math.max(700, Math.round(box.current.clientWidth * window.devicePixelRatio)));
      c.width = px;
      c.height = Math.round((px * page.h) / page.w);
      c.getContext('2d')?.drawImage(img, 0, 0, c.width, c.height);
    };
    img.src = page.url;
    return () => {
      stale = true;
    };
  }, [near, page.url, page.w, page.h, zoom]);
  return (
    <div ref={box} className="preview-page" data-page={index + 1}>
      <canvas ref={canvas} role="img" aria-label={`Page ${index + 1}`} />
      {zones.map((z) => (
        <button
          key={z.id}
          type="button"
          className="preview-zone"
          ref={(el) => void (el && Object.assign(el.style, { top: `${(z.top / page.h) * 100}%`, height: `${(z.height / page.h) * 100}%`, ...(z.left === undefined ? {} : { left: `${(z.left / page.w) * 100}%`, width: `${(Math.max(0, page.w - 2 * z.left) / page.w) * 100}%` }) }))}
          data-bulle={`Ouvrir « ${z.title} » dans l'éditeur`} aria-label={`Ouvrir ${z.title}`} onClick={() => onOpen(z.id)} />
      ))}
    </div>
  );
});

/**
 * Aperçu du rapport. Chaque page est une image identifiée par l'empreinte de son contenu :
 * à chaque modification, seules les pages dont l'empreinte a changé sont redemandées et redessinées,
 * et seulement celles qui sont près de l'écran ; les autres le sont quand on s'en approche.
 * Les données du rapport sont construites ici, dans le délai qui regroupe la frappe : une fois par
 * rafale, et aucun appel à l'hôte quand elles n'ont pas changé.
 */
export function Preview({ sessionId, audit, config, construire, focusChapter, aller = 0, onPick, canPick, onCalcError }: Props) {
  const [pages, setPages] = useState<Page[]>([]);
  const [marks, setMarks] = useState<PreviewResult['marks']>([]);
  const [titles, setTitles] = useState<Map<string, string>>(() => new Map());
  const [error, setError] = useState('');
  const [calcError, setCalcError] = useState('');
  const [busy, setBusy] = useState(false);
  const [zoom, setZoom] = useState(1);
  const scroller = useRef<HTMLDivElement>(null);
  const latest = useRef({ audit, config, sessionId });
  const running = useRef(false);
  const dirty = useRef(false);
  const mounted = useRef(true);
  const picked = useRef<string | null>(null);
  const cache = useRef(new Map<string, string>()); // empreinte → image
  const built = useRef<Construit | null>(null);
  /** dernier envoi réussi : session et données (chaîne JSON) */
  const sent = useRef<{ sessionId: string; json: string } | null>(null);
  /** pages déjà demandées pour ces données (une page refusée n'est pas redemandée en boucle) */
  const asked = useRef(new Set<string>());
  const near = useRef(new Set<number>()); // pages (à partir de 1) proches de l'écran
  const pagesRef = useRef<Page[]>([]);
  const missingTimer = useRef<ReturnType<typeof setTimeout> | null>(null);
  const runRef = useRef<() => Promise<void>>(async () => {});
  const calcErrorRef = useRef(onCalcError);
  calcErrorRef.current = onCalcError;

  latest.current = { audit, config, sessionId };
  pagesRef.current = pages;

  useEffect(() => {
    mounted.current = true;
    const urls = cache.current;
    return () => {
      mounted.current = false;
      urls.forEach((u) => URL.revokeObjectURL(u));
      urls.clear();
      if (missingTimer.current) clearTimeout(missingTimer.current);
    };
  }, []);

  /** Page sans image et pas encore demandée pour ces données. */
  const aDemander = (n: number) => {
    const p = pagesRef.current[n - 1];
    return !!p && !p.url && !asked.current.has(p.tid);
  };
  /**
   * Pages près de l'écran dont l'image manque, avec leurs voisines sans image (deux avant, trois après) :
   * pendant un défilement, un seul appel couvre les pages qui vont suivre.
   */
  const missing = () => {
    const out = new Set<number>();
    for (const n of near.current) if (aDemander(n)) for (let k = n - 2; k <= n + 3; k++) if (aDemander(k)) out.add(k);
    return [...out].sort((a, b) => a - b);
  };

  runRef.current = async () => {
    if (running.current) {
      dirty.current = true;
      return;
    }
    running.current = true;
    setBusy(true);
    try {
      do {
        dirty.current = false;
        const { audit: a, config: c, sessionId: sid } = latest.current;
        // 1. données du rapport, une fois par état de l'audit
        if (built.current?.audit !== a || built.current?.config !== c) {
          try {
            const payload = construire(a, c);
            const json = JSON.stringify(payload);
            const list = (payload.data as { chapters?: { id: string; title: string }[] } | null)?.chapters ?? [];
            built.current = { audit: a, config: c, payload, json, titles: new Map(list.map((x) => [x.id, x.title])) };
            setCalcError('');
            calcErrorRef.current?.(null);
          } catch (e) {
            console.error("Aperçu : données du rapport impossibles à calculer :", e);
            built.current = null;
            setCalcError(texte(e));
            calcErrorRef.current?.(texte(e));
            continue;
          }
        }
        const b = built.current!;
        // 2. rien de neuf à demander : aucun appel
        const same = sent.current?.sessionId === sid && sent.current.json === b.json;
        const manquantes = same ? missing() : [];
        if (same && !manquantes.length) continue;
        if (!same) asked.current.clear();
        const wanted = same ? manquantes : near.current.size ? [...near.current].sort((x, y) => x - y) : PREMIERES_PAGES;
        try {
          // l'hôte compte les pages à partir de 0 (ici : à partir de 1, comme les repères et data-page)
          const res = await window.api.renderPreview(sid, b.payload, [...cache.current.keys()], wanted.map((n) => n - 1));
          if (!mounted.current) return;
          const next: Page[] = res.pages.map((p) => {
            let url = cache.current.get(p.tid);
            if (p.svg) {
              if (url) URL.revokeObjectURL(url);
              url = URL.createObjectURL(new Blob([p.svg], { type: 'image/svg+xml' }));
              cache.current.set(p.tid, url);
            }
            return { tid: p.tid, w: p.w, h: p.h, url: url ?? '' };
          });
          wanted.forEach((n) => next[n - 1] && asked.current.add(next[n - 1].tid));
          // les images des pages disparues sont libérées
          const used = new Set(next.map((p) => p.tid));
          for (const [tid, url] of cache.current) {
            if (!used.has(tid)) {
              URL.revokeObjectURL(url);
              cache.current.delete(tid);
            }
          }
          sent.current = { sessionId: sid, json: b.json };
          pagesRef.current = next;
          setPages(next);
          setMarks(res.marks);
          setTitles(b.titles);
          setError('');
          // des pages proches de l'écran sans image (la mise en page a bougé) : nouvel appel groupé
          if (missing().length) dirty.current = true;
        } catch (e) {
          console.error("Aperçu : génération impossible :", e);
          if (mounted.current) setError(texte(e));
        }
      } while (dirty.current && mounted.current);
    } finally {
      running.current = false;
      if (mounted.current) setBusy(false);
    }
  };

  useEffect(() => {
    // premier affichage immédiat, puis léger délai pour regrouper la frappe
    const t = setTimeout(() => void runRef.current(), pagesRef.current.length === 0 ? 0 : 250);
    return () => clearTimeout(t);
  }, [audit, config, sessionId]);

  /** Une page approche de l'écran ou s'en éloigne ; sans image, elle est demandée (appel groupé). */
  const onNear = useCallback((index: number, isNear: boolean) => {
    if (isNear) near.current.add(index + 1);
    else near.current.delete(index + 1);
    const p = pagesRef.current[index];
    if (!isNear || !p || p.url || asked.current.has(p.tid)) return;
    if (missingTimer.current) clearTimeout(missingTimer.current);
    missingTimer.current = setTimeout(() => void runRef.current(), 120);
  }, []);

  // Suit le chapitre sélectionné à gauche (sauf si la sélection vient d'un clic dans l'aperçu)
  // Une demande de défilement reste en attente tant que les repères du gabarit ou la page ne sont pas arrivés
  // (clic juste après l'ouverture, ou pendant un nouveau calcul) ; elle s'exécute dès qu'ils le sont.
  const enAttente = useRef(false);
  const defiler = () => {
    if (!enAttente.current || !focusChapter || !scroller.current) return;
    const mark: Repere | undefined = marks.find((m) => m.id === focusChapter);
    const el = mark && scroller.current.querySelector<HTMLElement>(`[data-page="${mark.page}"]`);
    if (!mark || !el) return;
    enAttente.current = false;
    const scale = el.clientWidth / (pages[mark.page - 1]?.w ?? 596);
    // position de la page mesurée dans la zone de défilement elle-même (offsetTop dépend du parent positionné)
    const top = scroller.current.scrollTop + el.getBoundingClientRect().top - scroller.current.getBoundingClientRect().top;
    const haut = typeof mark.top === 'number' ? mark.top - 16 : mark.y - 70;
    scroller.current.scrollTo({ top: Math.max(0, top + haut * scale), behavior: 'smooth' });
  };
  useEffect(() => {
    if (!focusChapter) return;
    if (picked.current === focusChapter) {
      picked.current = null;
      return;
    }
    enAttente.current = true;
    defiler();
  }, [focusChapter, aller]);
  useEffect(defiler, [marks, pages.length]);

  // Titres de chapitre : les seules zones cliquables de l'aperçu, calées sur le cadre du titre que donne le
  // gabarit (repère d'un gabarit plus ancien : estimé depuis le point posé sous le titre). Triées de haut en
  // bas ; une zone commence au plus tôt à la fin de la précédente de la même page.
  const zones = useMemo(() => {
    const byPage = new Map<number, Zone[]>();
    const sorted = (marks as Repere[]).filter((m) => titles.has(m.id) && (!canPick || canPick(m.id))).sort((a, b) => a.page - b.page || a.y - b.y);
    for (const m of sorted) {
      const list = byPage.get(m.page) ?? [];
      const before = list[list.length - 1];
      const cadre = typeof m.top === 'number' && typeof m.bottom === 'number' && m.bottom > m.top;
      const end = cadre ? m.bottom! + MARGE_ZONE : m.y + 4;
      const top = Math.max(0, cadre ? m.top! - MARGE_ZONE : m.y - (m.level === 1 ? 62 : 34), before ? before.top + before.height : 0);
      if (end <= top) continue;
      const left = cadre && typeof m.x === 'number' ? Math.max(0, m.x - MARGE_ZONE) : undefined;
      list.push({ id: m.id, title: titles.get(m.id) ?? '', top, height: end - top, left });
      byPage.set(m.page, list);
    }
    return byPage;
  }, [marks, titles, canPick]);

  const open = useCallback(
    (id: string) => {
      picked.current = id;
      onPick(id);
    },
    [onPick],
  );

  const step = (dir: -1 | 1) => {
    const i = ZOOMS.findIndex((z) => z >= zoom - 0.001);
    setZoom(ZOOMS[Math.min(ZOOMS.length - 1, Math.max(0, (i === -1 ? 2 : i) + dir))]);
  };

  return (
    <aside className="preview" aria-label="Aperçu du rapport">
      <div className="preview-head">
        <span>Aperçu</span>
        <span className="uc-discret grow">{calcError ? '' : busy && pages.length === 0 ? 'Génération…' : pages.length ? `${pages.length} page${pages.length > 1 ? 's' : ''}` : ''}</span>
        <IconButton icon="zoom-out" bulle="Zoom arrière" disabled={zoom <= ZOOMS[0]} onClick={() => step(-1)} />
        <button type="button" className="uc-btn uc-btn--discret uc-btn--petit zoom-valeur" data-bulle="Ajuster à la largeur" onClick={() => setZoom(1)}>
          {Math.round(zoom * 100)} %
        </button>
        <IconButton icon="zoom-in" bulle="Zoom avant" disabled={zoom >= ZOOMS[ZOOMS.length - 1]} onClick={() => step(1)} />
      </div>
      {calcError ? (
        <Alerte genre="erreur" className="apercu-calcul preview-error" textes={`L'aperçu ne peut pas être calculé : ${calcError}. Vos données sont intactes, vous pouvez enregistrer.`} />
      ) : (
        <>
          {/* message brut de l'hôte : dans la console seulement (ALE-1, PRI-2) */}
          {error && (
            <Alerte genre="erreur" className="preview-error" titre="L'aperçu n'a pas pu être généré" textes="Vos données sont intactes, vous pouvez enregistrer. L'aperçu réessaie à la prochaine modification." />
          )}
          <div className="preview-scroll" ref={scroller}>
            <div className="preview-pages" ref={(el) => void el?.style.setProperty('width', `${zoom * 100}%`)}>
              {pages.map((p, i) => (
                <PageView key={i} page={p} index={i} zoom={zoom} zones={zones.get(i + 1) ?? AUCUNE_ZONE} onOpen={open} onNear={onNear} />
              ))}
            </div>
          </div>
        </>
      )}
    </aside>
  );
}
