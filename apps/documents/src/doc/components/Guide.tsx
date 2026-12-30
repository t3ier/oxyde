import { useEffect, useMemo, useRef, useState } from 'react';
import { chapterProgress, cloneChapter, containsChapter, flattenEnabled, isCustomChapter, locate, MAX_DEPTH, newChapter } from '../model';
import type { Audit, Chapter } from '../types';
import { useEditorCtx } from './editeurCtx';
import { CHECKLIST_ID, INFO_ID, TODO_ID } from '../pages';
import { ensureReco } from '../actions';
import { auditIssues, issueCount, IssueList } from './Export';
import { Alerte, confirmer, Icon } from './ui';
import { useMenuContextuel } from './MenuContextuel';

/** Chapitre qui ne fait que regrouper des sous-chapitres : il n'est pas une étape du parcours. */
const isContainer = (c: Chapter) => c.blocks.length === 0 && c.children.some((k) => k.enabled);

/**
 * Parcours guidé : les pages dans l'ordre du rapport. Les chapitres masqués et ceux qui ne font que
 * regrouper des sous-chapitres sont sautés ; les points de contrôle suivent les constats de sécurité.
 */
const hasConformity = (audit: Audit) => flattenEnabled(audit.chapters).some((f) => f.chapter.blocks.some((b) => b.type === 'chart' && b.source === 'domaines'));

function guidedPages(audit: Audit): string[] {
  const out = [INFO_ID];
  if (!hasConformity(audit)) out.push(CHECKLIST_ID);
  const walk = (cs: Chapter[]) =>
    cs.forEach((c) => {
      if (!c.enabled) return;
      if (!isContainer(c)) out.push(c.id);
      walk(c.children);
    });
  walk(audit.chapters);
  out.push(TODO_ID); // le parcours se termine par la liste de ce qu'il reste à remplir
  return out;
}

const pageTitle = (audit: Audit, id: string) =>
  id === INFO_ID ? 'Couverture et informations' : id === CHECKLIST_ID ? 'Points de contrôle' : id === TODO_ID ? "Ce qu'il reste à faire" : (locate(audit.chapters, id)?.node.title ?? '');

/** Part remplie d'un chapitre (0 à 1), sous-chapitres compris ; null s'il est masqué ou sans contenu attendu. */
function ratio(c: Chapter, audit: Audit): number | null {
  if (!c.enabled) return null;
  const kids = c.children.map((k) => ratio(k, audit)).filter((v): v is number => v !== null);
  const own = chapterProgress(c, audit);
  const self = own === 'done' ? 1 : own === 'partial' ? 0.5 : own === 'empty' ? 0 : null;
  if (!kids.length) return self;
  const all = c.blocks.length && self !== null ? [self, ...kids] : kids;
  return all.reduce((a, b) => a + b, 0) / all.length;
}

/** Barre de progression placée sous le nom d'une étape. */
function Bar({ value }: { value: number | null }) {
  if (value === null) return <span className="etape__barre neutre" aria-hidden="true" />;
  const pct = Math.round(value * 100);
  return (
    <span className={`etape__barre${pct >= 100 ? ' pleine' : ''}`} role="progressbar" aria-valuemin={0} aria-valuemax={100} aria-valuenow={pct} data-bulle={`Rempli à ${pct} %`}>
      <span ref={(el) => void el?.style.setProperty('width', `${pct}%`)} />
    </span>
  );
}

interface NavProps {
  selected: string;
  onSelect: (id: string) => void;
}

type Floating = { kind: 'sous'; id: string; x: number; y: number } | null;

/**
 * Barre des chapitres. Un chapitre qui a des sous-chapitres ouvre leur liste ; on réordonne en
 * glissant, et le clic droit propose de créer un sous-chapitre, masquer, dupliquer ou supprimer.
 */
export function GuideBar({ selected, onSelect }: NavProps) {
  const { audit, update, notify } = useEditorCtx();
  const numbers = useMemo(() => new Map(flattenEnabled(audit.chapters).map((f) => [f.chapter.id, f.number])), [audit.chapters]);
  const active =
    selected === INFO_ID || selected === TODO_ID ? null : selected === CHECKLIST_ID ? null : (audit.chapters.find((c) => c.id === selected || containsChapter(c, selected)) ?? null);
  const todo = useMemo(() => issueCount(auditIssues(audit, INFO_ID)), [audit]);
  const conformite = hasConformity(audit);
  // ce qui change la largeur de la barre : chapitres de premier niveau (identifiant, titre, affichage),
  // étape des points de contrôle, compteur du reste à faire. La frappe dans un chapitre ne la change pas.
  const structure = JSON.stringify([audit.chapters.map((c) => [c.id, c.title, c.enabled, c.children.length > 0]), conformite, todo]);
  const [float, setFloat] = useState<Floating>(null);
  const { ouvrir: ouvrirMenu, fermer: fermerMenu, menu } = useMenuContextuel(); // clic droit (menu commun, MEN-2)
  const strip = useRef<HTMLDivElement>(null);
  const [edges, setEdges] = useState({ left: false, right: false }); // chapitres cachés à gauche / à droite
  const [dragId, setDragId] = useState<string | null>(null);
  const [drop, setDrop] = useState<{ id: string; after: boolean } | null>(null);
  const bar = useRef<HTMLDivElement>(null);

  // l'étape en cours reste visible quand la barre défile
  useEffect(() => {
    bar.current?.querySelector('.etape.active')?.scrollIntoView({ block: 'nearest', inline: 'nearest' });
  }, [selected]);
  // la barre défile par ses flèches : on sait de quel côté il reste des chapitres à montrer
  useEffect(() => {
    const el = strip.current;
    if (!el) return;
    const measure = () => setEdges({ left: el.scrollLeft > 2, right: el.scrollLeft + el.clientWidth < el.scrollWidth - 2 });
    measure();
    el.addEventListener('scroll', measure);
    const watch = new ResizeObserver(measure);
    watch.observe(el);
    return () => {
      el.removeEventListener('scroll', measure);
      watch.disconnect();
    };
  }, [structure, selected]); // l'étape active est en gras : sa largeur change aussi
  const slide = (dir: -1 | 1) => strip.current?.scrollBy({ left: dir * strip.current.clientWidth * 0.7, behavior: 'smooth' });

  // la liste des sous-chapitres se ferme au clic ailleurs, à Échap, et quand la barre ou la fenêtre bouge
  // (le menu du clic droit, commun, gère sa propre fermeture ; Échap le ferme seul, sans fermer la liste)
  useEffect(() => {
    if (!float) return;
    const close = () => setFloat(null);
    const down = (e: MouseEvent) => {
      const t = e.target as Element;
      if (!t.closest('.menu--flottant, .etape, .guide-ajout')) setFloat(null);
    };
    const key = (e: KeyboardEvent) => e.key === 'Escape' && close();
    window.addEventListener('mousedown', down);
    window.addEventListener('keydown', key);
    window.addEventListener('resize', close);
    const el = strip.current;
    el?.addEventListener('scroll', close);
    return () => {
      window.removeEventListener('mousedown', down);
      window.removeEventListener('keydown', key);
      window.removeEventListener('resize', close);
      el?.removeEventListener('scroll', close);
    };
  }, [float]);

  const go = (id: string) => {
    setFloat(null);
    fermerMenu();
    onSelect(id);
  };
  const hasSubs = (c: Chapter) => c.children.length > 0;

  // ---- Actions sur les chapitres ----
  /** Déplace un chapitre avant ou après un autre de même niveau (même parent). */
  const move = (id: string, target: string, after: boolean) =>
    update((d) => {
      const src = locate(d.chapters, id);
      const dst = locate(d.chapters, target);
      if (!src || !dst || id === target || src.siblings !== dst.siblings) return;
      const [node] = src.siblings.splice(src.index, 1);
      const again = locate(d.chapters, target)!;
      again.siblings.splice(again.index + (after ? 1 : 0), 0, node);
    });
  const toggle = (c: Chapter) => update((d) => void (locate(d.chapters, c.id)!.node.enabled = !c.enabled));
  const addSub = (parent: Chapter) => {
    const c = newChapter('Nouveau sous-chapitre', [], [], { custom: true });
    update((d) => void locate(d.chapters, parent.id)?.node.children.push(c));
    go(c.id);
  };
  const insertTop = (c: Chapter) => {
    update((d) => {
      const i = d.chapters.findIndex((x) => x.kind === 'recos');
      d.chapters.splice(i === -1 ? d.chapters.length : i, 0, c); // les préconisations restent à la fin
    });
    go(c.id);
  };
  const duplicate = (c: Chapter) => {
    const copy = cloneChapter(c);
    update((d) => {
      const loc = locate(d.chapters, c.id);
      if (loc) loc.siblings.splice(loc.index + 1, 0, copy);
    });
    go(copy.id);
    notify(`« ${c.title} » dupliqué.`);
  };
  /** Chapitre ajouté à la main : ouvre sa page et met le focus dans son titre, texte sélectionné (CMP-2). */
  const rename = (c: Chapter) => {
    go(c.id);
    let essais = 0;
    const viser = () => {
      // le titre de la page ouverte (lecture seule pour un chapitre du modèle) ; quelques images au plus
      const champ = document.querySelector<HTMLInputElement>('.chapter-editor input.chapter-title:not([readonly])');
      if (champ && champ.value === c.title) {
        champ.focus({ preventScroll: true });
        champ.select();
        champ.scrollIntoView({ block: 'nearest' });
      } else if (++essais < 10) requestAnimationFrame(viser);
    };
    requestAnimationFrame(viser);
  };
  const remove = async (c: Chapter) => {
    if (!isCustomChapter(c)) return; // chapitres du modèle : masquer seulement
    const filled = c.blocks.length + c.children.length > 0;
    if (filled && !(await confirmer({ title: 'Supprimer ce chapitre ?', message: `« ${c.title} » et son contenu seront supprimés du document. Ctrl+Z annule la suppression.`, confirmLabel: 'Supprimer', danger: true }))) return;
    update((d) => {
      const loc = locate(d.chapters, c.id);
      if (loc) loc.siblings.splice(loc.index, 1);
      const gone = new Set<string>();
      const walk = (x: Chapter) => (gone.add(x.id), x.children.forEach(walk));
      walk(c);
      d.recos.forEach((r) => {
        if (r.chapterId && gone.has(r.chapterId)) r.chapterId = null;
      });
    });
    if (selected === c.id || containsChapter(c, selected)) onSelect(INFO_ID);
  };

  // ---- Glisser-déposer ----
  const dragProps = (c: Chapter, vertical: boolean) => ({
    draggable: true,
    onDragStart: (e: React.DragEvent) => {
      setDragId(c.id);
      e.dataTransfer.effectAllowed = 'move';
      e.dataTransfer.setData('text/plain', c.id);
    },
    onDragEnd: () => {
      setDragId(null);
      setDrop(null);
    },
    onDragOver: (e: React.DragEvent) => {
      if (!dragId || dragId === c.id) return;
      e.preventDefault();
      const r = e.currentTarget.getBoundingClientRect();
      setDrop({ id: c.id, after: vertical ? e.clientY > r.top + r.height / 2 : e.clientX > r.left + r.width / 2 });
    },
    onDrop: (e: React.DragEvent) => {
      e.preventDefault();
      if (dragId && drop) move(dragId, drop.id, drop.after);
      setDragId(null);
      setDrop(null);
    },
  });
  const dropClass = (c: Chapter) => (drop?.id === c.id && dragId !== c.id ? (drop.after ? ' depot-apres' : ' depot-avant') : '');
  /** Clic droit sur un chapitre : menu contextuel commun (MEN-1 : la suppression en rouge, en dernier, après un filet). */
  const context = (e: React.MouseEvent, c: Chapter) => {
    const loc = locate(audit.chapters, c.id);
    if (!loc) return e.preventDefault();
    const ajoute = isCustomChapter(c);
    ouvrirMenu(e, [
      loc.depth === 1 && loc.depth < MAX_DEPTH && c.kind !== 'recos' && { label: 'Nouveau sous-chapitre', icon: 'plus', run: () => addSub(c) },
      { label: c.enabled ? 'Masquer du rapport' : 'Afficher dans le rapport', icon: c.enabled ? 'eyeOff' : 'eye', run: () => toggle(c) },
      loc.depth === 1 && c.kind !== 'recos' && { label: 'Dupliquer', icon: 'copy', run: () => duplicate(c) },
      ajoute && { label: 'Renommer', icon: 'pencil', run: () => rename(c) },
      ajoute && { label: 'Supprimer', icon: 'trash', danger: true, separe: true, run: () => void remove(c) },
    ]);
  };

  const simple = (id: string, body: React.ReactNode) => (
    <button key={id} type="button" className={`etape${selected === id ? ' active' : ''}`} aria-current={selected === id ? 'step' : undefined} onClick={() => go(id)}>
      <span className="etape__ligne">{body}</span>
      <Bar value={null} />
    </button>
  );

  const openSubs = float?.kind === 'sous' ? locate(audit.chapters, float.id)?.node : null;
  const subRows = (c: Chapter, depth: number): React.ReactNode =>
    c.children.map((k) => (
      <div key={k.id}>
        <button
          type="button"
          className={`sous-chapitre${selected === k.id ? ' active' : ''}${k.enabled && c.enabled ? '' : ' masquee'}${dropClass(k)}`}
          // retrait de la profondeur, calculé : posé par le DOM (COD-2)
          ref={(el) => void el?.style.setProperty('padding-left', `${10 + depth * 16}px`)}
          onClick={() => go(k.id)}
          onContextMenu={(e) => context(e, k)}
          {...dragProps(k, true)}
        >
          <Icon name="grip" />
          {numbers.get(k.id) && <span className="etape__num">{numbers.get(k.id)}</span>}
          <span className="etape__titre">{k.title || 'Sans titre'}</span>
          {!k.enabled && <Icon name="eyeOff" />}
          <Bar value={ratio(k, audit)} />
        </button>
        {subRows(k, depth + 1)}
      </div>
    ));

  return (
    <div className="guide" ref={bar}>
      <div className={`guide-ligne${edges.left ? ' reste-gauche' : ''}${edges.right ? ' reste-droite' : ''}`}>
        <button type="button" className="guide-fleche" disabled={!edges.left} onClick={() => slide(-1)} data-bulle="Chapitres précédents" aria-label="Chapitres précédents">
          <Icon name="chevron-left" />
        </button>
        <div className="etapes" ref={strip} role="navigation" aria-label="Chapitres du document">
          {simple(INFO_ID, <span className="etape__titre">Couverture</span>)}
          {!conformite && simple(CHECKLIST_ID, <span className="etape__titre">Points de contrôle</span>)}
          {audit.chapters.map((c) => {
            const on = c === active;
            const open = float?.kind === 'sous' && float.id === c.id;
            return (
              <button
                key={c.id}
                type="button"
                className={`etape${on ? ' active' : ''}${c.enabled ? '' : ' masquee'}${hasSubs(c) ? ' avec-sous' : ''}${dropClass(c)}`}
                aria-current={on ? 'step' : undefined}
                aria-haspopup={hasSubs(c) ? 'menu' : undefined}
                aria-expanded={hasSubs(c) ? open : undefined}
                // infobulle = l'action du clic seule (BUL-2) ; le reste est dans le menu du clic droit
                data-bulle={hasSubs(c) ? 'Afficher les sous-chapitres' : undefined}
                onClick={(e) => {
                  if (!hasSubs(c)) return go(c.id);
                  const r = e.currentTarget.getBoundingClientRect();
                  setFloat(open ? null : { kind: 'sous', id: c.id, x: Math.min(r.left, window.innerWidth - 340), y: r.bottom + 4 });
                }}
                onContextMenu={(e) => context(e, c)}
                {...dragProps(c, false)}
              >
                <span className="etape__ligne">
                  {numbers.get(c.id) && <span className="etape__num">{numbers.get(c.id)}</span>}
                  <span className="etape__titre">{c.title || 'Sans titre'}</span>
                  {!c.enabled && <Icon name="eyeOff" />}
                  {hasSubs(c) && <Icon name="down" className="etape__fleche" />}
                </span>
                <Bar value={ratio(c, audit)} />
              </button>
            );
          })}
          {simple(
            TODO_ID,
            <>
              <Icon name="checklist" />
              <span className="etape__titre">Ce qu'il reste à faire</span>
              {todo > 0 && <span className="uc-onglet__compteur uc-num">{todo}</span>}
            </>,
          )}
        </div>
        <button
          type="button"
          className="guide-ajout"
          data-bulle="Ajouter un chapitre vide"
          aria-label="Ajouter un chapitre vide"
          onClick={() => insertTop(newChapter('Nouveau chapitre', [], [], { custom: true }))}
        >
          <Icon name="plus" />
        </button>
        <button type="button" className="guide-fleche" disabled={!edges.right} onClick={() => slide(1)} data-bulle="Chapitres suivants" aria-label="Chapitres suivants">
          <Icon name="chevron-right" />
        </button>
      </div>

      {openSubs && float && (
        <div className="menu menu--flottant sous-menu" role="menu" ref={(el) => void (el && Object.assign(el.style, { left: `${float.x}px`, top: `${float.y}px` }))}>
          <button type="button" className={`sous-chapitre discrete${selected === openSubs.id ? ' active' : ''}`} onClick={() => go(openSubs.id)}>
            <span className="etape__titre">Introduction du chapitre</span>
          </button>
          {subRows(openSubs, 0)}
        </div>
      )}

      {menu}

    </div>
  );
}

/** Pied de page : étape précédente et suivante ; la dernière mène à l'export. */
function Footer({ index, count, prev, next, onSelect, onExport }: { index: number; count: number; prev: { id: string; title: string } | null; next: { id: string; title: string } | null; onSelect: (id: string) => void; onExport: () => void }) {
  return (
    <div className="guide-pied">
      {prev ? (
        <button type="button" className="uc-btn uc-btn--secondaire guide-precedent" onClick={() => onSelect(prev.id)} data-bulle={prev.title}>
          <Icon name="arrow-left" /> Précédent
        </button>
      ) : (
        <span />
      )}
      {index >= 0 && (
        <span className="uc-discret uc-num guide-position">
          Étape {index + 1} / {count}
        </span>
      )}
      {next ? (
        <button type="button" className="uc-btn uc-btn--primaire guide-suivant" onClick={() => onSelect(next.id)}>
          <span className="guide-suivant__texte">Suivant : {next.title}</span> <Icon name="arrow-right" />
        </button>
      ) : index === count - 1 ? (
        <button type="button" className="uc-btn uc-btn--primaire guide-suivant" onClick={onExport}>
          <Icon name="pdf" /> Exporter en PDF
        </button>
      ) : (
        <span />
      )}
    </div>
  );
}

export function GuideFooter({ selected, onSelect, onExport }: NavProps & { onExport: () => void }) {
  const { audit } = useEditorCtx();
  const pages = useMemo(() => guidedPages(audit), [audit]);
  const i = pages.indexOf(selected);
  const page = (id: string | null | undefined) => (id ? { id, title: pageTitle(audit, id) } : null);
  // page hors parcours (chapitre masqué ou de regroupement) : « Suivant » mène à la première page qui la suit
  const next = i >= 0 ? pages[i + 1] : nextAfter(audit, pages, selected);
  return <Footer index={i} count={pages.length} prev={page(i > 0 ? pages[i - 1] : null)} next={page(next)} onSelect={onSelect} onExport={onExport} />;
}

/** Dernière étape : ce qu'il reste à remplir avant d'exporter, avec un lien vers chaque page. */
export function TodoPanel({ onGo, onHideEmpty }: { onGo: (id: string) => void; onHideEmpty: () => void }) {
  const { audit, update, library } = useEditorCtx();
  const issues = useMemo(() => auditIssues(audit, INFO_ID), [audit]);
  return (
    <div className="chapter-editor reste">
      {issues.length === 0 ? (
        <Alerte genre="succes" className="bloc-espace" titre="Tout est rempli" textes="Le rapport est prêt à être exporté." />
      ) : (
        <section className="uc-panneau bloc-espace">
          <div className="uc-panneau__corps">
            <h3 className="uc-titre-section">
              Points à compléter <span className="uc-onglet__compteur uc-num">{issueCount(issues)}</span>
            </h3>
            <IssueList
              issues={issues}
              className="reste__liste"
              onGo={onGo}
              onHideEmpty={onHideEmpty}
              onAddReco={(it) => it.reco && update((d) => void ensureReco(d, it.reco!.ref, library, '', it.reco!.domain))}
            />
          </div>
        </section>
      )}
    </div>
  );
}

function nextAfter(audit: Audit, pages: string[], id: string): string | undefined {
  const order: string[] = [];
  const walk = (cs: Chapter[]) => cs.forEach((c) => (order.push(c.id), walk(c.children)));
  walk(audit.chapters);
  const from = order.indexOf(id);
  return from < 0 ? pages[0] : order.slice(from + 1).find((x) => pages.includes(x));
}
