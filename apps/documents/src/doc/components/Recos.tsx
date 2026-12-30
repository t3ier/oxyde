import { useMemo, useState } from 'react';
import { alpha, normalizeTemplate, defaultChecklist, emptyDoc, evolution, FOLLOW, isClosed, LEVELS, newReco, PRIORITIES, recoFromTemplate, sortByPriority, templateFromReco, uid } from '../model';
import { cleTitre } from '../actions';
import type { ActionMessage, FollowStatus, GenreMessage, Level, Priority, Reco, RecoTemplate } from '../types';
import { pluriel } from '../texte';
import { useEditorCtx } from './editeurCtx';
import { CategoriePliable } from './CategoriePliable';
import { RichText } from './RichText';
import { Alerte, confirmer, Field, Icon, IconButton, Libelle, Modal } from './ui';

// Priorité → état de la charte : critique = erreur, moyenne = vigilance, faible = succès
const PRIO_STATE: Record<Priority, string> = { critique: 'erreur', moyenne: 'alerte', faible: 'succes' };
const CHECK_DOMAINS = [...new Set(defaultChecklist().map((c) => c.domain))];
const prioLabel = (p: Priority) => PRIORITIES.find((x) => x.id === p)?.label ?? p;

function PriorityBadge({ priority }: { priority: Priority }) {
  return (
    <span className={`uc-pastille prio-badge prio-badge--${priority}`}>
      {prioLabel(priority)}
    </span>
  );
}

/** Champs communs à une préconisation et à un modèle. */
function RecoFields<T extends Reco | RecoTemplate>({ value, onChange, children, stacked }: { value: T; onChange: (fn: (v: T) => void) => void; children?: React.ReactNode; /** un champ par ligne (fenêtre des modèles) */ stacked?: boolean }) {
  return (
    <div className="uc-formulaire reco-fields">
      <Field label="Titre">
        <input value={value.title} onChange={(e) => onChange((v) => void (v.title = e.target.value))} />
      </Field>
      <div className={`reco-row${stacked ? ' empile' : ''}`}>
        <Field label="Thème / équipement">
          <input value={value.theme} placeholder="Ex. : Pare-feu, NAS, Antivirus" onChange={(e) => onChange((v) => void (v.theme = e.target.value))} />
        </Field>
        {children}
      </div>
      <div className="prio-ligne">
        <span className="uc-champ__libelle">Priorité</span>
        {/* segments (CHX-4) : choix au clic, rendu commun `.uc-segments` */}
        <div className="prio-choix uc-segments" role="radiogroup" aria-label="Priorité">
          {[...PRIORITIES].reverse().map((p) => (
            <button key={p.id} type="button" role="radio" aria-checked={value.priority === p.id} className={`prio-choix__btn uc-segment prio-badge--${p.id}${value.priority === p.id ? ' selected' : ''}`} onClick={() => onChange((v) => void (v.priority = p.id))}>
              <span className={`prio-dot prio-dot--${PRIO_STATE[p.id]}`} />
              {p.label}
            </button>
          ))}
        </div>
      </div>
      <div className="uc-champ">
        <Libelle obligatoire>Constat et recommandations</Libelle>
        <RichText key={`${value.id}-body`} libelle="Constat et recommandations" value={value.body} onChange={(doc) => onChange((v) => void (v.body = doc))} />
      </div>
      <div className="uc-champ">
        <span className="uc-champ__libelle">Mesures à prendre</span>
        <RichText key={`${value.id}-measures`} compact libelle="Mesures à prendre" value={value.measures} onChange={(doc) => onChange((v) => void (v.measures = doc))} />
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
export function RecosEditor({ library, saveLibrary }: { library: RecoTemplate[]; saveLibrary: (list: RecoTemplate[]) => void }) {
  const { audit, update, notify } = useEditorCtx();
  const [open, setOpen] = useState<string | null>(null);
  const [picking, setPicking] = useState(false);
  // priorités pliées par défaut (PLI-1) ; celle de la préconisation ouverte reste dépliée
  const [prioOuvertes, setPrioOuvertes] = useState<Set<Priority>>(() => new Set());
  const changes = evolution(audit);
  const estOuverte = (p: Priority, items: Reco[]) => prioOuvertes.has(p) || items.some((r) => r.id === open);
  const basculer = (p: Priority, items: Reco[]) => {
    const ouverte = estOuverte(p, items);
    setPrioOuvertes((cur) => {
      const next = new Set(cur);
      if (ouverte) next.delete(p);
      else next.add(p);
      return next;
    });
    if (ouverte && items.some((r) => r.id === open)) setOpen(null);
  };

  const patch = (id: string) => (fn: (r: Reco) => void) =>
    update((d) => {
      const r = d.recos.find((x) => x.id === id);
      if (r) fn(r);
    });

  /** Déplace une préconisation parmi celles de même priorité. */
  const move = (id: string, dir: -1 | 1) =>
    update((d) => {
      const i = d.recos.findIndex((x) => x.id === id);
      const { priority } = d.recos[i];
      let j = i + dir;
      while (j >= 0 && j < d.recos.length && d.recos[j].priority !== priority) j += dir;
      if (j < 0 || j >= d.recos.length) return;
      [d.recos[i], d.recos[j]] = [d.recos[j], d.recos[i]];
    });

  const saveAsTemplate = async (r: Reco) => {
    const existing = library.find((t) => t.title.trim().toLowerCase() === r.title.trim().toLowerCase());
    if (existing) {
      const ok = await confirmer({
        title: 'Remplacer le modèle existant ?',
        message: `Un modèle « ${existing.title} » existe déjà dans la bibliothèque. Il sera remplacé par la version de ce document.`,
        confirmLabel: 'Remplacer le modèle',
      });
      if (!ok) return;
      saveLibrary(library.map((t) => (t.id === existing.id ? templateFromReco(r, existing.id) : t)));
      notify('Modèle mis à jour dans la bibliothèque.');
    } else {
      saveLibrary([...library, templateFromReco(r)]);
      notify('Préconisation enregistrée comme modèle.');
    }
  };

  const remove = async (r: Reco) => {
    const ok = await confirmer({
      title: 'Supprimer cette préconisation ?',
      message: `« ${r.title} » sera supprimée du document ; les modèles de la bibliothèque ne sont pas modifiés. Ctrl+Z annule la suppression.`,
      confirmLabel: 'Supprimer',
      danger: true,
    });
    if (ok) update((d) => void (d.recos = d.recos.filter((x) => x.id !== r.id)));
  };

  const add = (r: Reco) => {
    update((d) => void d.recos.push(r));
    setOpen(r.id);
    setPrioOuvertes((cur) => new Set(cur).add(r.priority));
  };

  return (
    <div className="recos">
      {changes.length > 0 && (
        <div className="uc-encadre uc-encadre--info">
          <p className="uc-encadre__titre">Évolution depuis le document précédent</p>
          <ul className="uc-liste">
            {changes.map((l, i) => (
              <li key={i}>{l}</li>
            ))}
          </ul>
        </div>
      )}
      <div className="recos-bar">
        <button type="button" className="uc-btn uc-btn--primaire" onClick={() => setPicking(true)}>
          <Icon name="book" /> Ajouter depuis un modèle
        </button>
        <button type="button" className="uc-btn uc-btn--secondaire" onClick={() => add(newReco())}>
          <Icon name="plus" /> Préconisation vierge
        </button>
      </div>

      <div className="reco-group">
        <h3 className="uc-titre-section">
          Préconisations
          <span className="uc-onglet__compteur uc-num">{audit.recos.length}</span>
        </h3>
        {audit.recos.length === 0 && <p className="uc-discret empty-hint">Aucune préconisation pour l'instant.</p>}
      </div>
      {PRIORITIES.map((prio) => {
        const items = sortByPriority(audit.recos).filter((r) => r.priority === prio.id);
        // catégorie vide : masquée (PLI-1)
        if (items.length === 0) return null;
        const ouverte = estOuverte(prio.id, items);
        return (
          <CategoriePliable key={prio.id} titre={`Priorité ${prio.label.toLowerCase()}`} compteur={items.length} ouverte={ouverte} onBasculer={() => basculer(prio.id, items)}>
            {items.map((r, i) => {
              const samePrev = i > 0 && items[i - 1].priority === r.priority;
              const sameNext = i < items.length - 1 && items[i + 1].priority === r.priority;
              return (
                <article key={r.id} className={`uc-panneau reco-card reco-${PRIO_STATE[r.priority]}${open === r.id ? ' open' : ''}${isClosed(r) ? ' reco-soldee' : ''}`}>
                  <header>
                    {/* ETA-2 : le dépliage est un bouton (chevron et titre) ; les autres contrôles de l'en-tête sont à côté */}
                    <button
                      type="button"
                      className="reco-bascule"
                      aria-expanded={open === r.id}
                      onClick={() => {
                        // sa priorité reste dépliée une fois la préconisation refermée
                        setPrioOuvertes((cur) => new Set(cur).add(r.priority));
                        setOpen(open === r.id ? null : r.id);
                      }}
                    >
                      <Icon name={open === r.id ? 'down' : 'right'} className="uc-icone--atone" />
                      <span className="reco-title">{r.title || 'Sans titre'}</span>
                      {r.theme && <span className="reco-theme uc-discret">{r.theme}</span>}
                    </button>
                    {r.previous && (
                      <select className="inline-select" value={r.follow ?? 'todo'} onChange={(e) => patch(r.id)((v) => void (v.follow = e.target.value as FollowStatus))} aria-label="Suivi depuis le document précédent">
                        {FOLLOW.map((f) => (
                          <option key={f.id} value={f.id}>
                            {f.label}
                          </option>
                        ))}
                      </select>
                    )}
                    <PriorityBadge priority={r.priority} />
                    <span className="reco-tools">
                      <IconButton icon="up" bulle="Monter la préconisation" disabled={!samePrev} onClick={() => move(r.id, -1)} />
                      <IconButton icon="down" bulle="Descendre la préconisation" disabled={!sameNext} onClick={() => move(r.id, 1)} />
                      <IconButton icon="book" bulle="Enregistrer comme modèle réutilisable" onClick={() => void saveAsTemplate(r)} />
                      <IconButton icon="trash" bulle="Supprimer la préconisation" danger onClick={() => void remove(r)} />
                    </span>
                  </header>
                  {open === r.id && (
                    <RecoFields value={r} onChange={patch(r.id)}>
                      {/* facultatif : alimente le tableau « Plan d'action » */}
                      <Field label="Effort">
                        <select value={r.effort ?? 0} onChange={(e) => patch(r.id)((v) => void (v.effort = Number(e.target.value) as Level))}>
                          {LEVELS.map((l) => (
                            <option key={l.id} value={l.id}>
                              {l.label}
                            </option>
                          ))}
                        </select>
                      </Field>
                      <label className="reco-saut">
                        <input type="checkbox" checked={r.pageBreak !== false} onChange={(e) => patch(r.id)((v) => void (v.pageBreak = e.target.checked))} /> Saut de page avant cette préconisation
                      </label>
                    </RecoFields>
                  )}
                </article>
              );
            })}
          </CategoriePliable>
        );
      })}

      {picking && (
        <LibraryModal
          library={library}
          saveLibrary={saveLibrary}
          notify={notify}
          onClose={() => setPicking(false)}
          // la fenêtre reste ouverte : plusieurs modèles s'ajoutent à la suite (message dans la fenêtre)
          onInsert={(t) => add(recoFromTemplate(t))}
          dansAudit={audit.recos.map((r) => r.title)}
        />
      )}
    </div>
  );
}

// ---------------------------------------------------------------------------
// Thèmes dépliés de la fenêtre des modèles, gardés le temps de la session de l'application
const THEMES_OUVERTS = 'oxyde-documents.modeles.themes';
function lireThemes(): Set<string> {
  try {
    const v = JSON.parse(sessionStorage.getItem(THEMES_OUVERTS) ?? '[]');
    return new Set(Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : []);
  } catch {
    return new Set();
  }
}
function garderThemes(themes: Set<string>) {
  try {
    sessionStorage.setItem(THEMES_OUVERTS, JSON.stringify([...themes]));
  } catch {
    /* stockage indisponible : les thèmes seront pliés à la prochaine ouverture */
  }
}

export function LibraryModal({ library, saveLibrary, onClose, onInsert, notify, dansAudit = [] }: { library: RecoTemplate[]; saveLibrary: (list: RecoTemplate[]) => void; onClose: () => void; onInsert?: (t: RecoTemplate) => void; notify: (message: string, kind?: GenreMessage, action?: ActionMessage) => void; /** titres des préconisations de l'audit ouvert (badge « Dans le document ») */ dansAudit?: string[] }) {
  const sorted = useMemo(() => alpha(library, (t) => t.title), [library]);
  // Tout est plié à la première ouverture : on déplie un thème pour voir ses modèles
  const [selected, setSelected] = useState<string | null>(null);
  const [openThemes, setOpenThemes] = useState<Set<string>>(lireThemes);
  const [query, setQuery] = useState('');
  const [ajoutee, setAjoutee] = useState<string | null>(null);
  const presents = useMemo(() => new Set(dansAudit.map(cleTitre)), [dansAudit]);
  const estPresent = (t: RecoTemplate) => presents.has(cleTitre(t.title));
  const current = library.find((t) => t.id === selected) ?? null;
  const q = query.trim().toLowerCase();
  const shown = sorted.filter((t) => !q || `${t.title} ${t.theme}`.toLowerCase().includes(q));
  const themeOf = (t: RecoTemplate) => t.theme.trim() || 'Sans thème';
  const themes = alpha([...new Set(shown.map(themeOf))], (x) => x);
  const toggleTheme = (theme: string) =>
    setOpenThemes((cur) => {
      const next = new Set(cur);
      if (next.has(theme)) next.delete(theme);
      else next.add(theme);
      garderThemes(next);
      return next;
    });
  const inserer = (t: RecoTemplate) => {
    if (!onInsert) return;
    onInsert(t);
    setAjoutee(t.title);
  };

  const patch = (fn: (t: RecoTemplate) => void) => {
    if (!current) return;
    const copy = structuredClone(current);
    fn(copy);
    saveLibrary(library.map((t) => (t.id === copy.id ? copy : t)));
  };

  const exportAll = async () => {
    try {
      const file = await window.api.exportLibrary();
      if (file) notify(`${pluriel(library.length, 'modèle exporté', 'modèles exportés')} : ${file}`);
    } catch (e) {
      notify(`Export impossible : ${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };
  /** L'import ne fusionne pas : la liste du fichier remplace entièrement celle en place. */
  const importAll = async () => {
    try {
      const picked = await window.api.pickLibrary();
      if (!picked) return;
      const list = picked.list.map(normalizeTemplate);
      const ok = await confirmer({
        title: 'Remplacer tous les modèles ?',
        message: `${library.length > 1 ? `Les ${pluriel(library.length, 'modèle')} actuels seront remplacés` : library.length === 1 ? 'Le modèle actuel sera remplacé' : 'La liste sera remplacée'} par ${pluriel(list.length, 'modèle')} du fichier. L'ancienne liste est gardée en copie de secours.`,
        confirmLabel: 'Remplacer',
        danger: true,
      });
      if (!ok) return;
      await window.api.replaceLibrary(list);
      saveLibrary(list);
      setSelected(null);
      notify(`${pluriel(list.length, 'modèle importé', 'modèles importés')}.`);
    } catch (e) {
      notify(`Import impossible : ${e instanceof Error ? e.message : String(e)}`, 'error');
    }
  };

  const create = () => {
    const t: RecoTemplate = { id: uid(), category: 'securite', title: 'Nouveau modèle', theme: '', priority: 'moyenne', body: emptyDoc(), measures: emptyDoc() };
    saveLibrary([...library, t]);
    setSelected(t.id);
    setOpenThemes((cur) => new Set(cur).add('Sans thème'));
  };

  const remove = async () => {
    if (!current) return;
    const ok = await confirmer({
      title: 'Supprimer ce modèle ?',
      message: `« ${current.title} » sera effacé de la bibliothèque, sans retour possible ; les documents déjà rédigés ne sont pas modifiés.`,
      confirmLabel: 'Supprimer définitivement',
      danger: true,
    });
    if (!ok) return;
    const rest = library.filter((t) => t.id !== current.id);
    saveLibrary(rest);
    setSelected(null);
  };

  return (
    <Modal titre="Modèles de préconisations" onClose={onClose} size="xl">
      <div className="library">
        <aside>
          <div className="uc-saisie-icone">
            <Icon name="search" />
            <input autoFocus className="uc-saisie" placeholder="Rechercher un modèle…" value={query} onChange={(e) => setQuery(e.target.value)} aria-label="Rechercher un modèle" />
          </div>
          <div className="add-block">
            <span className="uc-champ__libelle">Ajouter</span>
            <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={create}>
              <Icon name="plus" /> Modèle
            </button>
          </div>
          <div className="library-list">
            {themes.map((theme) => {
              const items = shown.filter((t) => themeOf(t) === theme);
              // une recherche déplie les thèmes qui contiennent un résultat
              const open = openThemes.has(theme) || q.length > 0;
              return (
                <CategoriePliable key={theme} className="library-theme" titre={theme} compteur={items.length} ouverte={open} onBasculer={() => toggleTheme(theme)}>
                  {items.map((t) => (
                    <button type="button" key={t.id} className={`library-item${t.id === selected ? ' selected' : ''}`} onClick={() => setSelected(t.id)} onDoubleClick={() => inserer(t)}>
                      <span className={`prio-dot prio-dot--${PRIO_STATE[t.priority]}`} role="img" aria-label={`Priorité ${prioLabel(t.priority).toLowerCase()}`} data-bulle={`Priorité ${prioLabel(t.priority).toLowerCase()}`} />
                      <span className="grow">{t.title}</span>
                      {onInsert && estPresent(t) && <span className="uc-pastille">Dans le document</span>}
                    </button>
                  ))}
                </CategoriePliable>
              );
            })}
            {shown.length === 0 && <p className="uc-discret empty-hint">Aucun modèle.</p>}
          </div>
          <div className="library-echange">
            <button type="button" className="uc-btn uc-btn--discret uc-btn--petit" onClick={() => void exportAll()} data-bulle="Enregistre tous les modèles dans un fichier à transmettre à un collègue">
              <Icon name="download" /> Exporter
            </button>
            <button type="button" className="uc-btn uc-btn--discret uc-btn--petit" onClick={() => void importAll()} data-bulle="Remplace tous les modèles par ceux d'un fichier exporté">
              <Icon name="upload" /> Importer
            </button>
          </div>
        </aside>
        <div className="library-edit">
          {ajoutee && (
            <Alerte genre="succes" className="modele-ajoute" textes={`« ${ajoutee} » ajoutée`} />
          )}
          {current ? (
            <>
              <div className="library-actions">
                {onInsert && (
                  <button type="button" className="uc-btn uc-btn--primaire" onClick={() => inserer(current)}>
                    <Icon name="plus" /> {estPresent(current) ? 'Ajouter encore' : "Ajouter au document"}
                  </button>
                )}
                <button
                  type="button"
                  className="uc-btn uc-btn--secondaire"
                  onClick={() => {
                    const copy = { ...structuredClone(current), id: uid(), title: `${current.title} (copie)` };
                    saveLibrary([...library, copy]);
                    setSelected(copy.id);
                  }}
                >
                  <Icon name="copy" /> Dupliquer
                </button>
                <span className="grow" />
                <button type="button" className="uc-btn uc-btn--danger" onClick={() => void remove()}>
                  <Icon name="trash" /> Supprimer
                </button>
              </div>
              <RecoFields key={current.id} value={current} onChange={patch} stacked>
                <Field label="Domaine de contrôle lié" hint="Ajoutée dès qu'un point de ce domaine est non conforme, retirée quand il n'y en a plus.">
                  <select value={current.domain ?? ''} onChange={(e) => patch((t) => void (t.domain = e.target.value))}>
                    <option value="">Aucun</option>
                    {[...new Set([...CHECK_DOMAINS, current.domain ?? ''])].filter(Boolean).sort((a, b) => a.localeCompare(b, 'fr')).map((dom) => (
                      <option key={dom}>{dom}</option>
                    ))}
                  </select>
                </Field>
              </RecoFields>
            </>
          ) : (
            <div className="uc-vide">
              <Icon name="template" />
              <p className="uc-vide__titre">Aucun modèle sélectionné</p>
              <p className="uc-vide__texte">Sélectionnez un modèle dans la liste ou créez-en un.</p>
            </div>
          )}
        </div>
      </div>
    </Modal>
  );
}
