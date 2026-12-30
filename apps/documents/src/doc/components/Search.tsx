import { useMemo, useState } from 'react';
import { flattenEnabled, searchAudit } from '../model';
import { useEditorCtx } from './editeurCtx';
import { Icon, Modal } from './ui';

/** Recherche dans tout l'audit : titres, textes, tableaux, préconisations. Un clic ouvre la page. */
export function SearchModal({ onGo, onClose }: { onGo: (chapterId: string) => void; onClose: () => void }) {
  const { audit } = useEditorCtx();
  const [query, setQuery] = useState('');
  const hits = useMemo(() => searchAudit(audit, query), [audit, query]);
  const numbers = useMemo(() => new Map(flattenEnabled(audit.chapters).map((f) => [f.chapter.id, f.number])), [audit.chapters]);
  const ready = query.trim().length >= 2;
  return (
    <Modal titre="Rechercher dans le document" onClose={onClose}>
      <div className="uc-saisie-icone recherche__champ">
        <Icon name="search" />
        <input className="uc-saisie" autoFocus value={query} placeholder="Un mot, un nom de poste, une adresse IP…" aria-label="Rechercher dans le document" onChange={(e) => setQuery(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && hits[0] && (onGo(hits[0].chapterId), onClose())} />
      </div>
      <div className="search-results recherche__resultats">
        {ready && <p className="uc-discret recherche__compte">{hits.length ? `${hits.length} résultat${hits.length > 1 ? 's' : ''}` : `Aucun passage ne contient « ${query.trim()} ».`}</p>}
        {hits.map((h, i) => (
          <button
            type="button"
            key={`${h.chapterId}-${i}`}
            className="search-hit"
            onClick={() => {
              onGo(h.chapterId);
              onClose();
            }}
          >
            <strong>
              {numbers.get(h.chapterId) ? `${numbers.get(h.chapterId)} ` : ''}
              {h.title}
            </strong>
            {h.excerpt && <small>{h.excerpt}</small>}
          </button>
        ))}
      </div>
    </Modal>
  );
}
