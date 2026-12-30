import { Fragment, memo, useMemo, useRef, useState } from 'react';
import { useEditorCtx } from './editeurCtx';
import { BackupGuide } from './BackupGuide';
import { chartSvg } from '../renderdata';
import { urlMedia } from '../hote';
import { enregistrerImages, FORMATS_ACCEPTES, IMAGE_ACCEPT, isSupportedImage } from '../images';
import { pngDuSchema, type SchemaClient } from '../schemasClient';
import { allBlocks, alpha, BLOCK_LABELS, deplacerColonne, domainScores, isOsHeader, newBlock, OS_LIST, presetOf, stateForOs, STATES, uid } from '../model';
import { ConstatsBlock, FonctionBlock } from './Fonction';
import { ensureReco, hasReco } from '../actions';
import type { Audit, Block, CalloutKind } from '../types';
import { RichText } from './RichText';
import { Icon, IconButton, Modal } from './ui';
import { entreesLigne, useMenuContextuel } from './MenuContextuel';
import { deplacerLigne, insererLigne, supprimerLigne } from '../lignes';


type Patch<B> = (fn: (b: B) => void) => void;
type Of<T extends Block['type']> = Extract<Block, { type: T }>;

// ---------------------------------------------------------------------------
/**
 * Croix posée en haut à gauche d'une image (bloc d'images, logo du client) : la supprime. Visible au
 * survol de l'image et quand le clavier y arrive. La suppression s'annule par Ctrl+Z.
 */
export function SupprimerImage({ onClick, label = "Supprimer l'image" }: { onClick: () => void; label?: string }) {
  return (
    <button type="button" className="image-supprimer" data-bulle={label} aria-label={label} onClick={onClick}>
      <Icon name="close" />
    </button>
  );
}

function ImagesBlock({ block, patch }: { block: Of<'images'>; patch: Patch<Of<'images'>> }) {
  const { sessionId, notify } = useEditorCtx();
  const input = useRef<HTMLInputElement>(null);
  const [busy, setBusy] = useState(false);
  const [over, setOver] = useState(false);

  const addFiles = async (files: File[]) => {
    const ok = files.filter(isSupportedImage);
    if (ok.length < files.length) notify(FORMATS_ACCEPTES, 'error');
    if (!ok.length) return;
    setBusy(true);
    try {
      // un fichier refusé (photo HEIC illisible…) n'empêche pas les autres d'entrer
      const { fichiers, erreurs } = await enregistrerImages(ok, (ext, data) => window.api.saveImage(sessionId, ext, data));
      for (const erreur of erreurs) notify(erreur, 'error');
      const added = fichiers.map((file) => ({ id: uid(), file, caption: '' }));
      patch((b) => {
        b.items.push(...added);
      });
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e), 'error');
    } finally {
      setBusy(false);
    }
  };

  // un ou plusieurs schémas réseau du client, insérés en image (légende : leur nom)
  const [choixSchemas, setChoixSchemas] = useState<{ liste: SchemaClient[]; coches: Set<string> } | null>(null);
  const insererSchemas = async (liste: SchemaClient[]) => {
    setBusy(true);
    try {
      const added: { id: string; file: string; caption: string }[] = [];
      for (const s of liste) added.push({ id: uid(), file: await window.api.saveImage(sessionId, 'png', await pngDuSchema(s.schema)), caption: `Schéma réseau – ${s.nom}` });
      patch((b) => {
        b.items.push(...added);
      });
      notify(liste.length > 1 ? `${liste.length} schémas réseau insérés.` : 'Schéma réseau inséré.', 'succes');
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e), 'error');
    } finally {
      setBusy(false);
    }
  };
  const proposerSchemas = async () => {
    try {
      const liste = (await window.api.clientSchemas?.()) ?? [];
      if (!liste.length) notify('Ce client n’a encore aucun schéma réseau : il se dessine dans la rubrique Schéma réseau de sa fiche.', 'info');
      else if (liste.length === 1) await insererSchemas(liste);
      else setChoixSchemas({ liste, coches: new Set([liste[0].cle]) });
    } catch (e) {
      notify(e instanceof Error ? e.message : String(e), 'error');
    }
  };

  return (
    <div
      className={`images-block${over ? ' drag-over' : ''}`}
      // focalisable : après un clic dans le bloc (hors champ), « Ctrl+V » y colle les images
      tabIndex={0}
      onMouseDown={(e) => {
        if (!(e.target instanceof Element) || !e.target.closest('input, select, textarea, button, [contenteditable="true"]')) e.currentTarget.focus({ preventScroll: true });
      }}
      onDragOver={(e) => {
        if (e.dataTransfer.types.includes('Files')) {
          e.preventDefault();
          setOver(true);
        }
      }}
      onDragLeave={() => setOver(false)}
      onDrop={(e) => {
        if (!e.dataTransfer.files.length) return;
        e.preventDefault();
        setOver(false);
        void addFiles([...e.dataTransfer.files]);
      }}
      onPaste={(e) => {
        const files = [...e.clipboardData.files];
        if (files.length) {
          e.preventDefault();
          void addFiles(files);
        }
      }}
    >
      <div className="block-options">
        <label>
          Colonnes
          <select value={block.columns} onChange={(e) => patch((b) => void (b.columns = Number(e.target.value)))}>
            <option value={1}>1</option>
            <option value={2}>2</option>
            <option value={3}>3</option>
          </select>
        </label>
        {block.columns === 1 && (
          <label>
            Largeur
            <input type="range" min={30} max={100} step={5} value={block.width} onChange={(e) => patch((b) => void (b.width = Number(e.target.value)))} />
            <span className="uc-discret">{block.width} %</span>
          </label>
        )}
      </div>
      <div className="thumbs">
        {block.items.map((it, i) => (
          <figure key={it.id} className="thumb">
            <div className="thumb-img">
              <img src={urlMedia(`session/${sessionId}/${it.file}`)} alt={it.caption || 'Image'} loading="lazy" decoding="async" />
              {/* croix en haut à gauche : supprime l'image (Ctrl+Z la rétablit) */}
              <SupprimerImage onClick={() => patch((b) => void b.items.splice(i, 1))} />
              <div className="thumb-actions">
                <IconButton icon="left" bulle="Déplacer avant" disabled={i === 0} onClick={() => patch((b) => void b.items.splice(i - 1, 0, b.items.splice(i, 1)[0]))} />
                <IconButton icon="right" bulle="Déplacer après" disabled={i === block.items.length - 1} onClick={() => patch((b) => void b.items.splice(i + 1, 0, b.items.splice(i, 1)[0]))} />
              </div>
              {/* légende posée dans le cadre de l'image, sur sa partie basse */}
              <input className="thumb-caption" placeholder="Légende" aria-label="Légende de l'image" value={it.caption} onChange={(e) => patch((b) => void (b.items[i].caption = e.target.value))} />
            </div>
          </figure>
        ))}
        <button type="button" className="thumb-add" onClick={() => input.current?.click()} disabled={busy}>
          <Icon name="image" size={22} />
          <span>{busy ? 'Import en cours…' : 'Ajouter des images'}</span>
          <small>glisser-déposer ou Ctrl+V</small>
        </button>
        {window.api.clientSchemas && (
          <button type="button" className="thumb-add" id="inserer-schema-client" onClick={() => void proposerSchemas()} disabled={busy}>
            <Icon name="image" size={22} />
            <span>Insérer un schéma du client</span>
            <small>en image, depuis sa rubrique Schéma réseau</small>
          </button>
        )}
      </div>
      {choixSchemas && (
        <Modal
          titre="Insérer des schémas réseau"
          onClose={() => setChoixSchemas(null)}
          footer={
            <>
              <button type="button" className="uc-btn uc-btn--secondaire" onClick={() => setChoixSchemas(null)}>
                Annuler
              </button>
              <button
                type="button"
                className="uc-btn uc-btn--primaire"
                disabled={!choixSchemas.coches.size}
                onClick={() => {
                  const choisis = choixSchemas.liste.filter((s) => choixSchemas.coches.has(s.cle));
                  setChoixSchemas(null);
                  void insererSchemas(choisis);
                }}
              >
                Insérer
              </button>
            </>
          }
        >
          <p className="uc-discret">Chaque schéma entre en image, à sa dernière version ; il se modifie dans la rubrique Schéma réseau du client.</p>
          {choixSchemas.liste.map((s) => (
            <label key={s.cle} className="uc-case">
              <input
                type="checkbox"
                checked={choixSchemas.coches.has(s.cle)}
                onChange={(e) => {
                  const coches = new Set(choixSchemas.coches);
                  if (e.target.checked) coches.add(s.cle);
                  else coches.delete(s.cle);
                  setChoixSchemas({ ...choixSchemas, coches });
                }}
              />
              {s.nom}
            </label>
          ))}
        </Modal>
      )}
      <input
        ref={input}
        type="file"
        accept={IMAGE_ACCEPT}
        multiple
        hidden
        onChange={(e) => {
          void addFiles([...(e.target.files ?? [])]);
          e.target.value = '';
        }}
      />
    </div>
  );
}

/**
 * Texte du calque qui donne sa taille à une cellule de l'éditeur : les mots de 18 caractères au plus (nom,
 * adresse IP ou MAC, date) y sont insécables, trait d'union compris (« CAM-PARKING-NORD » : liant sans chasse
 * après chaque trait) ; un mot plus long (chemin, URL) y reçoit une coupure possible tous les 14 caractères.
 * La largeur minimale de la colonne est ainsi celle de son plus long mot, comme dans le rapport.
 */
const texteDeMesure = (texte: string) =>
  texte.replace(/\S+/gu, (mot) => {
    const car = [...mot];
    return car.length > 18 ? car.map((ch, i) => (i > 0 && i % 14 === 0 ? `​${ch}` : ch)).join('') : mot.replace(/-/g, '-⁠');
  });

/**
 * Liste (système, état) : posée sur un calque portant son choix, comme les champs. La colonne prend la
 * largeur du choix affiché (sur une ligne), et non celle de l'option la plus longue de la liste, que le
 * navigateur donnerait à la liste seule : la place va aux colonnes de texte.
 */
const Choix = ({ valeur, children }: { valeur: string | undefined; children: React.ReactNode }) => (
  <span className="cellule-auto cellule-auto--court cellule-choix" data-texte={valeur || '—'}>
    {children}
  </span>
);

/** Colonnes courtes (14 caractères au plus par ligne : adresse IP, RAM, date, « Windows 11 ») : jamais de retour à la ligne. */
const colonnesCourtes = (headers: string[], rows: string[][]): boolean[] =>
  headers.map((_, c) => rows.every((r) => (r[c] ?? '').split('\n').every((l) => [...l.trim()].length <= 14)));

/** Actions d'une ligne de tableau : objet stable d'un rendu à l'autre, qui passe toujours par le dernier `patch`. */
interface ActionsLigne {
  patch: Patch<Of<'table'>>;
  pasteGrid: (e: React.ClipboardEvent, r: number, c: number) => void;
  /** clic droit sur la ligne : menu des actions de ligne */
  menuLigne: (e: React.MouseEvent, r: number) => void;
}

/** Nom d'un champ de cellule pour les lecteurs d'écran : titre de la colonne, sinon sa position. */
const nomCellule = (titre: string | undefined, c: number, r: number) => `${(titre ?? '').trim() || `Colonne ${c + 1}`}, ligne ${r + 1}`;

/** Largeurs éventuelles d'un tableau (tableaux produits, anciens formats), tenues au pas des titres. */
const largeursDe = (table: Of<'table'>, n: number): unknown[] | null => {
  const l = (table as { widths?: unknown }).widths;
  return Array.isArray(l) && l.length === n ? l : null;
};

/** Graphiques de l'audit qui comptent une colonne de ce tableau. */
const graphiquesDe = (table: Of<'table'>, audit: Audit) =>
  allBlocks(audit)
    .map((x) => x.block)
    .filter((b): b is Of<'chart'> => b.type === 'chart' && b.source === 'table' && b.tableId === table.id);

/** Insère une colonne vide à la place `i` (titre, cellules, colonne d'état, largeurs, graphiques). */
function insererColonne(table: Of<'table'>, i: number, audit?: Audit) {
  const n = table.headers.length;
  const largeurs = largeursDe(table, n);
  table.headers.splice(i, 0, `Colonne ${n + 1}`);
  for (const row of table.rows) {
    if (row.length < i) continue; // ligne incomplète : sa fin est vide de toute façon
    row.splice(i, 0, '');
  }
  if (largeurs) largeurs.splice(i, 0, 'auto');
  if (table.stateCol !== null && table.stateCol >= i) table.stateCol++;
  if (audit) for (const g of graphiquesDe(table, audit)) if (g.column >= i) g.column++;
}

/** Supprime la colonne `c` (titre, cellules, colonne d'état, largeurs ; les graphiques qui la comptaient reviennent à la première). */
function supprimerColonne(table: Of<'table'>, c: number, audit?: Audit) {
  const n = table.headers.length;
  if (n <= 1 || c < 0 || c >= n) return;
  const largeurs = largeursDe(table, n);
  table.headers.splice(c, 1);
  table.rows.forEach((r) => r.splice(c, 1));
  if (largeurs) largeurs.splice(c, 1);
  if (table.stateCol !== null) table.stateCol = table.stateCol === c ? null : table.stateCol > c ? table.stateCol - 1 : table.stateCol;
  if (audit) for (const g of graphiquesDe(table, audit)) g.column = g.column === c ? 0 : g.column > c ? g.column - 1 : g.column;
}

/**
 * Une ligne du tableau : mémorisée, elle n'est rendue de nouveau que si
 * ses propres cellules, les titres, la colonne d'état ou les colonnes courtes changent. Une frappe dans
 * une cellule ne rend ainsi qu'une ligne, et non tout le tableau.
 */
const LigneTableau = memo(function LigneTableau({ row, r, headers, stateCol, courtesCle, actions }: { row: string[]; r: number; headers: string[]; stateCol: number | null; /** une lettre par colonne : « 1 » colonne courte */ courtesCle: string; actions: ActionsLigne }) {
  const { patch, pasteGrid, menuLigne } = actions;
  const menu = (e: React.MouseEvent) => menuLigne(e, r);
  return (
    <Fragment>
      <tr onContextMenu={menu}>
        {headers.map((h, c) => {
          const texte = row[c] ?? '';
          return (
            <td key={c}>
              {stateCol === c ? (
                <Choix valeur={row[c]}>
                  <select value={row[c] ?? ''} aria-label={nomCellule(h, c, r)} onChange={(e) => patch((b) => void (b.rows[r][c] = e.target.value))}>
                    <option value="">—</option>
                    {STATES.map((s) => (
                      <option key={s}>{s}</option>
                    ))}
                  </select>
                </Choix>
              ) : isOsHeader(headers[c]) ? (
                <Choix valeur={row[c]}>
                  <select
                    value={row[c] ?? ''}
                    aria-label={nomCellule(h, c, r)}
                    onChange={(e) =>
                      patch((b) => {
                        const before = b.rows[r][c] ?? '';
                        b.rows[r][c] = e.target.value;
                        if (b.stateCol === null) return;
                        const state = b.rows[r][b.stateCol] ?? '';
                        if (!state || state === stateForOs(before)) b.rows[r][b.stateCol] = stateForOs(e.target.value);
                      })
                    }
                  >
                    <option value="">—</option>
                    {row[c] && !OS_LIST.includes(row[c]) && <option>{row[c]}</option>}
                    {OS_LIST.map((s) => (
                      <option key={s}>{s}</option>
                    ))}
                  </select>
                </Choix>
              ) : (
                <span className={courtesCle[c] === '1' ? 'cellule-auto cellule-auto--court' : 'cellule-auto'} data-texte={texteDeMesure(texte)}>
                  <textarea
                    rows={1}
                    value={texte}
                    aria-label={nomCellule(h, c, r)}
                    onChange={(e) => patch((b) => void (b.rows[r][c] = e.target.value))}
                    onPaste={(e) => pasteGrid(e, r, c)}
                  />
                </span>
              )}
            </td>
          );
        })}
      </tr>
    </Fragment>
  );
});

function TableBlock({ block, patch }: { block: Of<'table'>; patch: Patch<Of<'table'>> }) {
  const [guide, setGuide] = useState(false);
  const cols = block.headers.length;
  const courtes = useMemo(() => colonnesCourtes(block.headers, block.rows), [block.headers, block.rows]);
  const courtesCle = courtes.map((x) => (x ? '1' : '0')).join('');
  const { update } = useEditorCtx();
  const tableau = useRef<HTMLTableElement>(null);
  const { ouvrir, menu } = useMenuContextuel();

  /**
   * Modifie le tableau et les graphiques de l'audit qui comptent une de ses colonnes, en une seule
   * modification (Ctrl+Z l'annule d'un coup).
   */
  const avecAudit = (fn: (b: Of<'table'>, d: Audit) => void) =>
    update((d) => {
      const b = allBlocks(d).find((x) => x.block.id === block.id)?.block;
      if (b && b.type === 'table') fn(b, d);
    });

  /** Pose le focus dans le premier champ de la ligne `r` et la fait venir à l'écran (après le rendu). */
  const focaliserLigne = (r: number) =>
    requestAnimationFrame(() => {
      const ligne = tableau.current?.querySelectorAll('tbody > tr:not(.ligne-ports)')[r];
      const champ = ligne?.querySelector<HTMLElement>('textarea, select, input');
      champ?.focus({ preventScroll: true });
      ligne?.scrollIntoView({ block: 'nearest' });
    });

  const ajouterLigne = () => {
    patch((b) => void b.rows.push(b.headers.map(() => '')));
    focaliserLigne(block.rows.length);
  };

  /** Actions d'une colonne, au clic droit sur son en-tête (aucun outil posé dans l'en-tête). */
  const menuColonne = (e: React.MouseEvent, c: number) =>
    ouvrir(e, [
      {
        label: 'Renommer la colonne',
        icon: 'pencil',
        run: () =>
          requestAnimationFrame(() => {
            const titre = tableau.current?.querySelectorAll('thead th')[c]?.querySelector('textarea');
            titre?.focus();
            titre?.select();
          }),
      },
      { label: 'Déplacer à gauche', icon: 'left', disabled: c === 0, separe: true, run: () => avecAudit((b, d) => void deplacerColonne(b, c, c - 1, d)) },
      { label: 'Déplacer à droite', icon: 'right', disabled: c === cols - 1, run: () => avecAudit((b, d) => void deplacerColonne(b, c, c + 1, d)) },
      { label: 'Insérer une colonne à gauche', icon: 'column-insert-left', separe: true, run: () => avecAudit((b, d) => insererColonne(b, c, d)) },
      { label: 'Insérer une colonne à droite', icon: 'column-insert-right', run: () => avecAudit((b, d) => insererColonne(b, c + 1, d)) },
      // une seule colonne : elle reste (l'entrée n'apparaît pas)
      cols > 1 && { label: 'Supprimer la colonne', icon: 'trash', danger: true, separe: true, run: () => avecAudit((b, d) => supprimerColonne(b, c, d)) },
    ]);

  // `patch` change à chaque rendu de la page : les lignes reçoivent un objet stable qui appelle le dernier
  const dernierPatch = useRef(patch);
  dernierPatch.current = patch;
  // nombre de lignes et menu à jour pour l'objet stable des lignes
  const dernier = useRef({ n: block.rows.length, ouvrir, focaliserLigne });
  dernier.current = { n: block.rows.length, ouvrir, focaliserLigne };
  const actions = useRef<ActionsLigne | null>(null);
  if (!actions.current)
    actions.current = {
      patch: (fn) => dernierPatch.current(fn),
      menuLigne: (e, r) => {
        const { n, ouvrir, focaliserLigne } = dernier.current;
        const p = dernierPatch.current;
        // même dans une cellule en cours de saisie (sauf sur du texte sélectionné) ; Ctrl+Z annule
        ouvrir(
          e,
          entreesLigne(r, n, {
            inserer: (i) => (p((b) => insererLigne(b.rows, i, b.headers.length)), focaliserLigne(i)),
            deplacer: (de, vers) => p((b) => deplacerLigne(b.rows, de, vers)),
            supprimer: () => p((b) => supprimerLigne(b.rows, r)),
          }),
          { enSaisie: true },
        );
      },
      pasteGrid: (e, r, c) => {
        const text = e.clipboardData.getData('text/plain');
        if (!text.includes('\t') && !/\n./.test(text)) return; // collage simple dans la cellule
        e.preventDefault();
        const grid = text.replace(/\r/g, '').replace(/\n$/, '').split('\n').map((l) => l.split('\t'));
        dernierPatch.current((b) => {
          grid.forEach((line, dr) => {
            while (b.rows.length <= r + dr) b.rows.push(b.headers.map(() => ''));
            line.forEach((v, dc) => {
              if (c + dc < b.headers.length) b.rows[r + dr][c + dc] = v.trim();
            });
          });
        });
      },
    };

  return (
    <div className="table-block">
      {/* barre « Ajouter » au-dessus du tableau (TAB-8) ; les autres actions de ligne et de colonne sont au clic droit */}
      <div className="add-block add-block--tableau">
        <span className="uc-champ__libelle">Ajouter</span>
        <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={ajouterLigne}>
          <Icon name="plus" /> Ligne
        </button>
        {/* ouvert par le bouton principal de la page (« Guider la rédaction du plan ») */}
        {block.preset === 'sauvegardes' && <button type="button" className="guider-plan" hidden onClick={() => setGuide(true)} />}
      </div>
      <div className="table-scroll">
        {/* Tableau sur toute la largeur, colonnes réparties selon leur contenu (comme le rapport) : chaque champ
            est doublé d'un calque invisible portant son texte, qui donne sa largeur naturelle à la cellule ;
            sa largeur minimale est celle de son plus long mot (voir texteDeMesure). */}
        <table ref={tableau} className="grid grid--contenu">
          <thead>
            <tr>
              {block.headers.map((h, c) => (
                <th key={c} onContextMenu={(e) => menuColonne(e, c)}>
                  <div className="th-inner">
                    <span className="cellule-auto cellule-auto--entete" data-texte={texteDeMesure(h)}>
                      <textarea
                        rows={1}
                        value={h}
                        onChange={(e) => patch((b) => void (b.headers[c] = e.target.value.replace(/\r?\n/g, ' ')))}
                        onKeyDown={(e) => e.key === 'Enter' && e.preventDefault()}
                        aria-label={`Titre de la colonne ${c + 1}`}
                      />
                    </span>
                  </div>
                </th>
              ))}
            </tr>
          </thead>
          <tbody>
            {block.rows.map((row, r) => (
              <LigneTableau key={r} row={row} r={r} headers={block.headers} stateCol={block.stateCol} courtesCle={courtesCle} actions={actions.current!} />
            ))}
          </tbody>
        </table>
      </div>
      {menu}
      <input className="caption-input" placeholder="Légende du tableau" aria-label="Légende du tableau" value={block.caption} onChange={(e) => patch((b) => void (b.caption = e.target.value))} />
      {guide && (
        <BackupGuide
          rows={block.rows}
          onClose={() => setGuide(false)}
          onAdd={(row) =>
            patch((b) => {
              if (b.rows.length === 1 && b.rows[0].every((c) => !(c ?? '').trim())) b.rows.pop();
              b.rows.push(b.headers.map((_, i) => row[i] ?? ''));
            })
          }
        />
      )}
      {block.preset === 'postes' && block.stateCol !== null && (
        // graphique « État des postes » imprimé sous le tableau : le rédacteur peut le masquer (champ absent = affiché)
        <label className="uc-case table-graphique">
          <input type="checkbox" id={`graphique-etat-${block.id}`} checked={block.stateChart !== false} onChange={(e) => patch((b) => void (e.target.checked ? delete b.stateChart : (b.stateChart = false)))} /> Afficher le graphique « État des postes » sous le tableau
        </label>
      )}
      {block.preset === 'postes' && <ObsoleteHint block={block} />}
    </div>
  );
}

const RECO_OBSOLETES = { title: 'Remplacement des postes obsolètes', theme: 'Postes de travail', category: 'technique' as const, priority: 'moyenne' as const };

/** Postes notés « Obsolète » : propose la préconisation de remplacement. */
function ObsoleteHint({ block }: { block: Of<'table'> }) {
  const { audit, update, notify, library } = useEditorCtx();
  if (block.stateCol === null) return null;
  const n = block.rows.filter((r) => (r[block.stateCol!] ?? '') === 'Obsolète').length;
  if (n === 0 || hasReco(audit, RECO_OBSOLETES.title)) return null;
  return (
    <div className="uc-alerte uc-alerte--alerte" role="status">
      <Icon name="warning" />
      <div className="uc-alerte__contenu">
        <p className="uc-alerte__texte">
          {n} poste{n > 1 ? 's sont notés obsolètes' : ' est noté obsolète'} : leur système ne reçoit plus de correctifs de sécurité.
        </p>
        {/* bouton sous le texte de l'alerte (ALE-6) */}
        <button
          type="button"
          className="uc-btn uc-btn--secondaire uc-btn--petit uc-alerte__action"
          onClick={() => {
            update((d) => void ensureReco(d, RECO_OBSOLETES, library, "Certains postes fonctionnent avec un système d'exploitation qui n'est plus supporté par son éditeur : ils ne reçoivent plus de correctifs de sécurité et exposent l'ensemble du réseau.\nIl est recommandé de :\n- Remplacer ou mettre à niveau en priorité les postes notés obsolètes ;\n- Planifier le renouvellement des postes dont le système arrive en fin de support ;\n- Isoler du réseau, dans l'attente, les postes qui ne peuvent pas être remplacés."));
            notify('Préconisation « Remplacement des postes obsolètes » ajoutée.', 'succes');
          }}
        >
          <Icon name="plus" /> Ajouter la préconisation
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
/** Détail sous le graphique de conformité : les points évalués par domaine (imprimés sous le graphique). */
function DetailConformite() {
  const { audit } = useEditorCtx();
  const domaines = domainScores(audit.checklist);
  const evalues = audit.checklist.filter((c) => c.state !== 'todo');
  if (!evalues.length) return null;
  return (
    <ul className="uc-discret detail-conformite">
      {domaines.map((d) => (
        <li key={d.domain}>
          {d.domain} : {d.ok} conforme{d.ok > 1 ? 's' : ''}, {d.ko} non conforme{d.ko > 1 ? 's' : ''}
          {d.score !== null && ` (${d.score} %)`}
        </li>
      ))}
    </ul>
  );
}

function ChartBlock({ block, patch }: { block: Of<'chart'>; patch: Patch<Of<'chart'>> }) {
  const { audit } = useEditorCtx();
  const tables = useMemo(
    () =>
      alpha(allBlocks(audit).filter((x) => x.block.type === 'table') as { block: Of<'table'>; chapter: { title: string } }[], (t) => `${t.chapter.title} — ${t.block.caption || presetOf(t.block.preset).label}`),
    [audit],
  );
  const table = tables.find((t) => t.block.id === block.tableId)?.block;
  const svg = chartSvg(audit, block);
  const sourceValue = block.source === 'recos' ? '__recos' : block.source === 'domaines' ? '__domaines' : (block.tableId ?? '');

  return (
    <div className="chart-block">
      <div className="block-options wrap">
        <label>
          Données
          <select
            value={sourceValue}
            onChange={(e) =>
              patch((b) => {
                if (e.target.value === '__recos' || e.target.value === '__domaines') {
                  b.source = e.target.value === '__recos' ? 'recos' : 'domaines';
                  b.tableId = null;
                } else {
                  b.source = 'table';
                  b.tableId = e.target.value || null;
                  b.column = 0;
                }
              })
            }
          >
            <option value="">Choisir un tableau…</option>
            <option value="__domaines">Conformité par domaine</option>
            <option value="__recos">Préconisations par priorité</option>
            {tables.map((t) => (
              <option key={t.block.id} value={t.block.id}>
                {t.chapter.title} — {t.block.caption || presetOf(t.block.preset).label}
              </option>
            ))}
          </select>
        </label>
        {block.source === 'table' && table && (
          <label>
            Colonne à compter
            <select value={block.column} onChange={(e) => patch((b) => void (b.column = Number(e.target.value)))}>
              {table.headers.map((h, i) => (
                <option key={i} value={i}>
                  {h}
                </option>
              ))}
            </select>
          </label>
        )}
        <label>
          Forme
          <select value={block.chartType} onChange={(e) => patch((b) => void (b.chartType = e.target.value as 'donut' | 'bars'))}>
            <option value="donut">{block.source === 'domaines' ? 'Radar' : 'Anneau'}</option>
            <option value="bars">Barres</option>
          </select>
        </label>
        <label>
          Largeur
          <input type="range" min={40} max={100} step={5} value={block.width} onChange={(e) => patch((b) => void (b.width = Number(e.target.value)))} />
          <span className="uc-discret">{block.width} %</span>
        </label>
      </div>
      {svg ? <div className="chart-preview" dangerouslySetInnerHTML={{ __html: svg }} /> : <p className="uc-discret empty-hint">Aucune donnée à afficher.</p>}
      {block.source === 'domaines' && <DetailConformite />}
      <input className="caption-input" placeholder="Légende du graphique" value={block.caption} onChange={(e) => patch((b) => void (b.caption = e.target.value))} />
    </div>
  );
}

// ---------------------------------------------------------------------------
const CALLOUTS: { id: CalloutKind; label: string }[] = [
  // ordre de PDF-6 / BLO-6
  { id: 'warning', label: "Point d'attention" },
  { id: 'positive', label: 'Point positif' },
  { id: 'info', label: 'À noter' },
  { id: 'measures', label: 'Mesures à prendre' },
];

export function BlockView({ block, patch, index, count, onMove, onDelete }: { block: Block; patch: Patch<any>; index: number; count: number; onMove: (dir: -1 | 1) => void; onDelete?: () => void }) {
  // nature du bloc : plus affichée au-dessus du bloc (le contenu suffit), gardée pour les lecteurs d'écran
  const label = block.type === 'table' ? presetOf(block.preset).label : block.type === 'constats' && block.group ? `Constats — ${block.group}` : BLOCK_LABELS[block.type];
  return (
    <section className={`block block-${block.type}${block.type === 'callout' ? ` callout-${block.kind}` : ''}`} aria-label={label}>
      {block.type === 'callout' && (
        <header className="block-head">
          <select className="inline-select" value={block.kind} onChange={(e) => patch((b: Of<'callout'>) => void (b.kind = e.target.value as CalloutKind))} aria-label="Type d'encadré">
            {CALLOUTS.map((c) => (
              <option key={c.id} value={c.id}>
                {c.label}
              </option>
            ))}
          </select>
        </header>
      )}
      {/* outils du bloc : posés sur son bord haut, à droite, au survol ou quand le clavier est dans le bloc */}
      <div className="block-outils">
        <IconButton icon="up" bulle="Monter le bloc" disabled={index === 0} onClick={() => onMove(-1)} />
        <IconButton icon="down" bulle="Descendre le bloc" disabled={index === count - 1} onClick={() => onMove(1)} />
        {onDelete && block.type !== 'constats' && <IconButton icon="trash" bulle="Supprimer le bloc" danger onClick={onDelete} />}
      </div>
      {block.type === 'text' && <RichText libelle="Texte" value={block.doc} onChange={(doc) => patch((b: Of<'text'>) => void (b.doc = doc))} />}
      {block.type === 'callout' && <RichText compact libelle="Texte de l'encadré" value={block.doc} onChange={(doc) => patch((b: Of<'callout'>) => void (b.doc = doc))} />}
      {block.type === 'images' && <ImagesBlock block={block} patch={patch} />}
      {block.type === 'table' && <TableBlock block={block} patch={patch} />}
      {block.type === 'chart' && <ChartBlock block={block} patch={patch} />}
      {block.type === 'fonction' && <FonctionBlock block={block} patch={patch} />}
      {block.type === 'constats' && <ConstatsBlock block={block} patch={patch} />}
      {block.type === 'pagebreak' && <div className="pagebreak-line">Saut de page</div>}
    </section>
  );
}

// ---------------------------------------------------------------------------
export function AddBlock({ onAdd }: { onAdd: (b: Block) => void }) {
  return (
    <div className="add-block">
      <span className="uc-champ__libelle">Ajouter</span>
      {/* noms de BLOCK_LABELS (BLO-9), icône plus sur chaque bouton (AJO-2) */}
      {(['images', 'text', 'callout', 'table', 'pagebreak'] as const).map((t) => (
        <button key={t} type="button" className="uc-btn uc-btn--secondaire uc-btn--petit" onClick={() => onAdd(newBlock(t))}>
          <Icon name="plus" /> {BLOCK_LABELS[t]}
        </button>
      ))}
    </div>
  );
}
