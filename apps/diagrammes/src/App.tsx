import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { IconArrowBackUp, IconArrowForwardUp, IconChevronDown, IconDeviceFloppy, IconDownload, IconFilePlus, IconFolderOpen, IconMaximize, IconMinus, IconPlus, IconTrash } from '@tabler/icons-react';

import { creerEnregistreur } from '../../documents/src/enregistreur';
import { nouvelleForme } from './formes';
import { hote, type Fichier } from './hote';
import { aimanter, aligner, annuler, avecGroupes, cadre, contient, copier, deplacer, empiler, historique, noter, nouvelId, pageReseau, pageSansContenu, pageVide, relire, retablir, supprimer, vide, type Diagramme, type Forme, type Lien, type Page, type Point } from './modele';
import { Menu, Palette, Reglages, type Actions } from './panneaux';
import { POLICE, etendue, svgPage, type Mesure } from './rendu';
import { Toile, type Vue } from './Toile';
import { FicheReseau, PaletteReseau } from './reseau/Panneaux';
import { clavier as clavierReseau, svgReseau, type PressePapiers } from './reseau/operations';
import { ToileReseau } from './reseau/ToileReseau';
import { cadrage } from '../../documents/src/schemaRendu';
import { PAS, PLAN, ajouterNoeud, cadre as cadreNoeud, ajouterVm, ajouterZone, relire as relireSchema, serveurs, type Genre, type Schema } from '../../documents/src/schema';

const contexte = document.createElement('canvas').getContext('2d')!;
const mesure: Mesure = (t, corps) => {
  contexte.font = `${corps}px "${POLICE}"`;
  return contexte.measureText(t).width;
};

const nomFichier = (chemin: string) => chemin.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, '');
const VUE: Vue = { x: 40, y: 40, z: 1 };
/** Ce qu'occupe le dessin d'une page ; nul pour une page vide. */
const emprise = (q: Page) => (q.schema ? cadrage(q.schema) : q.formes.length ? etendue(q) : null);
const dessin = (q: Page) => (q.schema ? svgReseau(q.schema) : svgPage(q, mesure));

/** Un diagramme, ou un schéma réseau (JSON) repris dans un diagramme neuf sans toucher à sa source. */
function lireFichier(f: Fichier): { diagramme: Diagramme; schema: boolean } {
  if (!f.chemin.toLowerCase().endsWith('.json')) return { diagramme: relire(f.texte), schema: false };
  const brut = JSON.parse(f.texte.replace(/^\uFEFF/, ''));
  if (!Array.isArray(brut?.noeuds)) throw new Error("Ce fichier n'est pas un schéma réseau.");
  return { diagramme: { format: 1, pages: [pageReseau(nomFichier(f.chemin), relireSchema(brut))] }, schema: true };
}

async function enPng(svg: string, l: number, h: number): Promise<Uint8Array> {
  const url = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
  try {
    const image = new Image();
    image.src = url;
    await image.decode();
    const echelle = Math.min(2, 8000 / Math.max(l, h));
    const toile = document.createElement('canvas');
    toile.width = Math.round(l * echelle);
    toile.height = Math.round(h * echelle);
    toile.getContext('2d')!.drawImage(image, 0, 0, toile.width, toile.height);
    const png = await new Promise<Blob>((ok, non) => toile.toBlob((b) => (b ? ok(b) : non(new Error('Image impossible à produire.'))), 'image/png'));
    return new Uint8Array(await png.arrayBuffer());
  } finally {
    URL.revokeObjectURL(url);
  }
}

export default function App() {
  const [hist, setHist] = useState(() => historique<Diagramme>(vide()));
  const [chemin, setChemin] = useState<string | null>(null);
  const [rang, setRang] = useState(0);
  const [selection, setSelection] = useState<Set<string>>(new Set());
  const [vue, setVue] = useState<Vue>(VUE);
  const [edition, setEdition] = useState<string | null>(null);
  const [liaison, setLiaison] = useState<string | null>(null);
  const etape = useRef('');
  const presseReseau = useRef<PressePapiers | null>(null);
  const [etat, setEtat] = useState('');
  const [message, setMessage] = useState('');
  const [recents, setRecents] = useState<string[]>([]);
  const [question, setQuestion] = useState<{ texte: string; repondre: (oui: boolean) => void } | null>(null);
  // `window.confirm` est remplacé par le module de dialogue (asynchrone, non autorisé) : question posée dans la page
  const demander = (texte: string) => new Promise<boolean>((ok) => setQuestion({ texte, repondre: (oui) => { setQuestion(null); ok(oui); } }));
  const echec = useRef('');
  const attente = useRef<Diagramme | null>(null);
  const presse = useRef<{ formes: Forme[]; liens: Lien[] } | null>(null);
  const doc = hist.present;
  const page = doc.pages[Math.min(rang, doc.pages.length - 1)];
  const dire = useCallback((e: unknown) => setMessage(e instanceof Error ? e.message : String(e)), []);

  // ---- enregistrement : dans le fichier s'il existe, sinon en brouillon
  const docRef = useRef(doc);
  docRef.current = doc;
  /** Valide la saisie en cours (son `onBlur` l'écrit) et laisse React la prendre en compte. */
  const validerSaisie = async () => {
    (document.activeElement as HTMLElement | null)?.blur?.();
    await new Promise((ok) => setTimeout(ok, 30));
  };
  const cheminRef = useRef<string | null>(null);
  cheminRef.current = chemin;
  const [enregistreur] = useState(() =>
    creerEnregistreur<{ chemin: string | null; texte: string | null }>(
      (v) => (v.chemin ? hote.enregistrer(v.chemin, v.texte!) : hote.brouillon(v.texte)),
      600,
      (s) => {
        echec.current = typeof s === 'string' ? '' : s.erreur;
        setEtat(s === 'enregistre' ? 'Enregistré' : s === 'en-cours' ? '' : `Non enregistré : ${s.erreur}`);
      },
    ),
  );
  // le diagramme tel qu'ouvert, jusqu'au premier changement : revenir ensuite à lui s'enregistre aussi
  const initial = useRef<Diagramme | null>(doc);
  useEffect(() => {
    if (doc === initial.current) return;
    initial.current = null;
    enregistreur.noter({ chemin: cheminRef.current, texte: JSON.stringify(doc) });
  }, [doc, enregistreur]);

  const charger = useCallback((d: Diagramme, c: string | null) => {
    initial.current = d;
    cheminRef.current = c;
    setHist(historique(d));
    setChemin(c);
    setRang(0);
    setSelection(new Set());
    setEtat('');
    setLiaison(null);
    etape.current = '';
    const e = emprise(d.pages[0]);
    setVue(e ? { z: 1, x: 40 - e.x, y: 40 - e.y } : VUE);
  }, []);

  /** Les pages du brouillon en attente, puis celles du schéma repris. */
  const avecBrouillon = (d: Diagramme): Diagramme => {
    const b = attente.current;
    attente.current = null;
    return b ? { format: 1, pages: [...b.pages, ...d.pages] } : d;
  };

  /** Avant de remplacer le diagramme : tout écrire, et demander pour un diagramme jamais enregistré. */
  const quitter = async () => {
    await validerSaisie();
    await enregistreur.vider();
    if (echec.current && !(await demander(`Les dernières modifications n'ont pas pu être enregistrées (${echec.current}). Les abandonner ?`))) return false;
    const perdu = !cheminRef.current && docRef.current.pages.some((q) => !pageSansContenu(q));
    if (perdu && !(await demander("Le diagramme en cours n'est pas enregistré dans un fichier. L'abandonner ?"))) return false;
    enregistreur.abandonner();
    echec.current = '';
    // seul le brouillon du diagramme abandonné s'efface
    if (!cheminRef.current) await hote.brouillon(null);
    return true;
  };
  const ouvrirFichier = async (f: Fichier) => {
    try {
      const { diagramme: d, schema } = lireFichier(f);
      if (!(await quitter())) return;
      const suite = schema ? avecBrouillon(d) : d;
      charger(suite, schema ? null : f.chemin);
      if (schema) await hote.brouillon(JSON.stringify(suite));
      else noterRecent(f.chemin);
    } catch (e) {
      dire(e);
    }
  };
  const noterRecent = (c: string) => setRecents((r) => [c, ...r.filter((x) => x !== c)].slice(0, 10));
  const fermer = async () => {
    await validerSaisie();
    await enregistreur.vider();
    return !echec.current || demander(`Les dernières modifications n'ont pas pu être enregistrées (${echec.current}). Fermer quand même ?`);
  };
  const actionsRef = useRef({ ouvrirFichier, fermer });
  actionsRef.current = { ouvrirFichier, fermer };

  useEffect(() => {
    void hote.init().then((d) => {
      setRecents(d.recents);
      if (d.erreur) dire(d.erreur);
      try {
        if (d.ouvert) {
          // un brouillon resté d'avant reviendra avec « Nouveau »
          if (d.brouillon) attente.current = relire(d.brouillon);
          const { diagramme, schema } = lireFichier(d.ouvert);
          const suite = schema ? avecBrouillon(diagramme) : diagramme;
          charger(suite, schema ? null : d.ouvert.chemin);
          if (suite !== diagramme) {
            setRang(suite.pages.length - diagramme.pages.length);
            void hote.brouillon(JSON.stringify(suite));
          }
        } else if (d.brouillon) charger(relire(d.brouillon), null);
      } catch (e) {
        dire(e);
      }
    });
    const a = hote.surFichier((c) => void hote.lire(c).then((f) => actionsRef.current.ouvrirFichier(f), dire));
    const b = hote.surFermeture(() => actionsRef.current.fermer());
    return () => {
      void a?.then((f) => f());
      void b?.then((f) => f());
    };
  }, [charger, dire]);

  // ---- modifications
  const changer = (d: Diagramme) => setHist((h) => noter(h, d));
  const modifier = (q: Page, cle = '') => {
    const memeQue = (x: Page) => x.formes.length === q.formes.length && x.liens.length === q.liens.length && x.formes.every((f, i) => f === q.formes[i]) && x.liens.every((l, i) => l === q.liens[i]) && x.nom === q.nom;
    if (memeQue(page)) return;
    const suivant = (h: typeof hist) => ({ ...h.present, pages: h.present.pages.map((x) => (x.id === q.id ? q : x)) });
    // une suite de même clé (flèche maintenue) n'est qu'une étape à annuler
    if (cle && cle === etape.current) setHist((h) => ({ ...h, present: suivant(h), apres: [] }));
    else setHist((h) => noter(h, suivant(h)));
    etape.current = cle;
  };
  /** Changement du schéma de la page ; une suite de même `cle` (frappes, flèches) n'est qu'une étape à annuler. */
  const modifierSchema = (schema: Schema, cle = '') => {
    if (schema === page.schema) return;
    const d = { ...doc, pages: doc.pages.map((x) => (x.id === page.id ? { ...x, schema } : x)) };
    if (cle && cle === etape.current) setHist((h) => ({ ...h, present: d, apres: [] }));
    else setHist((h) => noter(h, d));
    etape.current = cle;
  };
  const reseau = page.schema && { schema: page.schema, selection, selectionner: setSelection, modifier: modifierSchema, liaison, lier: setLiaison };
  /** Coin haut gauche de ce qu'on voit, un peu en retrait, et jamais au bord du plan. */
  const aInserer = () => ({ x: Math.min(PLAN.l - 600, Math.max(0, (40 - vue.x) / vue.z) + 3 * PAS), y: Math.min(PLAN.h - 400, Math.max(0, (40 - vue.y) / vue.z) + 6 * PAS) });
  /** Nouvel équipement, vers `en` ou le coin haut gauche de ce qu'on voit. */
  const ajouterEquipement = (genre: Genre, en?: Point) => {
    const s = page.schema!;
    // un peu en retrait : une zone qui l'accueille garde son titre dans le plan
    const ou = en ?? aInserer();
    let suite: Schema;
    if (genre === 'vm') {
      // une machine virtuelle va dans le serveur visé, sinon choisi (ou celui de la VM choisie), sinon le premier
      const choisie = s.noeuds.find((x) => x.genre === 'vm' && selection.has(x.id));
      const vise = en && serveurs(s).find((x) => contient(cadreNoeud(x, s), en));
      const hote = vise || serveurs(s).find((x) => selection.has(x.id) || x.id === choisie?.hote) || serveurs(s)[0];
      if (!hote) return setMessage('Ajoutez d’abord le serveur qui porte la machine virtuelle.');
      suite = ajouterVm(s, hote.id);
    } else suite = ajouterNoeud(s, genre, ou);
    modifierSchema(suite);
    setSelection(new Set([suite.noeuds[suite.noeuds.length - 1].id]));
  };
  const ajouterUneZone = () => {
    const suite = ajouterZone(page.schema!, aInserer(), [...selection]);
    modifierSchema(suite);
    setSelection(new Set([suite.zones[suite.zones.length - 1].id]));
  };
  const renommer = (id: string) => {
    setSelection(new Set([id]));
    setTimeout(() => document.querySelector<HTMLInputElement>('#fiche-nom')?.select(), 0);
  };
  const selectionnes = () => page.formes.filter((f) => selection.has(f.id));
  const coller = (c: { formes: Forme[]; liens: Lien[] }) => {
    modifier({ ...page, formes: [...page.formes, ...c.formes], liens: [...page.liens, ...c.liens] });
    setSelection(new Set([...c.formes, ...c.liens].map((x) => x.id)));
  };
  const actions: Actions = {
    formes: (patch) => modifier({ ...page, formes: page.formes.map((f) => (selection.has(f.id) ? { ...f, ...patch } : f)) }),
    liens: (patch) => modifier({ ...page, liens: page.liens.map((l) => (selection.has(l.id) ? { ...l, ...patch } : l)) }),
    aligner: (a) => modifier(aligner(page, selection, a)),
    empiler: (devant) => modifier(empiler(page, selection, devant)),
    grouper: (oui) => {
      const groupe = oui ? nouvelId() : undefined;
      modifier({ ...page, formes: page.formes.map((f) => (selection.has(f.id) ? { ...f, groupe } : f)) });
    },
    dupliquer: () => coller(copier(page, selection)),
    supprimer: () => {
      modifier(supprimer(page, selection));
      setSelection(new Set());
    },
  };
  // une page neuve de formes : au centre de la vue, sans recouvrir la précédente
  const ajouter = (type: string, en?: Point) => {
    const el = document.querySelector('.toile');
    const q = en ?? { x: ((el?.clientWidth ?? 800) / 2 - vue.x) / vue.z, y: ((el?.clientHeight ?? 500) / 2 - vue.y) / vue.z };
    const f = nouvelleForme(type, nouvelId(), 0, 0);
    f.x = aimanter(q.x - f.l / 2);
    f.y = aimanter(q.y - f.h / 2);
    while (!en && page.formes.some((g) => g.x === f.x && g.y === f.y)) {
      f.x += 24;
      f.y += 24;
    }
    modifier({ ...page, formes: [...page.formes, f] });
    setSelection(new Set([f.id]));
  };

  // ---- fichiers
  const enregistrerSous = async () => {
    const c = await hote.choisirDestination(chemin ? nomFichier(chemin) : 'Diagramme', 'oxydiag');
    if (!c) return;
    await validerSaisie();
    await enregistreur.vider();
    await hote.enregistrer(c, JSON.stringify(docRef.current));
    enregistreur.abandonner();
    echec.current = '';
    if (!cheminRef.current) await hote.brouillon(null);
    cheminRef.current = c;
    setChemin(c);
    setEtat('Enregistré');
    noterRecent(c);
  };
  const ouvrir = async () => {
    const f = await hote.choisirOuverture();
    if (f) await ouvrirFichier(f);
  };
  const nouveau = async (reseau = false) => {
    if (!(await quitter())) return;
    const repris = attente.current;
    attente.current = null;
    charger(repris ?? (reseau ? { format: 1, pages: [pageReseau('Page 1')] } : vide()), null);
    if (repris) setMessage('Brouillon repris : ce diagramme n’avait pas été enregistré.');
  };
  const exporter = async (format: 'png' | 'svg' | 'pdf') => {
    const base = chemin ? nomFichier(chemin) : 'Diagramme';
    const c = await hote.choisirDestination(format === 'pdf' || doc.pages.length === 1 ? base : `${base} - ${page.nom}`, format);
    if (!c) return;
    if (format === 'pdf') await hote.exporterPdf(c, doc.pages.map(dessin));
    else {
      const s = dessin(page);
      await hote.exporter(c, format === 'svg' ? new TextEncoder().encode(s.svg) : await enPng(s.svg, s.l, s.h));
    }
    setMessage(`Exporté : ${c}`);
  };
  const faire = (f: () => Promise<unknown>) => () => void f().catch(dire);

  const revenir = (sens: typeof annuler) => {
    etape.current = '';
    setLiaison(null);
    setSelection(new Set());
    setHist(sens);
  };

  // ---- clavier
  const clavier = useRef<(e: KeyboardEvent) => void>(() => {});
  clavier.current = (e) => {
    if (question) return;
    const k = e.key.toLowerCase();
    const ctrl = e.ctrlKey;
    const cible = e.target as HTMLElement;
    // un champ de texte garde ses touches, sauf nouveau, ouvrir et enregistrer ; une liste, celles sans Ctrl
    if (cible.matches?.('textarea, input:not([type=checkbox]):not([type=radio])') && !(ctrl && 'nos'.includes(k))) return;
    if (cible.matches?.('select') && !ctrl) return;
    const fleches: Record<string, [number, number]> = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] };
    if (ctrl && (k === 'z' || k === 'y')) revenir(k === 'y' || e.shiftKey ? retablir : annuler);
    else if (ctrl && k === 'o') faire(ouvrir)();
    else if (ctrl && k === 'n') faire(nouveau)();
    else if (ctrl && k === 's') faire(chemin ? () => validerSaisie().then(() => enregistreur.vider()) : enregistrerSous)();
    else if (page.schema) {
      if (k === 'escape') {
        setLiaison(null);
        setSelection(new Set());
      } else if (k === 'f2' && selection.size === 1) renommer([...selection][0]);
      else if (!clavierReseau(e, page.schema, selection, setSelection, modifierSchema, presseReseau)) return;
    } else if (ctrl && k === 'a') setSelection(new Set([...page.formes, ...page.liens].map((x) => x.id)));
    else if (ctrl && k === 'c') presse.current = copier(page, selection, 0);
    else if (ctrl && k === 'x') {
      presse.current = copier(page, selection, 0);
      actions.supprimer();
    } else if (ctrl && k === 'v' && presse.current) {
      const source: Page = { ...page, ...presse.current };
      presse.current = copier(source, new Set([...source.formes, ...source.liens].map((x) => x.id)));
      coller(presse.current);
    } else if (ctrl && k === 'd') actions.dupliquer();
    else if (ctrl && k === 'g') actions.grouper(!e.shiftKey);
    else if (k === 'delete' || k === 'backspace') actions.supprimer();
    else if (k === 'escape') setSelection(new Set());
    else if (k === 'f2' && selection.size === 1) setEdition([...selection][0]);
    else if (fleches[k] && selection.size) modifier(deplacer(page, avecGroupes(page, selection), fleches[k][0] * (e.shiftKey ? 8 : 1), fleches[k][1] * (e.shiftKey ? 8 : 1)), `fleches:${[...selection].join()}`);
    else return;
    e.preventDefault();
  };
  useEffect(() => {
    const f = (e: KeyboardEvent) => clavier.current(e);
    window.addEventListener('keydown', f);
    return () => window.removeEventListener('keydown', f);
  }, []);

  const ajuster = () => {
    const el = document.querySelector('.toile');
    const c = page.schema ? cadrage(page.schema) : cadre(page.formes);
    if (!el || !c) return setVue(VUE);
    const z = Math.min(1, (el.clientWidth - 64) / c.l, (el.clientHeight - 64) / c.h);
    setVue({ z, x: (el.clientWidth - c.l * z) / 2 - c.x * z, y: (el.clientHeight - c.h * z) / 2 - c.y * z });
  };
  // zoom autour du centre de la vue
  const zoomer = (facteur: number) => {
    const el = document.querySelector('.toile');
    const [cx, cy] = [(el?.clientWidth ?? 800) / 2, (el?.clientHeight ?? 500) / 2];
    const z = Math.min(4, Math.max(0.2, vue.z * facteur));
    setVue({ z, x: cx - ((cx - vue.x) / vue.z) * z, y: cy - ((cy - vue.y) / vue.z) * z });
  };
  const allerPage = (i: number) => {
    setRang(i);
    setSelection(new Set());
    setEdition(null);
    setLiaison(null);
    etape.current = '';
  };
  const ajouterPage = (reseau: boolean) => {
    const nom = `Page ${doc.pages.length + 1}`;
    changer({ ...doc, pages: [...doc.pages, reseau ? pageReseau(nom) : pageVide(nom)] });
    allerPage(doc.pages.length);
    setVue(VUE);
  };

  const outils = document.getElementById('outils-page');
  return (
    <div className="editeur">
      {outils &&
        createPortal(
          <>
            <span className="etat">
              <strong>{chemin ? nomFichier(chemin) : 'Sans titre'}</strong> {etat}
            </span>
            <Menu
              titre="Nouveau"
              bouton={<><IconFilePlus size={16} />Nouveau</>}
              choix={[
                { nom: 'Diagramme libre', faire: faire(() => nouveau()) },
                { nom: 'Schéma réseau', faire: faire(() => nouveau(true)) },
              ]}
            />
            <button type="button" className="outil" onClick={faire(ouvrir)}><IconFolderOpen size={16} />Ouvrir</button>
            {recents.length > 0 && (
              <Menu titre="Fichiers récents" bouton={<IconChevronDown size={14} />} choix={recents.map((c) => ({ nom: nomFichier(c), faire: faire(async () => ouvrirFichier(await hote.lire(c))) }))} />
            )}
            <button type="button" className="outil" onClick={faire(enregistrerSous)}><IconDeviceFloppy size={16} />Enregistrer sous…</button>
            <Menu
              titre="Exporter"
              principal
              bouton={<><IconDownload size={16} />Exporter</>}
              choix={[
                { nom: 'PDF (toutes les pages)', faire: faire(() => exporter('pdf')) },
                { nom: 'Image PNG (page)', faire: faire(() => exporter('png')) },
                { nom: 'Image SVG (page)', faire: faire(() => exporter('svg')) },
              ]}
            />
          </>,
          outils,
        )}
      {question && (
        <div className="voile">
          <div role="alertdialog" aria-label="Confirmation">
            <p>{question.texte}</p>
            <div className="boutons">
              <button type="button" className="btn" autoFocus onClick={() => question.repondre(false)}>Annuler</button>
              <button type="button" className="btn" onClick={() => question.repondre(true)}>Continuer</button>
            </div>
          </div>
        </div>
      )}
      {reseau ? <PaletteReseau ajouter={(g) => ajouterEquipement(g)} zone={ajouterUneZone} /> : <Palette ajouter={(t) => ajouter(t)} />}
      <main>
        <div className="scene">
          {reseau ? (
            <ToileReseau key={page.id} {...reseau} vue={vue} regler={setVue} deposer={ajouterEquipement} renommer={renommer} />
          ) : (
            <Toile page={page} selection={selection} selectionner={setSelection} modifier={modifier} vue={vue} regler={setVue} mesure={mesure} deposer={ajouter} edition={edition} editer={setEdition} />
          )}
          <div className="flottant" role="toolbar" aria-label="Vue">
            <button type="button" aria-label="Annuler" disabled={!hist.avant.length} onClick={() => revenir(annuler)}><IconArrowBackUp size={16} /></button>
            <button type="button" aria-label="Rétablir" disabled={!hist.apres.length} onClick={() => revenir(retablir)}><IconArrowForwardUp size={16} /></button>
            <i />
            <button type="button" aria-label="Réduire le zoom" onClick={() => zoomer(0.8)}><IconMinus size={16} /></button>
            <button type="button" className="flottant__zoom" aria-label="Revenir à 100 %" onClick={() => zoomer(1 / vue.z)}>{Math.round(vue.z * 100)} %</button>
            <button type="button" aria-label="Augmenter le zoom" onClick={() => zoomer(1.25)}><IconPlus size={16} /></button>
            <button type="button" aria-label="Tout voir" onClick={ajuster}><IconMaximize size={16} /></button>
          </div>
          {message && (
            <button type="button" className="avis" role="status" onClick={() => setMessage('')}>{message}</button>
          )}
        </div>
        <footer className="pied">
          <nav aria-label="Pages">
            {doc.pages.map((q, i) =>
              q.id === page.id ? (
                <input key={q.id + q.nom} aria-label="Nom de la page" defaultValue={q.nom} size={Math.max(8, q.nom.length)} onBlur={(e) => e.target.value !== q.nom && modifier({ ...q, nom: e.target.value || q.nom })} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
              ) : (
                <button key={q.id} type="button" onClick={() => allerPage(i)}>{q.nom}</button>
              ),
            )}

            {doc.pages.length > 1 && (
              <button type="button" aria-label="Supprimer la page" onClick={faire(async () => { if (!(await demander(`Supprimer « ${page.nom} » ?`))) return; changer({ ...doc, pages: doc.pages.filter((q) => q.id !== page.id) }); allerPage(Math.max(0, rang - 1)); })}><IconTrash size={14} /></button>
            )}
          </nav>
          <Menu
            titre="Ajouter une page"
            bouton={<IconPlus size={14} />}
            choix={[
              { nom: 'Page libre', faire: () => ajouterPage(false) },
              { nom: 'Schéma réseau', faire: () => ajouterPage(true) },
            ]}
          />
        </footer>
      </main>
      {reseau ? <FicheReseau {...reseau} /> : <Reglages formes={selectionnes()} liens={page.liens.filter((l) => selection.has(l.id))} actions={actions} />}
    </div>
  );
}
