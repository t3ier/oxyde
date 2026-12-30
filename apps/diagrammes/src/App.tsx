import { useCallback, useEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';

import { creerEnregistreur } from '../../documents/src/enregistreur';
import { nouvelleForme } from './formes';
import { hote, type Fichier } from './hote';
import { importerSchema } from './importer';
import { aimanter, aligner, annuler, avecGroupes, cadre, copier, deplacer, empiler, historique, noter, nouvelId, pageVide, relire, retablir, supprimer, vide, type Diagramme, type Forme, type Lien, type Page, type Point } from './modele';
import { Palette, Reglages, type Actions } from './panneaux';
import { POLICE, etendue, svgPage, type Mesure } from './rendu';
import { Toile, type Vue } from './Toile';

const contexte = document.createElement('canvas').getContext('2d')!;
const mesure: Mesure = (t, corps) => {
  contexte.font = `${corps}px "${POLICE}"`;
  return contexte.measureText(t).width;
};

const nomFichier = (chemin: string) => chemin.split(/[\\/]/).pop()!.replace(/\.[^.]+$/, '');
const VUE: Vue = { x: 40, y: 40, z: 1 };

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
  const initial = useRef<Diagramme>(doc);
  useEffect(() => {
    if (doc !== initial.current) enregistreur.noter({ chemin: cheminRef.current, texte: JSON.stringify(doc) });
  }, [doc, enregistreur]);

  const charger = useCallback((d: Diagramme, c: string | null) => {
    initial.current = d;
    cheminRef.current = c;
    setHist(historique(d));
    setChemin(c);
    setRang(0);
    setSelection(new Set());
    setEtat('');
    const e = etendue(d.pages[0]);
    setVue(d.pages[0].formes.length ? { z: 1, x: 40 - e.x, y: 40 - e.y } : VUE);
  }, []);

  /** Avant de remplacer le diagramme : tout écrire, et demander pour un diagramme jamais enregistré. */
  const quitter = async () => {
    await enregistreur.vider();
    if (echec.current && !(await demander(`Les dernières modifications n'ont pas pu être enregistrées (${echec.current}). Les abandonner ?`))) return false;
    const perdu = !cheminRef.current && hist.present.pages.some((q) => q.formes.length);
    if (perdu && !(await demander("Le diagramme en cours n'est pas enregistré dans un fichier. L'abandonner ?"))) return false;
    enregistreur.abandonner();
    echec.current = '';
    // seul le brouillon du diagramme abandonné s'efface
    if (!cheminRef.current) await hote.brouillon(null);
    return true;
  };
  const ouvrirFichier = async (f: Fichier) => {
    try {
      const d = relire(f.texte);
      if (await quitter()) charger(d, f.chemin);
    } catch (e) {
      dire(e);
    }
  };
  const fermer = async () => {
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
          charger(relire(d.ouvert.texte), d.ouvert.chemin);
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
  const modifier = (q: Page) => setHist((h) => noter(h, { ...h.present, pages: h.present.pages.map((x) => (x.id === q.id ? q : x)) }));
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
    await enregistreur.vider();
    await hote.enregistrer(c, JSON.stringify(doc));
    enregistreur.abandonner();
    echec.current = '';
    if (!cheminRef.current) await hote.brouillon(null);
    cheminRef.current = c;
    setChemin(c);
    setEtat('Enregistré');
  };
  const ouvrir = async () => {
    const f = await hote.choisirOuverture(false);
    if (f) await ouvrirFichier(f);
  };
  const nouveau = async () => {
    if (!(await quitter())) return;
    const repris = attente.current;
    attente.current = null;
    charger(repris ?? vide(), null);
    if (repris) setMessage('Brouillon repris : ce diagramme n’avait pas été enregistré.');
  };
  const importer = async () => {
    const f = await hote.choisirOuverture(true);
    if (!f) return;
    const q = importerSchema(f.texte, 'Schéma réseau');
    const seule = doc.pages.length === 1 && !page.formes.length;
    changer({ ...doc, pages: seule ? [q] : [...doc.pages, q] });
    setRang(seule ? 0 : doc.pages.length);
  };
  const exporter = async (format: 'png' | 'svg' | 'pdf') => {
    const base = chemin ? nomFichier(chemin) : 'Diagramme';
    const c = await hote.choisirDestination(format === 'pdf' || doc.pages.length === 1 ? base : `${base} - ${page.nom}`, format);
    if (!c) return;
    if (format === 'pdf') await hote.exporterPdf(c, doc.pages.map((q) => svgPage(q, mesure)));
    else {
      const s = svgPage(page, mesure);
      await hote.exporter(c, format === 'svg' ? new TextEncoder().encode(s.svg) : await enPng(s.svg, s.l, s.h));
    }
    setMessage(`Exporté : ${c}`);
  };
  const faire = (f: () => Promise<unknown>) => () => void f().catch(dire);

  // ---- clavier
  const clavier = useRef<(e: KeyboardEvent) => void>(() => {});
  clavier.current = (e) => {
    if ((e.target as HTMLElement).matches('input, textarea, select')) return;
    const k = e.key.toLowerCase();
    const ctrl = e.ctrlKey;
    const fleches: Record<string, [number, number]> = { arrowleft: [-1, 0], arrowright: [1, 0], arrowup: [0, -1], arrowdown: [0, 1] };
    if (ctrl && k === 'z') setHist(e.shiftKey ? retablir : annuler);
    else if (ctrl && k === 'y') setHist(retablir);
    else if (ctrl && k === 'o') faire(ouvrir)();
    else if (ctrl && k === 'n') faire(nouveau)();
    else if (ctrl && k === 's') faire(chemin ? () => enregistreur.vider() : enregistrerSous)();
    else if (ctrl && k === 'a') setSelection(new Set([...page.formes, ...page.liens].map((x) => x.id)));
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
    else if (fleches[k] && selection.size) modifier(deplacer(page, avecGroupes(page, selection), fleches[k][0] * (e.shiftKey ? 8 : 1), fleches[k][1] * (e.shiftKey ? 8 : 1)));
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
    const c = cadre(page.formes);
    if (!el || !c) return setVue(VUE);
    const z = Math.min(1, (el.clientWidth - 64) / c.l, (el.clientHeight - 64) / c.h);
    setVue({ z, x: (el.clientWidth - c.l * z) / 2 - c.x * z, y: (el.clientHeight - c.h * z) / 2 - c.y * z });
  };
  const allerPage = (i: number) => {
    setRang(i);
    setSelection(new Set());
    setEdition(null);
  };

  const outils = document.getElementById('outils-page');
  return (
    <div className="editeur">
      {outils &&
        createPortal(
          <>
            <span className="etat">{[chemin ? nomFichier(chemin) : 'Sans titre', etat].filter(Boolean).join(' · ')}</span>
            <button type="button" className="btn" onClick={faire(nouveau)}>Nouveau</button>
            <button type="button" className="btn" onClick={faire(ouvrir)}>Ouvrir</button>
            {recents.length > 0 && (
              <select aria-label="Fichiers récents" value="" onChange={(e) => faire(async () => ouvrirFichier(await hote.lire(e.target.value)))()}>
                <option value="" disabled>Récents</option>
                {recents.map((c) => (
                  <option key={c} value={c}>{nomFichier(c)}</option>
                ))}
              </select>
            )}
            <button type="button" className="btn" onClick={faire(enregistrerSous)}>Enregistrer sous…</button>
            <button type="button" className="btn" onClick={faire(importer)}>Importer un schéma</button>
            <select aria-label="Exporter" value="" onChange={(e) => faire(() => exporter(e.target.value as 'png'))()}>
              <option value="" disabled>Exporter…</option>
              <option value="pdf">PDF (toutes les pages)</option>
              <option value="png">Image PNG (page)</option>
              <option value="svg">Image SVG (page)</option>
            </select>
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
      <Palette ajouter={(t) => ajouter(t)} />
      <main>
        <Toile page={page} selection={selection} selectionner={setSelection} modifier={modifier} vue={vue} regler={setVue} mesure={mesure} deposer={ajouter} edition={edition} editer={setEdition} />
        <footer className="pied">
          <nav aria-label="Pages">
            {doc.pages.map((q, i) =>
              q.id === page.id ? (
                <input key={q.id} aria-label="Nom de la page" defaultValue={q.nom} onBlur={(e) => e.target.value !== q.nom && modifier({ ...q, nom: e.target.value || q.nom })} onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()} />
              ) : (
                <button key={q.id} type="button" className="btn" onClick={() => allerPage(i)}>{q.nom}</button>
              ),
            )}
            <button type="button" className="btn" aria-label="Ajouter une page" onClick={() => { changer({ ...doc, pages: [...doc.pages, pageVide(`Page ${doc.pages.length + 1}`)] }); allerPage(doc.pages.length); }}>+</button>
            {doc.pages.length > 1 && (
              <button type="button" className="btn" onClick={faire(async () => { if (!(await demander(`Supprimer « ${page.nom} » ?`))) return; changer({ ...doc, pages: doc.pages.filter((q) => q.id !== page.id) }); allerPage(Math.max(0, rang - 1)); })}>Supprimer la page</button>
            )}
          </nav>
          <span className="message" role="status">{message}</span>
          <button type="button" className="btn" disabled={!hist.avant.length} onClick={() => setHist(annuler)}>Annuler</button>
          <button type="button" className="btn" disabled={!hist.apres.length} onClick={() => setHist(retablir)}>Rétablir</button>
          <button type="button" className="btn" onClick={ajuster}>Tout voir</button>
          <button type="button" className="btn" onClick={() => setVue({ ...vue, z: 1 })}>{Math.round(vue.z * 100)} %</button>
        </footer>
      </main>
      <Reglages formes={selectionnes()} liens={page.liens.filter((l) => selection.has(l.id))} actions={actions} />
    </div>
  );
}
