// Postes et serveurs obsolètes : dès qu'un équipement des tableaux « Postes de travail » ou « Serveurs »
// devient obsolète (saisie), les constats « Systèmes en fin de support »
// (po-os, se-os) sont cochés avec leur préconisation. Appelé par App.update, jamais à l'ouverture.
import { ensureReco, recomputeChecks } from './actions';
import { getDefs } from './fonction';
import { allBlocks, isOsHeader, stateForOs } from './model';
import type { Audit, Block, RecoTemplate } from './types';

type Table = Extract<Block, { type: 'table' }>;
type Constats = Extract<Block, { type: 'constats' }>;

/** Système en fin de support (Windows 10 : fin de support en octobre 2025). */
export const osObsolete = (os: string) => stateForOs(os.trim()) === 'Obsolète' || /^windows (7|8|8\.1|10|xp|vista)$/i.test(os.trim()) || /^windows server 20(03|08|12)/i.test(os.trim());

/** Nombre de lignes obsolètes (état « Obsolète » ou système en fin de support) des tableaux du préréglage. */
function compter(a: Audit, serveurs: boolean): number {
  let n = 0;
  for (const { block } of allBlocks(a)) {
    if (block.type !== 'table') continue;
    const t = block as Table;
    if (serveurs ? !t.preset.startsWith('serveurs') : t.preset !== 'postes') continue;
    const os = t.headers.findIndex(isOsHeader);
    for (const r of t.rows) {
      if (!r.some((c) => (c ?? '').trim())) continue;
      if ((t.stateCol !== null && (r[t.stateCol] ?? '').trim() === 'Obsolète') || (os !== -1 && osObsolete(r[os] ?? ''))) n++;
    }
  }
  return n;
}

/** Postes et serveurs obsolètes de l'audit. */
export const obsoletes = (a: Audit) => ({ postes: compter(a, false), serveurs: compter(a, true) });

/** Vrai si la modification `avant` → `apres` ajoute un poste ou un serveur obsolète. */
export function obsolescenceAccrue(avant: Audit, apres: Audit): boolean {
  if (avant.chapters === apres.chapters) return false;
  const a = obsoletes(avant);
  const b = obsoletes(apres);
  return b.postes > a.postes || b.serveurs > a.serveurs;
}

/**
 * Coche po-os / se-os (s'ils ne le sont pas déjà) quand il y a des postes / serveurs obsolètes, avec
 * leur préconisation et le point de contrôle lié. Renvoie les intitulés des constats cochés.
 */
export function cocherObsolescence(d: Audit, library: RecoTemplate[]): string[] {
  const defs = getDefs('constats');
  const n = obsoletes(d);
  const done: string[] = [];
  const touched: { domain: string; label: string }[] = [];
  for (const [id, nombre] of [['po-os', n.postes], ['se-os', n.serveurs]] as const) {
    if (!nombre) continue;
    const def = defs.find((x) => x.id === id);
    const block = def && (allBlocks(d).find((x) => x.block.type === 'constats' && x.block.group === def.group)?.block as Constats | undefined);
    if (!def || !block || block.values[id]?.checked) continue;
    block.values[id] = { checked: true, fields: { ...(block.values[id]?.fields ?? {}), nombre: String(nombre) } };
    done.push(def.label);
    if (def.check) touched.push(def.check);
    if (def.reco) ensureReco(d, def.reco, library, '', def.check?.domain);
  }
  if (touched.length) recomputeChecks(d, touched);
  return done;
}
