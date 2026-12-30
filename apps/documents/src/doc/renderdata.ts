import { barsSvg, countValues, donutCompactSvg, donutSvg, radarSvg, scoreBarsSvg, type Datum } from './charts';
import { constatItems, constatsOutput, fonctionOutput } from './fonction';
import { allBlocks, autoFacts, CHECK_STATES, domainScores, evolution, flattenEnabled, followLabel, isClosed, levelLabel, PRIORITIES, sortByPriority } from './model';
import type { Audit, Block, Config, RenderPayload } from './types';

/** Données d'un bloc graphique (null si rien à tracer). */
export function chartData(audit: Audit, block: Extract<Block, { type: 'chart' }>): Datum[] | null {
  if (block.source === 'recos') {
    const data = PRIORITIES.map((p) => ({ label: p.label, count: audit.recos.filter((r) => r.priority === p.id).length })).filter((d) => d.count > 0);
    return data.length ? data : null;
  }
  const found = allBlocks(audit).find((x) => x.block.id === block.tableId)?.block;
  if (!found || found.type !== 'table') return null;
  const values = found.rows.filter((r) => r.some((c) => c.trim())).map((r) => r[block.column] ?? '');
  return values.length ? countValues(values) : null;
}

export function chartSvg(audit: Audit, block: Extract<Block, { type: 'chart' }>): string | null {
  if (block.source === 'domaines') {
    // Conformité par domaine, calculée à partir des points de contrôle
    const scores = domainScores(audit.checklist).filter((s) => s.score !== null).map((s) => ({ label: s.domain, score: s.score as number }));
    if (!scores.length) return null;
    return scores.length >= 3 && block.chartType !== 'bars' ? radarSvg(scores) : scoreBarsSvg(scores);
  }
  const data = chartData(audit, block);
  if (!data) return null;
  return block.chartType === 'bars' ? barsSvg(data) : donutSvg(data);
}

type TableBlock = Extract<Block, { type: 'table' }>;

interface AutoChart {
  key: string;
  caption: string;
  svg: string;
}

/**
 * Graphiques ajoutés d'office sous le tableau des postes de travail :
 * - versions d'OS, seulement s'il y en a au moins deux (inutile si tout le parc est identique) ;
 * - état des postes, dès qu'un état est renseigné, sauf si le rédacteur l'a masqué (`stateChart: false`).
 * Un graphique déjà posé à la main sur la même colonne n'est pas doublé.
 */
export function autoChartsFor(audit: Audit, table: TableBlock): AutoChart[] {
  if (table.preset !== 'postes') return [];
  const rows = table.rows.filter((r) => r.some((c) => (c ?? '').trim()));
  if (rows.length === 0) return [];
  const manual = new Set(
    allBlocks(audit)
      .map((x) => x.block)
      .filter((b) => b.type === 'chart' && b.source === 'table' && b.tableId === table.id)
      .map((b) => (b as Extract<Block, { type: 'chart' }>).column),
  );
  const out: AutoChart[] = [];
  const osCol = table.headers.findIndex((h) => /^(os|système|systeme)/i.test(h.trim()));
  if (osCol !== -1 && !manual.has(osCol)) {
    const values = rows.map((r) => (r[osCol] ?? '').trim()).filter(Boolean);
    if (new Set(values.map((v) => v.toLowerCase())).size >= 2) out.push({ key: 'os', caption: "Systèmes d'exploitation", svg: donutCompactSvg(countValues(values)) });
  }
  if (table.stateCol !== null && table.stateChart !== false && !manual.has(table.stateCol)) {
    const values = rows.map((r) => (r[table.stateCol!] ?? '').trim()).filter(Boolean);
    if (values.length) out.push({ key: 'etat', caption: 'État des postes', svg: donutCompactSvg(countValues(values)) });
  }
  return out;
}

/**
 * Largeurs indicatives des colonnes, conservées dans les données envoyées au gabarit pour ne pas
 * changer leur contrat. Depuis la version 14 du gabarit, rapport.typ ne s'en sert plus : il mesure
 * lui-même chaque colonne ; depuis la version 16, tout tableau occupe la largeur de la page, colonnes
 * réparties selon leur contenu (largeur naturelle et plus long mot de chacune, voir rapport.typ).
 */
function columnWidths(headers: string[], rows: string[][]): (string | number)[] {
  const longest = headers.map((h, i) => Math.max(h.length, ...rows.map((r) => Math.max(0, ...(r[i] ?? '').split('\n').filter((l) => !l.startsWith('Ports ouverts')).map((l) => l.length)))));
  if (longest.reduce((a, b) => a + b, 0) <= 85) return longest.map((n) => Math.min(34, Math.max(9, n)));
  const flex = longest.indexOf(Math.max(...longest));
  return headers.map((_, i) => (i === flex ? '1fr' : 'auto'));
}

/** Construit les données envoyées au gabarit Typst. */
export function buildPayload(audit: Audit, config: Config): RenderPayload {
  const charts: RenderPayload['charts'] = [];
  const flat = flattenEnabled(audit.chapters);
  const numberOf = new Map(flat.map((f) => [f.chapter.id, f.number]));

  const mapBlock = (b: Block): unknown | null => {
    switch (b.type) {
      case 'text':
        return { type: 'text', doc: b.doc };
      case 'callout':
        return { type: 'callout', kind: b.kind, doc: b.doc };
      case 'pagebreak':
        return { type: 'pagebreak' };
      case 'fonction':
      case 'constats':
        return null; // rendus à part : un bloc à cocher donne plusieurs blocs imprimés
      case 'images':
        return b.items.length ? { type: 'images', columns: b.columns, width: b.width, items: b.items.map((i) => ({ file: i.file, caption: i.caption })) } : null;
      case 'table': {
        const filled = b.rows.filter((r) => r.some((c) => (c ?? '').trim()));
        if (!filled.length) return null;
        // Les colonnes entièrement vides (ex. « Description » non utilisée) ne sont pas imprimées
        const keep = b.headers.map((_, i) => i).filter((i) => filled.some((r) => (r[i] ?? '').trim()));
        const headers = keep.map((i) => b.headers[i]);
        const rows = filled.map((r) => keep.map((i) => r[i] ?? ''));
        const stateCol = b.stateCol === null ? null : keep.indexOf(b.stateCol);
        return { type: 'table', headers, rows, widths: columnWidths(headers, rows), stateCol: stateCol === -1 ? null : stateCol, caption: b.caption };
      }
      case 'chart': {
        const svg = chartSvg(audit, b);
        if (!svg) return null;
        const name = `${b.id}.svg`;
        charts.push({ name, svg });
        return { type: 'chart', file: `charts/${name}`, caption: b.caption, width: b.width };
      }
    }
  };

  const company = audit.meta.brandMode === 'one' ? config.companies.find((c) => c.id === audit.meta.filialeId) : undefined;
  // `inner` : logo des pages intérieures (celui de la filiale pour un rapport de filiale, sinon le logo du groupe)
  const brand: { cover: string | null; coverWidth: number; inner: string } =
    audit.meta.brandMode === 'all'
      ? { cover: 'charte/logos-groupe.png', coverWidth: 17, inner: 'charte/logo-groupe.png' }
      : company
        ? { cover: `charte/${company.logo}`, coverWidth: 11, inner: company.logo ? `charte/${company.logo}` : 'charte/logo-groupe.png' }
        : { cover: null, coverWidth: 0, inner: 'charte/logo-groupe.png' };

  // Préconisations : de la plus prioritaire à la moins prioritaire, numérotées R1, R2…
  const open = audit.recos.filter((r) => !isClosed(r)); // les préconisations soldées ne figurent plus que dans le suivi
  const ordered = sortByPriority(open); // une seule liste : sécurité et technique ne sont plus distinguées
  // Suivi de l'audit précédent : toutes les préconisations reprises, avec leur état
  const followUp = sortByPriority(audit.recos.filter((r) => r.previous)).map((r) => ({ title: r.title, priority: r.priority, status: followLabel(r.follow), closed: isClosed(r) }));
  const refOf = new Map(ordered.map((r, i) => [r.id, `R${i + 1}`]));
  const mapReco = () =>
    ordered
      .map((r, i) => ({
        saut: i > 0 && r.pageBreak !== false,
        ref: refOf.get(r.id),
        title: r.title || 'Préconisation',
        theme: r.theme,
        chapterRef: r.chapterId && numberOf.has(r.chapterId) ? `Chapitre ${numberOf.get(r.chapterId)}` : '—',
        priority: r.priority,
        body: r.body,
        measures: r.measures,
        effort: r.effort ? levelLabel(r.effort) : '',
      }));

  // Plan d'action : seulement si l'effort d'au moins une préconisation est renseigné
  const plan = ordered.some((r) => r.effort) ? ordered.map((r) => ({ ref: refOf.get(r.id), title: r.title, priority: r.priority, effort: r.effort ? levelLabel(r.effort) : '—' })) : [];

  let recosChart: string | null = null;
  if (ordered.length >= 2) {
    const byPrio = PRIORITIES.map((p) => ({ label: p.label, count: ordered.filter((r) => r.priority === p.id).length })).filter((d) => d.count > 0);
    charts.push({ name: 'recos-priorites.svg', svg: donutCompactSvg(byPrio) });
    recosChart = 'charts/recos-priorites.svg';
  }

  const rowsOf = (rows: string[][]) => rows.filter((r) => r.some((c) => (c ?? '').trim()));
  const dc = audit.docControl;
  const docControl = { diffusion: rowsOf(dc.diffusion), history: rowsOf(dc.history), noPasswordNote: true };

  // Dos de couverture : contacts repris du premier tableau « Contacts » du rapport
  const contactsTable = flat.flatMap((f) => f.chapter.blocks).find((b) => b.type === 'table' && b.preset === 'contacts') as TableBlock | undefined;
  const contacts = contactsTable ? rowsOf(contactsTable.rows).slice(0, 4).map((r) => r.map((c) => (c ?? '').trim()).filter(Boolean)) : [];

  const data = {
    title: audit.meta.title || 'Document technique',
    date: audit.meta.date,
    client: { name: audit.meta.clientName || 'Client', address: audit.meta.clientAddress, logo: audit.meta.clientLogo || null },
    author: { company: audit.meta.authorCompany, address: audit.meta.authorAddress },
    brand,
    options: { toc: true },
    recos: { securite: [], technique: [], liste: mapReco() },
    recosChart,
    plan,
    followUp,
    evolution: evolution(audit),
    previousDate: audit.meta.previousDate ?? '',
    docControl,
    contacts,
    synthese: synthese(audit, flat, ordered.map((r) => ({ ref: refOf.get(r.id) ?? '', title: r.title || 'Préconisation', priority: r.priority, effort: r.effort ? levelLabel(r.effort) : '' }))),
  };

  // le tableau « Réseaux et VLAN » reste dans son chapitre de l'inventaire du matériel

  const autos = autoFacts(audit);
  const chapters = flat.map((f) => {
    // Un chapitre qui n'a pas changé (même objet) et ne dépend de rien d'autre est repris tel quel
    const pure = isPure(f.chapter);
    const hit = pure ? chapterCache.get(f.chapter) : undefined;
    if (hit && hit.meta === audit.meta && hit.level === f.level) return hit.out;
    const out = applyVariables(
      {
      id: f.chapter.id,
      title: f.chapter.title || 'Sans titre',
      level: Math.min(f.level, 3),
      kind: f.chapter.kind,
      blocks: f.chapter.blocks.flatMap(blockOut),
      },
      audit,
    );
    if (pure) chapterCache.set(f.chapter, { meta: audit.meta, level: f.level, out });
    return out;
  });
  return { data: { ...applyVariables(data, audit), chapters }, charts };

  /** Blocs imprimés pour un bloc de l'éditeur (un bloc à cocher en donne plusieurs). */
  function blockOut(b: Block): unknown[] {
        if (b.type === 'fonction') return fonctionOutput(b.values);
        if (b.type === 'constats') return constatsOutput(b.values, b.group, autos);
        const out = [mapBlock(b)];
        if (b.type === 'table') {
          const auto = autoChartsFor(audit, b);
          if (auto.length) {
            out.push({
              type: 'chartrow',
              items: auto.map((c) => {
                const name = `${b.id}-${c.key}.svg`;
                charts.push({ name, svg: c.svg });
                return { file: `charts/${name}`, caption: c.caption };
              }),
            });
          }
        }
        if (b.type === 'chart' && b.source === 'domaines' && out[0]) {
          // détail sous le graphique : points de contrôle évalués, groupés par domaine (gabarit 22 : bloc
          // `conformite`, état en couleur et en toutes lettres)
          const evalues = audit.checklist.filter((c) => c.state !== 'todo');
          if (evalues.length) {
            const scores = new Map(domainScores(audit.checklist).map((s) => [s.domain, s.score]));
            const domaines = [...new Set(evalues.map((c) => c.domain))].map((nom) => ({
              nom,
              score: scores.get(nom) ?? null,
              points: evalues.filter((c) => c.domain === nom).map((c) => ({ label: c.label, etat: c.state, libelle: CHECK_STATES.find((e) => e.id === c.state)?.label ?? '', note: c.note ?? '' })),
            }));
            out.push({ type: 'conformite', domaines, caption: 'Détail de la conformité par domaine' });
          }
        }
        return out.filter(Boolean);
  }
}

/** Nombre d'éléments de chaque liste de la page de synthèse, et d'actions urgentes. */
const SYNTHESE_MAX = 3;
const URGENTES_MAX = 5;

/**
 * Page de synthèse (gabarit 22, page 3 du rapport), tirée de ce que l'audit contient déjà :
 * - conformité : note de chaque domaine évalué (points conformes / points évalués), et note globale ;
 * - points forts : les constats « Point positif » cochés, dans l'ordre du rapport ; à défaut, les
 *   domaines notés 80 % ou plus, du mieux noté au moins bien noté ;
 * - risques : les constats « Point d'attention » cochés, rangés selon la priorité de la préconisation
 *   qu'ils appellent (critique d'abord), puis dans l'ordre du rapport ; à défaut, les points de
 *   contrôle non conformes, en commençant par le domaine le moins bien noté ;
 * - actions urgentes : les préconisations de priorité critique encore ouvertes (5 au plus).
 * Trois éléments au plus par liste. Une liste vide n'est pas imprimée ; rien du tout : pas de page.
 */
export function synthese(audit: Audit, flat: { chapter: { blocks: Block[] } }[], recos: { ref: string; title: string; priority: string; effort: string }[]) {
  const notes = domainScores(audit.checklist).filter((s) => s.score !== null);
  const ok = audit.checklist.filter((c) => c.state === 'ok').length;
  const ko = audit.checklist.filter((c) => c.state === 'ko').length;
  const autos = autoFacts(audit);
  const constats = flat.flatMap((f) => f.chapter.blocks.flatMap((b) => (b.type === 'constats' ? constatItems(b.values, b.group, autos) : [])));
  const rang = (p: string | null) => (p === null ? PRIORITIES.length : PRIORITIES.findIndex((x) => x.id === p));
  const unique = (l: string[]) => [...new Set(l)].slice(0, SYNTHESE_MAX);
  let forts = unique(constats.filter((c) => c.state === 'ok').map((c) => c.text));
  if (!forts.length) forts = unique([...notes].filter((s) => (s.score as number) >= 80).sort((x, y) => (y.score as number) - (x.score as number)).map((s) => `${s.domain} : ${s.score} % des points de contrôle conformes.`));
  let risques = unique(constats.filter((c) => c.state === 'ko').sort((x, y) => rang(x.priority) - rang(y.priority)).map((c) => c.text));
  if (!risques.length) {
    const parNote = [...notes].sort((x, y) => (x.score as number) - (y.score as number)).map((s) => s.domain);
    risques = unique(parNote.flatMap((d) => audit.checklist.filter((c) => c.domain === d && c.state === 'ko').map((c) => `${d} : ${c.label} (non conforme).`)));
  }
  const critiques = recos.filter((r) => r.priority === 'critique');
  const urgentes = critiques.slice(0, URGENTES_MAX);
  const s = {
    global: ok + ko > 0 ? Math.round((ok / (ok + ko)) * 100) : null,
    domaines: notes.map((n) => ({ nom: n.domain, score: n.score })),
    forts,
    risques,
    urgentes,
    urgentesEnPlus: critiques.length - urgentes.length,
  };
  return s.domaines.length || forts.length || risques.length || urgentes.length ? s : null;
}

// Résultat déjà calculé par chapitre (les chapitres sont des objets immuables : même objet = même contenu)
const chapterCache = new WeakMap<object, { meta: Audit['meta']; level: number; out: unknown }>();
/** Chapitre dont le rendu ne dépend que de lui-même : ni graphique, ni constat, ni tableau de postes. */
const isPure = (c: { blocks: Block[] }) => c.blocks.every((b) => b.type === 'text' || b.type === 'callout' || b.type === 'images' || b.type === 'pagebreak' || b.type === 'fonction' || (b.type === 'table' && b.preset !== 'postes'));

/**
 * Liste de cases à cocher de l'éditeur (nœud `taskList`) → paragraphes « ☐ texte » / « ☑ texte » : le gabarit
 * du rapport (verrouillé) ne connaît que les puces et les listes numérotées.
 */
const aplatirCases = (n: any): any[] =>
  n.content.flatMap((item: any) => {
    const [premier, ...suite] = item.content ?? [];
    const case_ = { type: 'text', text: item.attrs?.checked ? '☑ ' : '☐ ' };
    return [{ type: 'paragraph', content: [case_, ...(premier?.content ?? [])] }, ...suite];
  });

/** Remplace les variables {client}, {date}, {société} et {titre} dans tous les textes, tableaux et modèles. */
export function applyVariables<T>(data: T, audit: Audit): T {
  const map: Record<string, string> = { client: audit.meta.clientName, date: audit.meta.date, 'société': audit.meta.authorCompany, societe: audit.meta.authorCompany, titre: audit.meta.title };
  const swap = (s: string) => (s.includes('{') ? s.replace(/\{(client|date|société|societe|titre)\}/gi, (m, k: string) => map[k.toLowerCase()] ?? m) : s);
  const SKIP = new Set(['file', 'id', 'type', 'kind', 'cover', 'logo', 'priority', 'href']);
  const walk = (v: unknown): unknown => {
    if (typeof v === 'string') return swap(v);
    if (Array.isArray(v)) return v.flatMap((x) => (x && typeof x === 'object' && (x as { type?: string }).type === 'taskList' ? aplatirCases(x).map(walk) : [walk(x)]));
    if (v && typeof v === 'object') return Object.fromEntries(Object.entries(v).map(([k, x]) => [k, SKIP.has(k) ? x : walk(x)]));
    return v;
  };
  return walk(data) as T;
}
