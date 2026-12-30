import { ensureReco, recomputeChecks } from '../actions';
import { applyCheck, constatLines, getDefs, groupsOf, OTHER, type FnField, type FnItem, type FnSet } from '../fonction';
import { autoFacts } from '../model';
import type { Audit, Block } from '../types';
import { useState } from 'react';
import { pluriel } from '../texte';
import { useEditorCtx } from './editeurCtx';
import { Icon } from './ui';
import { CategoriePliable } from './CategoriePliable';

type FnBlock = Extract<Block, { type: 'fonction' }>;
type CsBlock = Extract<Block, { type: 'constats' }>;
type Values = FnBlock['values'];

function FieldInput({ item, field, value, other, auto, onChange }: { item: FnItem; field: FnField; value: string; other: string; auto?: string; onChange: (id: string, v: string) => void }) {
  const label = `${item.label} — ${field.label}`;
  if (field.type === 'select') {
    return (
      <>
        <select value={value} onChange={(e) => onChange(field.id, e.target.value)} aria-label={label}>
          <option value="">{field.label}…</option>
          {(field.options ?? []).map((o) => (
            <option key={o}>{o}</option>
          ))}
          {field.other && <option value={OTHER}>Autre (à préciser)</option>}
        </select>
        {value === OTHER && <input value={other} placeholder="À préciser" onChange={(e) => onChange(`${field.id}_autre`, e.target.value)} aria-label={`${label} (autre)`} />}
      </>
    );
  }
  return <input type={field.type === 'number' ? 'number' : 'text'} min={field.type === 'number' ? 0 : undefined} value={value} placeholder={auto ? `${auto} (calculé)` : field.label} data-bulle={auto ? 'Valeur tirée des tableaux ; saisissez un nombre pour la remplacer' : undefined} onChange={(e) => onChange(field.id, e.target.value)} aria-label={label} className={field.type === 'number' ? 'fn-nombre' : undefined} />;
}

const ETAT_CONSTAT = {
  ok: { label: 'Point positif', badge: 'succes' },
  info: { label: 'À noter', badge: 'info' },
  defaut: { label: "Point d'attention", badge: 'alerte' },
} as const;
const etatConstat = (state: FnItem['state']) => (state === 'ok' ? ETAT_CONSTAT.ok : state === 'info' ? ETAT_CONSTAT.info : ETAT_CONSTAT.defaut);

/** Rubriques pliées par défaut (PLI-1) : état ouvert / fermé de chaque rubrique. */
function useRubriquesOuvertes(initiales: string[] = []) {
  const [ouvertes, setOuvertes] = useState<Set<string>>(() => new Set(initiales));
  const basculer = (g: string) =>
    setOuvertes((cur) => {
      const next = new Set(cur);
      if (next.has(g)) next.delete(g);
      else next.add(g);
      return next;
    });
  return { ouvertes, basculer };
}

/** Rubrique de cases (catégorie pliable commune), avec les précisions des cases cochées. */
function Checks({ set, group, values, autos = {}, ouverte, onBasculer, onCheck, onField, onAutres }: { set: FnSet; group: string; values: Values; autos?: Record<string, string>; ouverte: boolean; onBasculer: () => void; /** bloc « Fonctionnement » seulement : modifie les exemplaires supplémentaires d'une case */ onAutres?: (id: string, fn: (autres: Record<string, string>[]) => void) => void; onCheck: (item: FnItem, checked: boolean) => void; onField: (id: string, field: string, v: string) => void }) {
  const items = getDefs(set).filter((d) => (d.group || 'Divers') === group && (!d.retire || values[d.id]?.checked));
  // rubrique vide : masquée (PLI-1)
  if (items.length === 0) return null;
  const lines = items.map((item, i, list) => {
          const heading = item.section && item.section !== list[i - 1]?.section ? item.section : null;
          const v = values[item.id];
          // pas de classe fonction__ligne : cette ligne n'a pas de case à cocher
          if (item.comment)
            return (
              <div key={item.id} className="fonction__champs fonction__commentaire">
                <label className="uc-champ fonction__commentaire-champ">
                  <span className="uc-champ__libelle">{item.label}</span>
                  <textarea rows={2} value={v?.fields.texte ?? ''} placeholder={item.placeholder} onChange={(e) => onField(item.id, 'texte', e.target.value)} />
                </label>
              </div>
            );
          return (
            <div key={item.id} className={`fonction__ligne${v?.checked ? ' cochee' : ''}`}>
              {heading && <p className="fonction__section">{heading}</p>}
              <label className="uc-case">
                <input type="checkbox" checked={!!v?.checked} onChange={(e) => onCheck(item, e.target.checked)} />
                <span>{item.label}</span>
                {set === 'constats' && <span className={`uc-pastille uc-pastille--${etatConstat(item.state).badge} constat-etat`}>{etatConstat(item.state).label}</span>}
              </label>
              {v?.checked && item.fields && item.fields.length > 0 && (
                <div className="fonction__champs">
                  {item.fields.map((f) => (
                    <FieldInput key={f.id} item={item} field={f} value={v.fields[f.id] ?? ''} other={v.fields[`${f.id}_autre`] ?? ''} auto={f.auto ? autos[f.auto] : undefined} onChange={(id, val) => onField(item.id, id, val)} />
                  ))}
                </div>
              )}
              {/* plusieurs exemplaires de la même case (un second pare-feu, une autre box…), chacun avec ses champs */}
              {onAutres && v?.checked && item.fields && item.fields.length > 0 && (
                <>
                  {(v.autres ?? []).map((champs, n) => (
                    <div key={n} className="fonction__champs fonction__autre" data-exemplaire={n + 2}>
                      <span className="uc-discret fonction__autre-rang">
                        {item.label} {n + 2}
                      </span>
                      {item.fields!.map((f) => (
                        <FieldInput key={f.id} item={item} field={f} value={champs[f.id] ?? ''} other={champs[`${f.id}_autre`] ?? ''} onChange={(id, val) => onAutres(item.id, (autres) => void (autres[n][id] = val))} />
                      ))}
                      <button type="button" className="uc-btn uc-btn--discret uc-btn--petit" data-bulle={`Retirer : ${item.label} ${n + 2}`} aria-label={`Retirer : ${item.label} ${n + 2}`} onClick={() => onAutres(item.id, (autres) => void autres.splice(n, 1))}>
                        <Icon name="trash" />
                      </button>
                    </div>
                  ))}
                  <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit fonction__ajouter" onClick={() => onAutres(item.id, (autres) => void autres.push({}))}>
                    <Icon name="plus" /> Ajouter : {item.label}
                  </button>
                </>
              )}
            </div>
          );
  });
  // le titre rappelle le nombre de cases cochées
  const count = items.filter((d) => !d.comment && values[d.id]?.checked).length;
  return (
    <CategoriePliable titre={group} compteur={count > 0 ? pluriel(count, 'cochée') : undefined} ouverte={ouverte} onBasculer={onBasculer}>
      {lines}
    </CategoriePliable>
  );
}

const NOTE_LABEL = { warning: "Point d'attention", positive: 'Point positif', info: 'À noter' } as const;
const NOTE_CLASS = { warning: 'uc-encadre--alerte', positive: 'uc-encadre--succes', info: 'uc-encadre--info' } as const;

function Notes({ notes }: { notes: { kind: keyof typeof NOTE_LABEL; lines: string[] }[] }) {
  return (
    <>
      {notes.map((n) => (
        <div key={n.kind} className={`uc-encadre ${NOTE_CLASS[n.kind]}`}>
          <p className="uc-encadre__titre">{NOTE_LABEL[n.kind]}</p>
          <ul className="uc-liste">
            {n.lines.map((l, i) => (
              <li key={i}>{l}</li>
            ))}
          </ul>
        </div>
      ))}
    </>
  );
}

// ---------------------------------------------------------------------------
/** Bloc « Fonctionnement » : on coche, le rapport se compose (chiffres clés, fiches, encadrés). */
export function FonctionBlock({ block, patch }: { block: FnBlock; patch: (fn: (b: FnBlock) => void) => void }) {
  const { ouvertes, basculer } = useRubriquesOuvertes();
  const onCheck = (item: FnItem, checked: boolean) => patch((b) => applyCheck('fonction', b.values, item, checked));
  const onField = (id: string, field: string, v: string) =>
    patch((b) => {
      b.values[id] ??= { checked: true, fields: {} };
      b.values[id].fields[field] = v;
      // zone de commentaires : « cochée » quand elle est remplie (le bloc n'est alors pas vide)
      if (getDefs('fonction').some((d) => d.id === id && d.comment)) b.values[id].checked = v.trim() !== '';
    });

  const onAutres = (id: string, fn: (autres: Record<string, string>[]) => void) =>
    patch((b) => {
      const v = (b.values[id] ??= { checked: true, fields: {} });
      fn((v.autres ??= []));
    });

  if (getDefs('fonction').length === 0) return <p className="uc-discret empty-hint">Aucune case disponible.</p>;

  return (
    <div className="fonction">
      <div className="fonction__categories">
        {groupsOf('fonction').map((g) => (
          <Checks key={g} set="fonction" group={g} values={block.values} ouverte={ouvertes.has(g)} onBasculer={() => basculer(g)} onCheck={onCheck} onField={onField} onAutres={onAutres} />
        ))}
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
/** Bloc « Constats » : cocher un constat le rédige et note son point de contrôle ; les préconisations suivent. */
export function ConstatsBlock({ block, patch }: { block: CsBlock; patch: (fn: (b: CsBlock) => void) => void }) {
  const { audit, update, library } = useEditorCtx();
  const groups = groupsOf('constats').filter((g) => !block.group || g === block.group);
  // bloc limité à une seule rubrique : elle est ouverte d'emblée
  const { ouvertes, basculer } = useRubriquesOuvertes(groups.length === 1 ? groups : []);
  const autos = autoFacts(audit);
  const { ko, ok, info } = constatLines(block.values, block.group, autos);

  const onCheck = (item: FnItem, checked: boolean) =>
    update((d) => {
      const find = (chapters: Audit['chapters']): CsBlock | null => {
        for (const c of chapters) {
          const b = c.blocks.find((x) => x.id === block.id);
          if (b && b.type === 'constats') return b;
          const sub = find(c.children);
          if (sub) return sub;
        }
        return null;
      };
      const b = find(d.chapters);
      if (!b) return;
      const before = getDefs('constats').filter((def) => b.values[def.id]?.checked);
      applyCheck('constats', b.values, item, checked);
      // points de contrôle touchés : celui de la case, et ceux des cases qu'elle vient de décocher
      const touched = [item, ...before.filter((def) => !b.values[def.id]?.checked)].flatMap((def) => (def.check ? [def.check] : []));
      recomputeChecks(d, touched);
      // constat sans modèle relié à son domaine : sa préconisation est ajoutée ici et suivra le même domaine
      if (checked && item.state !== 'ok' && item.state !== 'info' && item.reco) ensureReco(d, item.reco, library, '', item.check?.domain);
    });
  const onField = (id: string, field: string, v: string) =>
    patch((b) => {
      b.values[id] ??= { checked: true, fields: {} };
      b.values[id].fields[field] = v;
    });

  if (getDefs('constats').length === 0) return <p className="uc-discret empty-hint">Aucun constat disponible.</p>;

  return (
    <div className="fonction">
      <div className="fonction__categories">
        {groups.map((g) => (
          <Checks key={g} set="constats" group={g} values={block.values} autos={autos} ouverte={ouvertes.has(g)} onBasculer={() => basculer(g)} onCheck={onCheck} onField={onField} />
        ))}
      </div>
      {(ko.length > 0 || ok.length > 0 || info.length > 0) && (
        <div className="fonction__texte fonction__texte--nu">
          <Notes
            notes={[
              ...(info.length ? [{ kind: 'info' as const, lines: info }] : []),
              ...(ko.length ? [{ kind: 'warning' as const, lines: ko }] : []),
              ...(ok.length ? [{ kind: 'positive' as const, lines: ok }] : []),
            ]}
          />
        </div>
      )}
    </div>
  );
}
