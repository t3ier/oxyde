import { useRef } from 'react';
import { urlMedia } from '../hote';
import { IMAGE_ACCEPT, prepareImage } from '../images';
import { alpha, authorFor, BLOCK_LABELS, docIsEmpty, flattenEnabled, isCustomChapter, isDefaultTable, locate } from '../model';
import type { Block, BrandMode, Chapter, Config, RecoTemplate } from '../types';
import { AddBlock, BlockView, SupprimerImage } from './Blocks';
import { useEditorCtx } from './editeurCtx';
import { BrandPicker } from './Home';
import { ChecklistPanel, DocControlCard } from './Panels';
import { RecosEditor } from './Recos';
import { confirmer, Field, Icon } from './ui';

export function ChapterEditor(props: { chapterId: string; library: RecoTemplate[]; saveLibrary: (list: RecoTemplate[]) => void }) {
  return <ChapterPage {...props} />;
}

/** Affiche dans le rapport le chapitre `id` et tous ses parents masqués. Renvoie true s'il a été trouvé. */
function afficherAvecParents(chapters: Chapter[], id: string): boolean {
  for (const c of chapters) {
    if (c.id === id || afficherAvecParents(c.children, id)) {
      c.enabled = true;
      return true;
    }
  }
  return false;
}

function ChapterPage({ chapterId, library, saveLibrary }: { chapterId: string; library: RecoTemplate[]; saveLibrary: (list: RecoTemplate[]) => void }) {
  const { audit, update } = useEditorCtx();
  const root = useRef<HTMLDivElement>(null);
  const loc = locate(audit.chapters, chapterId);
  if (!loc) return <p className="uc-discret empty-hint">Choisissez une étape dans le bandeau du haut.</p>;
  const chapter = loc.node;
  const number = flattenEnabled(audit.chapters).find((f) => f.chapter.id === chapterId)?.number;

  const withChapter = (fn: (c: typeof chapter) => void) =>
    update((d) => {
      const l = locate(d.chapters, chapterId);
      if (l) fn(l.node);
    });

  const patchBlock = (blockId: string) => (fn: (b: Block) => void) =>
    withChapter((c) => {
      const b = c.blocks.find((x) => x.id === blockId);
      if (b) fn(b);
    });

  const deleteBlock = async (b: Block) => {
    // rien ne serait perdu (Ctrl+Z rattrape la suppression) : pas de confirmation (CMP-4)
    const empty =
      b.type === 'pagebreak' ||
      (b.type === 'images' && b.items.length === 0) ||
      ((b.type === 'text' || b.type === 'callout') && docIsEmpty(b.doc));
    const ok =
      empty ||
      (await confirmer({
        title: 'Supprimer ce bloc ?',
        message: `« ${BLOCK_LABELS[b.type]} » et son contenu seront supprimés du chapitre. Ctrl+Z annule la suppression.`,
        confirmLabel: 'Supprimer',
        danger: true,
      }));
    if (ok) withChapter((c) => void (c.blocks = c.blocks.filter((x) => x.id !== b.id)));
  };

  // L'action à faire en premier sur cette page, mise en avant sous le titre 
  const backup = chapter.blocks.some((b) => b.type === 'table' && b.preset === 'sauvegardes');
  const main = backup ? { icon: 'checklist', label: 'Guider la rédaction du plan', run: () => root.current?.querySelector<HTMLButtonElement>('.guider-plan')?.click() } : null;
  // chapitre du modèle : ni renommé ni supprimé, ses tableaux prédéfinis non plus
  const custom = isCustomChapter(chapter);
  /** Ajoute un bloc en fin de page, le fait venir à l'écran et y pose le focus (AJO-5, ANI-7). */
  const addBlock = (b: Block) => {
    // des images importées remplissent le bloc d'images encore vide du chapitre, s'il y en a un
    let rang = -1;
    withChapter((c) => {
      rang = b.type === 'images' ? c.blocks.findIndex((x) => x.type === 'images' && !x.items.length) : -1;
      const vide = c.blocks[rang];
      if (vide?.type === 'images' && b.type === 'images') vide.items.push(...b.items);
      else rang = c.blocks.push(b) - 1;
    });
    setTimeout(() => {
      const bloc = root.current?.querySelectorAll<HTMLElement>(':scope > .block')[rang];
      if (!bloc) return;
      const doux = !window.matchMedia('(prefers-reduced-motion: reduce)').matches;
      bloc.scrollIntoView({ behavior: doux ? 'smooth' : 'auto', block: 'nearest' });
      bloc.querySelector<HTMLElement>('.ProseMirror, .images-block, textarea, input:not([type="file"]):not([hidden]), select')?.focus({ preventScroll: true });
    }, 60);
  };

  return (
    <div className="chapter-editor" ref={root}>
      <div className="chapter-head">
        <span className="chapter-num uc-num">{number ?? '—'}</span>
        <input
          className="chapter-title"
          value={chapter.title}
          placeholder="Titre du chapitre"
          readOnly={!custom}
          onChange={(e) => custom && withChapter((c) => void (c.title = e.target.value))}
          aria-label="Titre du chapitre"
        />
      </div>
      {!number && (
        <div className="uc-alerte uc-alerte--info bloc-espace" role="status">
          <Icon name="info" />
          <div className="uc-alerte__contenu">
            <p className="uc-alerte__texte">Chapitre masqué du rapport.</p>
            {/* l'action à la place du geste caché (ALE-6) : le chapitre et ses parents masqués reviennent dans le rapport */}
            <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit uc-alerte__action" onClick={() => update((d) => afficherAvecParents(d.chapters, chapterId))}>
              <Icon name="eye" /> Afficher dans le rapport
            </button>
          </div>
        </div>
      )}

      <AddBlock onAdd={addBlock} />

      {main && (
        <div className="action-page">
          {main && (
            <button type="button" className="uc-btn uc-btn--primaire" onClick={main.run}>
              <Icon name={main.icon} /> {main.label}
            </button>
          )}
        </div>
      )}

      {chapter.blocks.map((b, i) => (
        <BlockView
          key={b.id}
          block={b}
          index={i}
          count={chapter.blocks.length}
          patch={patchBlock(b.id)}
          onMove={(dir) => withChapter((c) => void c.blocks.splice(i + dir, 0, c.blocks.splice(i, 1)[0]))}
          // tableau du modèle : pas de suppression (BlockView masque la corbeille sans onDelete)
          onDelete={!custom && isDefaultTable(b) ? undefined : () => void deleteBlock(b)}
        />
      ))}



      {/* le chapitre du niveau de conformité porte aussi la liste des points de contrôle qui l'alimentent */}
      {chapter.blocks.some((b) => b.type === 'chart' && b.source === 'domaines') && <ChecklistPanel embedded />}

      {chapter.kind === 'recos' && <RecosEditor library={library} saveLibrary={saveLibrary} />}
    </div>
  );
}

// ---------------------------------------------------------------------------
export function InfoPanel({ config }: { config: Config }) {
  const { audit, update, sessionId, notify } = useEditorCtx();
  const logoInput = useRef<HTMLInputElement>(null);
  const m = audit.meta;
  const companies = alpha(config.companies, (c) => c.name);

  const setBrand = (mode: BrandMode, filialeId: string | null) =>
    update((d) => {
      const fid = mode === 'one' ? (filialeId ?? companies[0]?.id ?? null) : null;
      const a = authorFor(config, mode, fid);
      d.meta.brandMode = mode;
      d.meta.filialeId = fid;
      d.meta.authorCompany = a.company;
      d.meta.authorAddress = a.address;
    });

  return (
    <div className="chapter-editor info-panel">
      <section className="uc-panneau bloc-espace">
        <div className="uc-panneau__corps">
          <h3 className="uc-titre-section">Rapport</h3>
          <div className="uc-formulaire">
            <Field label="Titre du rapport">
              <input value={m.title} onChange={(e) => update((d) => void (d.meta.title = e.target.value))} />
            </Field>
            <Field label="Date affichée" obligatoire>
              <input value={m.date} placeholder="Ex. : Novembre 2026" onChange={(e) => update((d) => void (d.meta.date = e.target.value))} />
            </Field>
          </div>
        </div>
      </section>

      <section className="uc-panneau bloc-espace">
        <div className="uc-panneau__corps">
          <h3 className="uc-titre-section">Client</h3>
          <div className="uc-formulaire">
            <Field label="Nom du client" obligatoire>
              <input value={m.clientName} onChange={(e) => update((d) => void (d.meta.clientName = e.target.value))} />
            </Field>
            <Field label="Adresse" obligatoire>
              <textarea rows={2} value={m.clientAddress} onChange={(e) => update((d) => void (d.meta.clientAddress = e.target.value))} />
            </Field>
          </div>
          <div className="uc-champ logo-client">
            <span className="uc-champ__libelle">Logo du client sur la couverture</span>
            <div className="logo-client__ligne">
              {m.clientLogo ? (
                // logo en place : une croix en haut à gauche le supprime (Ctrl+Z le rétablit) ; un autre logo s'importe ensuite
                <span className="logo-client__image">
                  <img src={urlMedia(`session/${sessionId}/${m.clientLogo}`)} alt="Logo du client" loading="lazy" decoding="async" />
                  <SupprimerImage label="Supprimer le logo" onClick={() => update((d) => void (d.meta.clientLogo = null))} />
                </span>
              ) : (
                <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => logoInput.current?.click()}>
                  <Icon name="image" /> Importer un logo
                </button>
              )}
              <input
                ref={logoInput}
                type="file"
                accept={IMAGE_ACCEPT}
                hidden
                onChange={async (e) => {
                  const file = e.target.files?.[0];
                  e.target.value = '';
                  if (!file) return;
                  try {
                    const { ext, data } = await prepareImage(file);
                    const saved = await window.api.saveImage(sessionId, ext, data);
                    update((d) => void (d.meta.clientLogo = saved));
                  } catch (err) {
                    notify(err instanceof Error ? err.message : String(err), 'error');
                  }
                }}
              />
            </div>
          </div>
        </div>
      </section>

      <section className="uc-panneau bloc-espace">
        <div className="uc-panneau__corps">
          <h3 className="uc-titre-section">Rédacteur</h3>
          <div className="uc-formulaire">
            <BrandPicker mode={m.brandMode} filialeId={m.filialeId} companies={companies} onChange={setBrand} />
          </div>
        </div>
      </section>

      <DocControlCard />

    </div>
  );
}
