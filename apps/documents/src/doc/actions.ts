// Actions qui relient constats, préconisations et points de contrôle.
import type { RecoRef } from './fonction';
import { getDefs } from './fonction';
import { allBlocks, ANCIEN_CONTROLE_MESSAGERIE, CONTROLES_MESSAGERIE, docFromText, emptyDoc, recoFromTemplate, separerControleMessagerie, uid } from './model';
import type { Audit, CheckState, Reco, RecoTemplate } from './types';

/**
 * Forme comparable d'un titre ou d'un domaine : casse, espaces (insécables compris, répétés) et apostrophes
 * typographiques (’ ‘ ʼ) ramenées à l'apostrophe droite. « Mise en place d’une politique » = « mise en place d'une politique ».
 */
export const cleTitre = (s: string) =>
  (s ?? '')
    .normalize('NFC')
    .replace(/[‘’ʼ]/g, "'")
    .replace(/\s+/g, ' ')
    .trim()
    .toLowerCase();

/** Deux titres (ou domaines) identiques au sens de `cleTitre`. */
export const memeTitre = (a: string, b: string) => cleTitre(a) === cleTitre(b);
const same = memeTitre;

export const hasReco = (audit: Audit, title: string) => audit.recos.some((r) => same(r.title, title));

/**
 * Ajoute la préconisation si elle n'est pas déjà dans l'audit (une préconisation existante n'est
 * jamais modifiée). Le texte vient du modèle de même titre s'il existe dans la bibliothèque ;
 * sinon la préconisation est créée avec `body`, à défaut avec le texte de départ du constat
 * (`ref.bodyText`, et `ref.measuresText` pour les mesures). Renvoie true si elle a été ajoutée.
 */
export function ensureReco(d: Audit, ref: RecoRef, library: RecoTemplate[], body = '', autoDomain?: string): boolean {
  if (hasReco(d, ref.title)) return false;
  const template = library.find((t) => same(t.title, ref.title));
  const text = body || ref.bodyText || '';
  const reco: Reco = template
    ? recoFromTemplate(template)
    : { id: uid(), category: ref.category, title: ref.title, theme: ref.theme, chapterId: null, priority: ref.priority, body: text ? docFromText(text) : emptyDoc(), measures: ref.measuresText ? docFromText(ref.measuresText) : emptyDoc() };
  if (autoDomain) reco.autoDomain = autoDomain;
  d.recos.push(reco);
  return true;
}

/**
 * Aligne les préconisations sur les points de contrôle :
 *  - un modèle relié à un domaine s'ajoute dès qu'un point de ce domaine est « Non conforme » ;
 *  - une préconisation ajoutée de cette façon est retirée quand le domaine n'a plus de point non conforme.
 * Renvoie les titres ajoutés et retirés.
 */
export function syncAutoRecos(d: Audit, library: RecoTemplate[]): { added: string[]; removed: string[] } {
  const failing = new Set(d.checklist.filter((c) => c.state === 'ko').map((c) => cleTitre(c.domain)));
  const added: string[] = [];
  const removed: string[] = [];
  for (const t of library) {
    const domain = (t.domain ?? '').trim();
    if (!domain || !failing.has(cleTitre(domain)) || hasReco(d, t.title)) continue;
    d.recos.push({ ...recoFromTemplate(t), autoDomain: domain });
    added.push(t.title);
  }
  d.recos = d.recos.filter((r) => {
    if (!r.autoDomain || failing.has(cleTitre(r.autoDomain))) return true;
    removed.push(r.title);
    return false;
  });
  return { added, removed };
}

/**
 * Recalcule des points de contrôle d'après les constats cochés dans tout l'audit :
 * un défaut coché → « Non conforme » ; sinon un constat conforme coché → « Conforme » ; sinon « À vérifier ».
 */
export function recomputeChecks(d: Audit, checks: { domain: string; label: string }[]): void {
  const checked = allBlocks(d).flatMap(({ block }) => (block.type === 'constats' ? getDefs('constats').filter((def) => block.values[def.id]?.checked) : []));
  const estAncien = (label: string) => same(label, ANCIEN_CONTROLE_MESSAGERIE);
  const estNouveau = (label: string) => CONTROLES_MESSAGERIE.some((x) => same(x.label, label));
  // ancien constat SPF/DKIM/DMARC (retiré) alors que l'audit est déjà séparé : il pilote les trois points
  const cibles = checks.flatMap((c) =>
    estAncien(c.label) && !d.checklist.some((x) => same(x.domain, c.domain) && same(x.label, c.label)) ? CONTROLES_MESSAGERIE.map((x) => ({ domain: c.domain, label: x.label })) : [c],
  );
  for (const check of cibles) {
    const mine = checked.filter(
      (def) => def.check && same(def.check.domain, check.domain) && (same(def.check.label, check.label) || (estNouveau(check.label) && estAncien(def.check.label))),
    );
    setCheck(d, check, mine.some((m) => m.state !== 'ok' && m.state !== 'info') ? 'ko' : mine.length ? 'ok' : 'todo');
  }
}

/** Note un point de contrôle (s'il existe dans la liste de cet audit). */
export function setCheck(d: Audit, check: { domain: string; label: string } | undefined, state: CheckState): boolean {
  if (!check) return false;
  const find = () => d.checklist.find((c) => same(c.domain, check.domain) && same(c.label, check.label));
  let item = find();
  // audit antérieur au lot 15 : l'ancien point unique SPF/DKIM/DMARC est séparé quand un des trois est noté
  if (!item && CONTROLES_MESSAGERIE.some((x) => same(x.label, check.label)) && separerControleMessagerie(d.checklist)) item = find();
  if (!item) return false;
  item.state = state;
  return true;
}
