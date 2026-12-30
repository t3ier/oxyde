import { useMemo, useState } from 'react';
import { allBlocks } from '../model';
import { pluriel } from '../texte';
import { useEditorCtx } from './editeurCtx';
import { Icon, Libelle, Modal } from './ui';

const DATA = ['Machines virtuelles complètes', 'Système et données', 'Dossiers partagés', 'Bases de données', 'Messagerie et OneDrive'];
const FREQUENCY = ['Chaque jour', 'Chaque semaine', 'Chaque mois', 'En continu', 'Sauvegarde manuelle'];
const RETENTION = ['7 jours', '14 jours', '30 jours', '3 mois', '1 an', 'Inconnue'];
const DESTINATION = ['NAS sur site', 'Disque USB', 'Bandes', 'Cloud / hors site', 'NAS sur site + copie hors site'];
const OFFSITE = /cloud|hors site|externalis|distant/i;

/** Question à choix : des segments à cliquer (CHX-4), plus une réponse libre. Un second clic sur le choix l'efface. */
function Choice({ label, options, value, onChange, obligatoire }: { label: string; options: string[]; value: string; onChange: (v: string) => void; obligatoire?: boolean }) {
  const custom = value !== '' && !options.includes(value);
  return (
    <div className="uc-champ question">
      <Libelle obligatoire={obligatoire}>{label}</Libelle>
      <div className="pastilles">
        {/* segments accolés (CHX-4) ; la réponse libre reste hors du cadre */}
        <div className="uc-segments" role="radiogroup" aria-label={label} aria-required={obligatoire || undefined}>
          {options.map((o) => (
            <button key={o} type="button" role="radio" aria-checked={value === o} className={`pastille uc-segment${value === o ? ' selected' : ''}`} onClick={() => onChange(value === o ? '' : o)}>
              {o}
            </button>
          ))}
        </div>
        <input className="pastille-libre" value={custom ? value : ''} placeholder="Autre…" aria-label={`${label} — autre réponse`} onChange={(e) => onChange(e.target.value)} />
      </div>
    </div>
  );
}

/**
 * Rédaction guidée du plan de sauvegarde : cinq questions par sauvegarde, chaque réponse devient
 * une ligne du tableau. Les serveurs et NAS de l'inventaire sont proposés comme sources.
 */
export function BackupGuide({ rows, onAdd, onClose }: { rows: string[][]; onAdd: (row: string[]) => void; onClose: () => void }) {
  const { audit, notify } = useEditorCtx();
  const sources = useMemo(() => {
    const names = allBlocks(audit)
      .filter((x) => x.block.type === 'table' && ['serveurs', 'serveurs-physiques', 'serveurs-virtuels', 'nas'].includes(x.block.preset))
      .flatMap((x) => (x.block.type === 'table' ? x.block.rows.map((r) => (r[0] ?? '').split('\n')[0].trim()) : []))
      .filter(Boolean);
    return [...new Set([...names, 'Microsoft 365', 'Postes de travail'])].slice(0, 12);
  }, [audit]);
  const empty = { source: '', data: '', frequency: '', retention: '', destination: '' };
  const [a, setA] = useState(empty);
  const [added, setAdded] = useState(0);
  const set = (k: keyof typeof empty) => (v: string) => setA((cur) => ({ ...cur, [k]: v }));
  const valid = a.source.trim() !== '';

  const add = () => {
    if (!valid) return;
    onAdd([a.source, a.data, a.frequency, a.retention, a.destination]);
    setA(empty);
    setAdded((n) => n + 1);
  };
  const finish = () => {
    const all = valid ? [...rows, [a.source, a.data, a.frequency, a.retention, a.destination]] : rows;
    if (valid) add();
    const filled = all.filter((r) => r.some((c) => (c ?? '').trim()));
    if (filled.length && !filled.some((r) => OFFSITE.test(r[4] ?? ''))) notify("Aucune sauvegarde hors site dans ce plan : pensez à cocher le constat « Aucune sauvegarde externalisée ».", 'alerte');
    onClose();
  };

  return (
    <Modal
      titre="Plan de sauvegarde guidé"
      onClose={onClose}
      size="large"
      footer={
        <>
          <span className="uc-discret pied-gauche">{added > 0 ? `${pluriel(added, 'sauvegarde ajoutée', 'sauvegardes ajoutées')} au plan` : ''}</span>
          <button type="button" className="uc-btn uc-btn--secondaire" disabled={!valid} onClick={add}>
            <Icon name="plus" /> Ajouter et décrire une autre sauvegarde
          </button>
          <button type="button" className="uc-btn uc-btn--primaire" onClick={finish}>
            {valid ? 'Ajouter et terminer' : 'Terminer'}
          </button>
        </>
      }
    >
      <div className="uc-formulaire plan-guide">
        <Choice label="1. Qu'est-ce qui est sauvegardé ?" options={sources} value={a.source} onChange={set('source')} obligatoire />
        <Choice label="2. Quelles données ?" options={DATA} value={a.data} onChange={set('data')} />
        <Choice label="3. À quelle fréquence ?" options={FREQUENCY} value={a.frequency} onChange={set('frequency')} />
        <Choice label="4. Combien de temps les sauvegardes sont-elles gardées ?" options={RETENTION} value={a.retention} onChange={set('retention')} />
        <Choice label="5. Où vont-elles ?" options={DESTINATION} value={a.destination} onChange={set('destination')} />
      </div>
    </Modal>
  );
}
