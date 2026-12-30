import { useEffect, useMemo, useRef, useState } from 'react';
import { radarSvg, scoreBarsSvg } from '../charts';
import { allBlocks, CHECK_STATES, domainScores, separerControleMessagerie, uid, vueChecklist } from '../model';
import { pluriel } from '../texte';
import type { CheckState } from '../types';
import { useEditorCtx } from './editeurCtx';
import { CategoriePliable } from './CategoriePliable';
import { entreesLigne, useMenuContextuel } from './MenuContextuel';
import { supprimerLigne } from '../lignes';
import { confirmer, demander, Icon, IconButton, PisteProgression } from './ui';

// ---------------------------------------------------------------------------
/**
 * Petit tableau à colonnes fixes (suivi du document) : barre « Ajouter » au-dessus (TAB-13),
 * actions de ligne au clic droit (menu contextuel commun), pas d'outils à droite des lignes.
 */
function MiniTable({ headers, rows, onChange, addLabel, vide }: { headers: string[]; rows: string[][]; onChange: (fn: (rows: string[][]) => void) => void; addLabel: string; vide: string }) {
  const { ouvrir, menu } = useMenuContextuel();
  const corps = useRef<HTMLTableSectionElement>(null);
  const [focusLigne, setFocusLigne] = useState<number | null>(null);
  const ligneVide = () => headers.map(() => '');
  // la ligne ajoutée ou insérée reçoit le focus et défile dans la vue (AJO-5)
  useEffect(() => {
    if (focusLigne === null) return;
    const champ = corps.current?.rows[focusLigne]?.querySelector('textarea');
    champ?.focus();
    champ?.scrollIntoView({ block: 'nearest' });
    setFocusLigne(null);
  }, [focusLigne]);
  const inserer = (r: number) => {
    onChange((rs) => void rs.splice(r, 0, ligneVide()));
    setFocusLigne(r);
  };
  const deplacer = (r: number, dir: -1 | 1) =>
    onChange((rs) => {
      const j = r + dir;
      if (j < 0 || j >= rs.length) return;
      [rs[r], rs[j]] = [rs[j], rs[r]];
    });
  return (
    <div className="mini-table">
      <div className="add-block">
        <span className="uc-champ__libelle">Ajouter</span>
        <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => inserer(rows.length)}>
          <Icon name="plus" /> {addLabel}
        </button>
      </div>
      <div className="table-scroll">
        <table className="grid">
          <thead>
            <tr>
              {headers.map((h) => (
                <th key={h} className="th-fixe">
                  {h}
                </th>
              ))}
            </tr>
          </thead>
          <tbody ref={corps}>
            {rows.length === 0 && (
              <tr>
                <td className="empty-hint" colSpan={headers.length}>
                  {vide}
                </td>
              </tr>
            )}
            {rows.map((row, r) => (
              <tr
                key={r}
                onContextMenu={(e) =>
                  ouvrir(e, entreesLigne(r, rows.length, { inserer, deplacer: (de, vers) => deplacer(de, vers > de ? 1 : -1), supprimer: () => onChange((rs) => supprimerLigne(rs, r)) }), { enSaisie: true })
                }
              >
                {headers.map((h, c) => (
                  <td key={c}>
                    <textarea rows={1} value={row[c] ?? ''} aria-label={h} onChange={(e) => onChange((rs) => void (rs[r][c] = e.target.value))} />
                  </td>
                ))}
              </tr>
            ))}
          </tbody>
        </table>
      </div>
      {menu}
    </div>
  );
}

/** Carte « Suivi du document » de l'écran Couverture et informations. */
export function DocControlCard() {
  const { audit, update } = useEditorCtx();
  const dc = audit.docControl;
  return (
    <section className="uc-panneau bloc-espace">
      <div className="uc-panneau__corps">
        <h3 className="uc-titre-section">Suivi du document</h3>
        {/* la page « Suivi du document » suit toujours la couverture, avec la mention « aucun mot de passe » */}
        {(
          <div className="suivi">
            <div className="uc-champ">
              <span className="uc-champ__libelle">Périmètre de diffusion</span>
              <MiniTable headers={['Société', 'Service', 'Support']} rows={dc.diffusion} addLabel="Destinataire" vide="Aucun destinataire." onChange={(fn) => update((d) => fn(d.docControl.diffusion))} />
            </div>
            <div className="uc-champ">
              <span className="uc-champ__libelle">Historique des évolutions</span>
              <MiniTable headers={['Acteur', 'Version', 'Date', 'Objet des modifications']} rows={dc.history} addLabel="Version" vide="Aucune version." onChange={(fn) => update((d) => fn(d.docControl.history))} />
            </div>
          </div>
        )}
      </div>
    </section>
  );
}

// ---------------------------------------------------------------------------
const STATE_ICON: Record<CheckState, string> = { todo: 'circle-dashed', ok: 'circle-check', ko: 'circle-x', na: 'circle-minus' };

/** « Le reste est conforme » : les seuls points encore à vérifier du domaine passent en conforme (les autres ne changent pas). */
export function marquerResteConforme(checklist: { domain: string; state: CheckState }[], domain: string): void {
  for (const c of checklist) if (c.domain === domain && c.state === 'todo') c.state = 'ok';
}

/**
 * « Points de contrôle » : liste cochée pendant la visite, qui alimente la note par domaine.
 * `embedded` : affichée dans le chapitre qui porte le graphique de conformité, sans titre ni graphique en double.
 */
export function ChecklistPanel({ embedded = false }: { embedded?: boolean }) {
  const { audit, update } = useEditorCtx();
  const [openNote, setOpenNote] = useState<string | null>(null);
  // domaines pliés par défaut (PLI-1) ; un domaine s'ouvre quand on y ajoute un point
  const [ouverts, setOuverts] = useState<Set<string>>(() => new Set());
  const ouvrirDomaine = (domain: string) => setOuverts((cur) => new Set(cur).add(domain));
  const basculer = (domain: string) =>
    setOuverts((cur) => {
      const next = new Set(cur);
      if (next.has(domain)) next.delete(domain);
      else next.add(domain);
      return next;
    });
  const scores = useMemo(() => domainScores(audit.checklist), [audit.checklist]);

  // Radar de conformité : visible ici, et insérable dans le rapport
  const rated = scores.filter((s) => s.score !== null).map((s) => ({ label: s.domain, score: s.score as number }));
  const radar = rated.length >= 3 ? radarSvg(rated) : rated.length ? scoreBarsSvg(rated) : null;
  const placed = allBlocks(audit).find((x) => x.block.type === 'chart' && x.block.source === 'domaines');

  // ancien point unique SPF/DKIM/DMARC affiché en trois points, séparés dans l'audit à la première modification
  const points = useMemo(() => vueChecklist(audit.checklist), [audit.checklist]);
  const done = points.filter((c) => c.state !== 'todo').length;
  // compteurs « à vérifier » sur les points affichés (la note, elle, reste celle du rapport)
  const aVerifier = (domain: string) => points.filter((c) => c.domain === domain && c.state === 'todo').length;

  const patch = (id: string, fn: (c: (typeof audit.checklist)[number]) => void) =>
    update((d) => {
      let c = d.checklist.find((x) => x.id === id);
      if (!c && separerControleMessagerie(d.checklist)) c = d.checklist.find((x) => x.id === id);
      if (c) fn(c);
    });
  const removePoint = (id: string) =>
    update((d) => {
      if (!d.checklist.some((x) => x.id === id)) separerControleMessagerie(d.checklist);
      d.checklist = d.checklist.filter((x) => x.id !== id);
    });

  const addPoint = async (domain: string) => {
    const label = await demander({ title: `Ajouter un point de contrôle — ${domain}`, label: 'Point à vérifier', placeholder: 'Ex. : Le firmware des bornes Wi-Fi est à jour' });
    if (!label) return;
    update((d) => void d.checklist.push({ id: uid(), domain, label, state: 'todo', note: '' }));
    ouvrirDomaine(domain);
  };

  const addDomain = async () => {
    const domain = await demander({ title: 'Ajouter un domaine', label: 'Nom du domaine', placeholder: 'Ex. : Téléphonie' });
    if (!domain) return;
    const label = await demander({ title: `Premier point de contrôle — ${domain}`, label: 'Point à vérifier' });
    if (!label) return;
    update((d) => void d.checklist.push({ id: uid(), domain, label, state: 'todo', note: '' }));
    ouvrirDomaine(domain);
  };

  const removeDomain = async (domain: string) => {
    const n = audit.checklist.filter((c) => c.domain === domain).length;
    const ok = await confirmer({ title: 'Supprimer ce domaine ?', message: `« ${domain} » et ${n > 1 ? `ses ${pluriel(n, 'point')} de contrôle seront supprimés` : 'son point de contrôle seront supprimés'} du document. Ctrl+Z annule la suppression.`, confirmLabel: 'Supprimer', danger: true });
    if (ok) update((d) => void (d.checklist = d.checklist.filter((c) => c.domain !== domain)));
  };

  return (
    <div className={embedded ? 'controle-integre' : 'chapter-editor info-panel'}>
      {/* PRI-2 : hors du chapitre de conformité, le nom de l'étape est déjà dans la barre d'étapes */}
      {embedded && <h2 className="uc-titre-section">Points de contrôle</h2>}
      {!embedded && (
      <section className="uc-panneau bloc-espace">
        <header className="uc-panneau__entete">
          <h3 className="uc-panneau__titre">Niveau de conformité par domaine</h3>
        </header>
        <div className="uc-panneau__corps">
          {radar ? (
            <>
              <div className="chart-preview" dangerouslySetInnerHTML={{ __html: radar }} />
              <p className="uc-discret radar-note">
                {placed ? `Ce graphique figure dans le rapport, chapitre « ${placed.chapter.title} ».` : "Ce graphique n'est pas dans le rapport."}
              </p>
            </>
          ) : (
            <p className="uc-discret">Aucun point noté pour l'instant.</p>
          )}
        </div>
      </section>
      )}
      <div className="uc-progression bloc-espace">
        <div className="uc-progression__entete">
          <span>Points vérifiés</span>
          <span className="uc-progression__valeur">
            {done} / {points.length}
          </span>
        </div>
        <PisteProgression pct={points.length ? Math.round((done / points.length) * 100) : 0} />
      </div>

      <section className="uc-panneau bloc-espace">
        <div className="uc-panneau__corps">
          <div className="add-block">
            <span className="uc-champ__libelle">Ajouter</span>
            <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => void addDomain()}>
              <Icon name="plus" /> Domaine
            </button>
          </div>
          {scores.length === 0 && <p className="uc-discret empty-hint">Aucun point de contrôle.</p>}
          {scores.map((s) => ({ ...s, todo: aVerifier(s.domain) })).map((s) => (
            <CategoriePliable
              key={s.domain}
              titre={s.domain}
              compteur={s.todo > 0 ? `${s.todo} à vérifier` : undefined}
              ouverte={ouverts.has(s.domain)}
              onBasculer={() => basculer(s.domain)}
              actions={
                <div className="uc-panneau__actions controle-entete">
                  {s.score !== null && <span className={`uc-pastille uc-pastille--${s.score >= 80 ? 'succes' : s.score >= 50 ? 'alerte' : 'erreur'}`}>{s.score} % conforme</span>}
                  {s.todo > 0 && (
                    <button
                      type="button"
                      className="uc-btn uc-btn--discret uc-btn--petit reste-conforme"
                      data-bulle={`${s.todo > 1 ? `Noter conformes les ${s.todo} points encore à vérifier` : 'Noter conforme le point encore à vérifier'} de ce domaine (Ctrl+Z pour annuler)`}
                      onClick={() => update((d) => marquerResteConforme(d.checklist, s.domain))}
                    >
                      <Icon name="check" /> Le reste est conforme
                    </button>
                  )}
                  <IconButton icon="plus" bulle="Ajouter un point de contrôle" onClick={() => void addPoint(s.domain)} />
                  <IconButton icon="trash" bulle="Supprimer le domaine" danger onClick={() => void removeDomain(s.domain)} />
                </div>
              }
            >
              <ul className="controles">
                {points
                  .filter((c) => c.domain === s.domain)
                  .map((c) => (
                    <li key={c.id} className={`controle controle--${c.state}`}>
                      <div className="controle__ligne">
                        <Icon name={STATE_ICON[c.state]} className="controle__etat" />
                        <span className="grow">{c.label}</span>
                        <div className="controle__choix" role="radiogroup" aria-label={c.label}>
                          {CHECK_STATES.map((st) => (
                            <button key={st.id} type="button" role="radio" aria-checked={c.state === st.id} className={`controle__btn${c.state === st.id ? ' actif' : ''}`} onClick={() => patch(c.id, (x) => void (x.state = st.id))}>
                              {st.label}
                            </button>
                          ))}
                        </div>
                        <IconButton icon="note" bulle={c.note ? 'Modifier la note' : 'Ajouter une note'} onClick={() => setOpenNote(openNote === c.id ? null : c.id)} />
                        <IconButton icon="trash" bulle="Supprimer ce point" danger onClick={() => removePoint(c.id)} />
                      </div>
                      {(openNote === c.id || c.note) && (
                        <textarea className="controle__note" rows={1} value={c.note} placeholder="Constat relevé sur place…" aria-label={`Note : ${c.label}`} onChange={(e) => patch(c.id, (x) => void (x.note = e.target.value))} />
                      )}
                    </li>
                  ))}
              </ul>
            </CategoriePliable>
          ))}
        </div>
      </section>
    </div>
  );
}
