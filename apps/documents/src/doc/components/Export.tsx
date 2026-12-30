import { useState } from 'react';
import { cleTitre, hasReco, memeTitre } from '../actions';
import { getDefs, type RecoRef } from '../fonction';
import { allBlocks, chapterProgress, docIsEmpty, flattenEnabled } from '../model';
import { CHECKLIST_ID } from '../pages';
import { pluriel } from '../texte';
import type { Audit } from '../types';
import { Field, Icon, Modal } from './ui';

// ---- Contrôle avant export ---------------------------------------------------
export interface Issue {
  /** chapitre à ouvrir pour corriger (ou identifiant d'écran) */
  target?: string;
  label: string;
  detail: string;
  /**
   * Nature du point. `vide` : chapitre vide (ces points sont regroupés sur une seule ligne) ;
   * `constat` : constat « défaut » coché sans sa préconisation ; `controle` : point non conforme
   * sans constat ni préconisation ; `a-verifier` : points de contrôle pas encore notés.
   * Absent : autres points (couverture, contacts, préconisations sans texte).
   */
  kind?: 'vide' | 'constat' | 'controle' | 'a-verifier';
  /** préconisation qui peut être ajoutée d'ici (point `constat`) */
  reco?: { ref: RecoRef; domain?: string };
}

const same = memeTitre;
const liste = (items: string[], max = 6) => (items.length > max ? `${items.slice(0, max).join(', ')}… (${items.length} en tout)` : items.join(', '));

/** Chapitres inclus au rapport dont aucun bloc n'est rempli (sous-chapitres compris). */
export function emptyChapters(audit: Audit) {
  return flattenEnabled(audit.chapters).filter((f) => chapterProgress(f.chapter, audit) === 'empty');
}

/** Chapitre de conformité inclus au rapport (graphique des domaines de contrôle), s'il y en a un. */
const conformityChapter = (audit: Audit) => flattenEnabled(audit.chapters).find((f) => f.chapter.blocks.some((b) => b.type === 'chart' && b.source === 'domaines'))?.chapter;

export function auditIssues(audit: Audit, infoId: string): Issue[] {
  const issues: Issue[] = [];
  const m = audit.meta;
  const missing = [!m.clientName.trim() && 'nom du client', !m.clientAddress.trim() && 'adresse du client', !m.date.trim() && 'date', !m.authorAddress.trim() && 'adresse de la société rédactrice'].filter(Boolean);
  if (missing.length) issues.push({ target: infoId, label: 'Couverture incomplète', detail: `Il manque : ${missing.join(', ')}.` });

  const empties = emptyChapters(audit);
  // on ne liste que les chapitres les plus profonds : un parent vide se déduit de ses enfants
  for (const f of empties.filter((e) => !e.chapter.children.some((k) => empties.some((x) => x.chapter.id === k.id)))) {
    issues.push({ kind: 'vide', target: f.chapter.id, label: `${f.number} ${f.chapter.title}`, detail: 'Chapitre vide : il apparaîtra dans le rapport avec son seul titre.' });
  }

  const contacts = allBlocks(audit).find((x) => x.block.type === 'table' && x.block.preset === 'contacts');
  if (contacts && contacts.block.type === 'table' && !contacts.block.rows.some((r) => r.some((c) => (c ?? '').trim()))) {
    issues.push({ target: contacts.chapter.id, label: 'Contacts', detail: 'Le tableau des contacts est vide.' });
  }

  const included = flattenEnabled(audit.chapters);
  const recosChapter = included.find((f) => f.chapter.kind === 'recos');
  if (recosChapter) {
    const noBody = audit.recos.filter((r) => docIsEmpty(r.body));
    if (noBody.length) issues.push({ target: recosChapter.chapter.id, label: 'Préconisations sans texte', detail: noBody.map((r) => r.title).join(', ') });
  }

  // Constats cochés dans les chapitres inclus (avec le chapitre qui les porte)
  const defs = new Map(getDefs('constats').map((d) => [d.id, d]));
  const coches = included.flatMap((f) =>
    f.chapter.blocks.flatMap((b) => (b.type === 'constats' ? Object.entries(b.values ?? {}).flatMap(([id, v]) => (v?.checked && defs.has(id) ? [{ def: defs.get(id)!, chapterId: f.chapter.id }] : [])) : [])),
  );

  // Constat « défaut » coché sans sa préconisation (supprimée à la main, ou audit ancien) : une ligne par préconisation.
  // Une préconisation renommée par l'auditeur ne se retrouve plus par son titre exact : le constat est tenu
  // pour couvert si une préconisation de l'audit garde ce titre dans le sien (« … (site 2) », « … robuste »)
  // ou n'en garde qu'une partie assez longue, ou si l'audit a une préconisation de son domaine de contrôle
  // ou de son thème (même règle que « Non conforme sans préconisation » plus bas).
  const titreCouvert = (titre: string) => {
    const t = cleTitre(titre);
    return audit.recos.some((r) => {
      const x = cleTitre(r.title);
      return x === t || (x.length >= 15 && t.length >= 15 && (x.includes(t) || t.includes(x)));
    });
  };
  const couvert = (...cles: (string | undefined)[]) => {
    const voulues = cles.filter((c): c is string => !!c?.trim()).map(cleTitre);
    return (
      voulues.length > 0 &&
      audit.recos.some((r) => {
        const auto = cleTitre(r.autoDomain ?? '');
        const theme = cleTitre(r.theme ?? '');
        // thème précisé par l'auditeur : « Pare-feu Stormshield » couvre le domaine « Pare-feu »
        return voulues.some((v) => v === auto || v === theme || (v.length >= 4 && theme.includes(v)));
      })
    );
  };
  if (recosChapter) {
    const manquantes = new Map<string, { ref: RecoRef; domain?: string; chapterId: string; constats: string[] }>();
    for (const { def, chapterId } of coches) {
      if (!def.reco || def.state === 'ok' || def.state === 'info' || hasReco(audit, def.reco.title)) continue;
      if (titreCouvert(def.reco.title) || couvert(def.check?.domain, def.reco.theme)) continue;
      const cle = cleTitre(def.reco.title);
      const cur = manquantes.get(cle) ?? { ref: def.reco, domain: def.check?.domain, chapterId, constats: [] };
      cur.constats.push(def.label);
      manquantes.set(cle, cur);
    }
    for (const x of manquantes.values()) {
      issues.push({
        kind: 'constat',
        target: x.chapterId,
        label: `Préconisation manquante : ${x.ref.title}`,
        detail: `${x.constats.length > 1 ? 'Constats cochés' : 'Constat coché'} : ${liste(x.constats)}. Sa préconisation n'est pas dans le document.`,
        reco: { ref: x.ref, domain: x.domain },
      });
    }
  }

  // Point de contrôle « Non conforme » sans constat coché ni préconisation de son domaine
  const conf = conformityChapter(audit);
  const seuls = new Map<string, string[]>();
  for (const c of audit.checklist) {
    if (c.state !== 'ko') continue;
    const constat = coches.some(({ def }) => def.check && same(def.check.domain, c.domain) && same(def.check.label, c.label));
    const reco = couvert(c.domain);
    if (constat || reco) continue;
    seuls.set(c.domain, [...(seuls.get(c.domain) ?? []), c.label]);
  }
  for (const [domain, labels] of seuls) {
    issues.push({
      kind: 'controle',
      target: conf?.id ?? CHECKLIST_ID,
      label: `Non conforme sans préconisation : ${domain}`,
      detail: `${liste(labels, 3)}. Aucun constat coché ni aucune préconisation de ce domaine n'explique ce point.`,
    });
  }

  // Points de contrôle encore « À vérifier », quand le rapport les montre
  if (conf) {
    const n = audit.checklist.filter((c) => c.state === 'todo').length;
    if (n) issues.push({ kind: 'a-verifier', target: conf.id, label: `${pluriel(n, 'point de contrôle encore à vérifier', 'points de contrôle encore à vérifier')}`, detail: 'Ils apparaissent dans le rapport sans être notés.' });
  }
  return issues;
}

/** Nombre de lignes de la liste : les chapitres vides comptent pour une seule. */
export const issueCount = (issues: Issue[]) => issues.filter((i) => i.kind !== 'vide').length + (issues.some((i) => i.kind === 'vide') ? 1 : 0);

/**
 * Liste des points à vérifier : d'abord ceux qui ne sont pas des chapitres vides, puis une seule ligne
 * « N chapitres vides » (bouton pour les masquer du rapport, liste dépliable).
 */
export function IssueList({ issues, className, onGo, onAddReco, onHideEmpty }: { issues: Issue[]; className: string; onGo: (target: string) => void; onAddReco?: (it: Issue) => void; onHideEmpty?: () => void }) {
  const autres = issues.filter((i) => i.kind !== 'vide');
  const vides = issues.filter((i) => i.kind === 'vide');
  const ouvrir = (target: string) => (
    <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => onGo(target)}>
      Ouvrir <Icon name="arrow-right" />
    </button>
  );
  return (
    <ul className={className}>
      {autres.map((it, i) => (
        <li key={i}>
          <Icon name="warning" className="uc-icone--alerte" />
          <span className="grow">
            <strong>{it.label}</strong>
            <small>{it.detail}</small>
          </span>
          <span className="controle-export__actions">
            {it.reco && onAddReco && (
              <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => onAddReco(it)}>
                <Icon name="plus" /> Ajouter la préconisation
              </button>
            )}
            {it.target && ouvrir(it.target)}
          </span>
        </li>
      ))}
      {vides.length > 0 && (
        <li className="controle-export__ligne-vides">
          <Icon name="warning" className="uc-icone--alerte" />
          <span className="grow">
            <strong>{pluriel(vides.length, 'chapitre vide', 'chapitres vides')}</strong>
            <small>{vides.length > 1 ? 'Ils apparaîtront dans le rapport avec leur seul titre.' : 'Il apparaîtra dans le rapport avec son seul titre.'}</small>
            <details className="controle-export__vides">
              <summary>Voir {vides.length > 1 ? 'la liste' : 'le chapitre'}</summary>
              <ul>
                {vides.map((it, i) => (
                  <li key={i}>
                    <span className="grow">{it.label}</span>
                    {it.target && ouvrir(it.target)}
                  </li>
                ))}
              </ul>
            </details>
          </span>
          {onHideEmpty && (
            <span className="controle-export__actions">
              <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={onHideEmpty} data-bulle="Masque les chapitres vides du rapport">
                <Icon name="eyeOff" /> Masquer du rapport
              </button>
            </span>
          )}
        </li>
      )}
    </ul>
  );
}

/** Empreinte du contenu : sert à savoir si le rapport a changé depuis le dernier export. */
export function contentHash(audit: Audit): string {
  const s = JSON.stringify([audit.meta, audit.chapters, audit.recos]);
  let h = 5381;
  for (let i = 0; i < s.length; i++) h = ((h << 5) + h + s.charCodeAt(i)) | 0;
  return `${s.length}-${h >>> 0}`;
}

export const currentVersion = (audit: Audit) => {
  const rows = audit.docControl.history.filter((r) => (r[1] ?? '').trim());
  return rows.length ? rows[rows.length - 1][1].trim() : '';
};

/** V1.0 → V1.1, V2.9 → V2.10. Sans version reconnue : V1.0. */
export function nextVersion(current: string): string {
  const m = current.match(/^(\D*)(\d+)\.(\d+)(.*)$/);
  return m ? `${m[1]}${m[2]}.${Number(m[3]) + 1}${m[4]}` : 'V1.0';
}

export interface ExportChoice {
  /** ligne ajoutée à l'historique des évolutions, ou null pour garder la version en cours */
  version: { actor: string; version: string; subject: string } | null;
}

/**
 * Boîte avant l'export : points à vérifier (jamais bloquants) et, si le rapport a changé depuis le
 * dernier export, proposition d'une nouvelle version. `issues` est recalculé par l'appelant à chaque
 * modification : un point corrigé d'ici disparaît aussitôt.
 */
export function ExportDialog({ audit, issues, changed, onGo, onHideEmpty, onAddReco, onCancel, onExport }: { audit: Audit; issues: Issue[]; changed: boolean; onGo: (target: string) => void; onHideEmpty: () => void; onAddReco?: (it: Issue) => void; onCancel: () => void; onExport: (choice: ExportChoice) => void }) {
  const current = currentVersion(audit);
  const history = audit.docControl.history;
  const [bump, setBump] = useState(changed);
  const [version, setVersion] = useState(nextVersion(current));
  const [actor, setActor] = useState(history.length ? (history[history.length - 1][0] ?? '') : '');
  const [subject, setSubject] = useState('');

  return (
    <Modal
      titre="Exporter le rapport en PDF"
      onClose={onCancel}
      size="large"
      footer={
        <>
          <button type="button" className="uc-btn uc-btn--secondaire" onClick={onCancel}>
            Annuler
          </button>
          <button type="button" className="uc-btn uc-btn--primaire" onClick={() => onExport({ version: changed && bump ? { actor, version, subject: subject.trim() || 'Mise à jour du document' } : null })}>
            <Icon name="pdf" /> Exporter en PDF
          </button>
        </>
      }
    >
      {issues.length > 0 ? (
        <>
          <h3 className="uc-titre-section">
            Points à vérifier <span className="uc-onglet__compteur uc-num">{issueCount(issues)}</span>
          </h3>
          <p className="uc-discret">Ces points n'empêchent pas l'export.</p>
          <IssueList issues={issues} className="controle-export" onGo={onGo} onAddReco={onAddReco} onHideEmpty={onHideEmpty} />
        </>
      ) : (
        !changed && <p className="uc-discret">Le rapport est prêt à être exporté.</p>
      )}

      {changed && (
        <>
          <h3 className="uc-titre-section">Version du document</h3>
          <p className="uc-discret">Le rapport a été modifié depuis le dernier export ({current || 'sans version'}).</p>
          <div className="version-choix">
            <label className="uc-case">
              <input type="radio" name="version" checked={bump} onChange={() => setBump(true)} />
              <span>Créer une nouvelle version dans l'historique</span>
            </label>
            {bump && (
              <div className="uc-formulaire version-champs">
                <div className="uc-formulaire uc-formulaire--2col">
                  <Field label="Version">
                    <input value={version} onChange={(e) => setVersion(e.target.value)} />
                  </Field>
                  <Field label="Acteur">
                    <input value={actor} onChange={(e) => setActor(e.target.value)} placeholder="Votre nom" />
                  </Field>
                </div>
                <Field label="Objet des modifications">
                  <input value={subject} onChange={(e) => setSubject(e.target.value)} placeholder="Ex. : Ajout du site secondaire" />
                </Field>
              </div>
            )}
            <label className="uc-case">
              <input type="radio" name="version" checked={!bump} onChange={() => setBump(false)} />
              <span>Conserver la version {current || 'en cours'}</span>
            </label>
          </div>
        </>
      )}
    </Modal>
  );
}
