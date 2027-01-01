import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { EditorContext } from './components/editeurCtx';
import { ChapterEditor, InfoPanel } from './components/ChapterEditor';
import { CHECKLIST_ID, INFO_ID, isPseudo, TODO_ID } from './pages';
import { Accueil, NewAuditDialog, SettingsModal } from './components/Home';

/** Délai entre la dernière modification et l'enregistrement de l'audit. */
const APRES_MODIFICATION_MS = 5000;
import { ChecklistPanel } from './components/Panels';
import { Preview } from './components/Preview';
import { LibraryModal } from './components/Recos';
import { nomPdfPropose } from './emplacement';
import { useEditionAudit, useEnregistrement } from './edition';
import { PileMessages, useMessages } from './components/Messages';
import { confirmer, DialogHost, garderLeNom, Icon } from './components/ui';
import { Infobulles } from '../composants/Infobulles';
import { creerEnregistreur, type Enregistreur } from '../enregistreur';
import { GuideBar, GuideFooter, TodoPanel } from './components/Guide';
import { Garde } from './components/Garde';
import { ensureReco } from './actions';
import { createAudit, locate, normalizeAudit, normalizeTemplate } from './model';
import { auditIssues, contentHash, currentVersion, emptyChapters, ExportDialog, type ExportChoice, type Issue } from './components/Export';
import { SearchModal } from './components/Search';
import { convertirNombresAudit, setConstatDefs, setFnDefs } from './fonction';
import { buildPayload } from './renderdata';
import type { ActionMessage, Audit, Config, GenreMessage, Recent, RecoTemplate, Session } from './types';

interface Boot {
  config: Config;
  recents: Recent[];
  dataDir: string;
  version: string;
}

const message = (e: unknown) => (e instanceof Error ? e.message : String(e));
const fileName = (p: string) => p.split(/[\\/]/).pop() ?? p;

/** Dernier chapitre travaillé de chaque audit (par chemin), pour rouvrir l'audit dessus. */
const CLE_CHAPITRE = 'dernierChapitre:';
function dernierChapitre(path: string, a: Audit): string {
  try {
    const id = localStorage.getItem(CLE_CHAPITRE + path);
    if (id && (id === INFO_ID || id === CHECKLIST_ID || id === TODO_ID || locate(a.chapters, id))) return id;
  } catch {
    // stockage indisponible : la couverture
  }
  return INFO_ID;
}

/** Types de `<input>` sans frappe (rien à annuler dans le champ : Ctrl+Z annule l'étape d'audit). */
const SANS_FRAPPE = new Set(['checkbox', 'radio', 'button', 'submit', 'reset', 'image', 'file', 'range', 'color']);

/**
 * Cible d'un Ctrl+Z / Ctrl+Y qui a sa propre annulation (CMP-5) : champ de texte, zone de texte,
 * zone éditable ou texte riche (ProseMirror). Une case à cocher ou une liste n'en a pas.
 */
function champDeSaisie(cible: EventTarget | null): boolean {
  if (!(cible instanceof Element)) return false;
  if (cible.closest('textarea, [contenteditable]:not([contenteditable="false"]), .ProseMirror')) return true;
  return cible instanceof HTMLInputElement && !SANS_FRAPPE.has(cible.type);
}

/** Action d'un message : montre le fichier dans l'Explorateur. */
const montrer = (file: string): ActionMessage => ({ label: "Afficher dans l'Explorateur", run: () => void window.api.showFile(file).catch(() => {}) });

export default function App() {
  const [boot, setBoot] = useState<Boot | null>(null);
  const [fatal, setFatal] = useState('');
  const [library, setLibrary] = useState<RecoTemplate[]>([]);
  const [session, setSession] = useState<Session | null>(null);
  const [selected, setSelected] = useState<string>(INFO_ID);
  // un clic sur un chapitre (même déjà ouvert) ramène l'aperçu à son titre
  const [aller, setAller] = useState(0);
  const choisir = useCallback((id: string) => {
    setSelected(id);
    setAller((n) => n + 1);
  }, []);
  const [modal, setModal] = useState<null | 'new' | 'settings' | 'library'>(null);
  // bibliothèque du poste remplacée par celle de l'exe à ce lancement (`libraryUpdate` de `init`)
  const [majBibliotheque, setMajBibliotheque] = useState<{ version: number; backup: string } | null>(null);
  const [exporting, setExporting] = useState(false);
  const [more, setMore] = useState(false);
  const [searching, setSearching] = useState(false);
  // données du rapport impossibles à calculer (message de l'aperçu) : l'export attend la correction
  const [apercuErreur, setApercuErreur] = useState<string | null>(null);
  const editorRef = useRef<HTMLElement>(null);
  // chaque page s'ouvre en haut
  useEffect(() => {
    editorRef.current?.scrollTo(0, 0);
  }, [selected]);

  const libraryRef = useRef(library);
  libraryRef.current = library;
  const notifyRef = useRef<(msg: string, kind?: GenreMessage) => void>(() => {});
  const sessionRef = useRef(session);
  // l'audit modifié, son annulation et son enregistrement (edition.ts)
  const edition = useEditionAudit(libraryRef, notifyRef);
  const { audit, auditRef, dirty, setDirty, epoch, update, undo, redo } = edition;
  const dirtyRef = useRef(dirty);
  sessionRef.current = session;
  dirtyRef.current = dirty;

  // Messages en bas à droite de la fenêtre (components/Messages.tsx)
  const { messages: toasts, notify, fermer: closeToast } = useMessages();

  const [previewWidth, setPreviewWidth] = useState<number | null>(() => {
    try {
      const v = Number(localStorage.getItem('largeurApercu'));
      return v > 0 ? v : null;
    } catch {
      return null; // stockage indisponible : largeur par défaut
    }
  });

  notifyRef.current = notify;

  const replaceAudit = useCallback((a: Audit | null) => {
    setApercuErreur(null);
    edition.remplacer(a);
  }, [edition.remplacer]);

  // ---- Enregistrement (edition.ts) ------------------------------------------
  const { save, saveTout, saving, savedAt, setSavedAt, echec } = useEnregistrement(sessionRef, edition, notify, message);

  // ---- Bibliothèque ---------------------------------------------------------
  // écrite 400 ms après la dernière modification ; une écriture en attente est faite tout de suite
  // avant de quitter l'audit ou l'application (viderBibliotheque)
  // même enregistreur que le schéma et les projets du Hub : écritures l'une après l'autre, écriture
  // refusée réessayée à la modification suivante et avant de quitter
  const avertir = useRef(notify);
  avertir.current = notify;
  const biblioEnEchec = useRef(false);
  const bibliotheque = useRef<Enregistreur<RecoTemplate[]>>(null as never);
  bibliotheque.current ??= creerEnregistreur<RecoTemplate[]>(
    (list) => window.api.saveLibrary(list),
    400,
    (suivi) => {
      biblioEnEchec.current = typeof suivi === 'object';
      if (typeof suivi === 'object') avertir.current(`Bibliothèque non enregistrée : ${suivi.erreur}`, 'error');
    },
  );
  const viderBibliotheque = useCallback(() => bibliotheque.current.vider(), []);
  const saveLibrary = useCallback((list: RecoTemplate[]) => {
    setLibrary(list);
    bibliotheque.current.noter(list);
  }, []);

  // ---- Ouverture ------------------------------------------------------------
  /** Un audit s'ouvre (ouverture, conversion, création) : sa session, lui-même, rien à enregistrer. */
  const ouvrirSession = useCallback(
    (s: Session, a: Audit, { savedAt, page }: { savedAt: string | null; page?: string }) => {
      setSession(s);
      // lue avant le prochain rendu quand plusieurs fichiers s'ouvrent à la suite
      sessionRef.current = s;
      replaceAudit(a);
      setDirty(false);
      setSavedAt(savedAt);
      if (page) setSelected(page);
      setModal((m) => (m === 'new' ? null : m));
    },
    [replaceAudit],
  );
  const openFile = useCallback(
    async (file?: string) => {
      if (sessionRef.current) {
        notify("Un document est déjà ouvert : revenez à l'accueil pour en ouvrir un autre.", 'error');
        return;
      }
      try {
        const res = await window.api.openAudit(file ?? null);
        if (!res) return;
        if (sessionRef.current) {
          // un autre document s'est ouvert pendant que la boîte « Ouvrir » attendait
          await window.api.closeAudit(res.sessionId).catch(() => {});
          notify("Un document est déjà ouvert : revenez à l'accueil pour en ouvrir un autre.", 'error');
          return;
        }
        const a = normalizeAudit(res.audit);
        // « nombre » de Serveur physique, Switch et Impression converti en exemplaires (fonction.ts)
        convertirNombresAudit(a);
        ouvrirSession({ sessionId: res.sessionId, path: res.path }, a, { savedAt: null });
        setSelected(dernierChapitre(res.path, a));
      } catch (e) {
        notify(`Ouverture impossible : ${message(e)}`, 'error');
      }
    },
    [notify, replaceAudit],
  );

  // ouvertures demandées à l'application, l'une après l'autre : deux fichiers ouverts ensemble dans
  // l'Explorateur ne se croisent pas, et rien ne s'ouvre avant la fin de `init`
  const ouvertures = useRef<Promise<unknown>>(Promise.resolve());
  useEffect(() => {
    ouvertures.current = window.api
      .init()
      .then((b) => {
        setBoot({ config: b.config, recents: b.recents, dataDir: b.dataDir, version: b.version });
        setLibrary(b.library.map(normalizeTemplate));
        setFnDefs(b.fonctionnement);
        setConstatDefs(b.constats);
        // avis durable (jusqu'à sa fermeture) : l'ancienne bibliothèque reste récupérable
        if (b.libraryUpdate) setMajBibliotheque(b.libraryUpdate);
        if (b.startupFile) return openFile(b.startupFile);
      })
      .catch((e) => setFatal(message(e)));
  }, [openFile, notify]);

  // Accueil : petite fenêtre. Éditeur : fenêtre agrandie.
  const inEditor = !!session;
  const firstMode = useRef(true);
  useEffect(() => {
    if (firstMode.current && !inEditor) {
      firstMode.current = false;
      return; // la fenêtre démarre déjà à la taille de l'accueil
    }
    firstMode.current = false;
    void window.api.setWindowMode(inEditor ? 'editor' : 'home');
  }, [inEditor]);

  // Dernier chapitre travaillé : retenu par audit
  const chemin = session?.path ?? null;
  useEffect(() => {
    if (!chemin || !auditRef.current) return;
    try {
      localStorage.setItem(CLE_CHAPITRE + chemin, selected);
    } catch {
      // stockage indisponible : rien à retenir
    }
  }, [selected, chemin]);

  // Enregistrement dès qu'une modification est faite, 5 s après la
  // dernière (une frappe n'écrit pas à chaque lettre)
  const saveRef = useRef(save);
  saveRef.current = save;
  const idSession = session?.sessionId;
  useEffect(() => {
    if (idSession === undefined || !dirtyRef.current) return;
    const t = setTimeout(() => void saveRef.current(), APRES_MODIFICATION_MS);
    return () => clearTimeout(t);
  }, [audit, dirty, idSession]);

  // Raccourcis qui dépendent de l'état courant (posés plus bas, à chaque rendu)
  const raccourcis = useRef({ exportPdf: () => {}, rechercher: () => {} });

  // Ctrl+S, Ctrl+Z / Ctrl+Y, Ctrl+F (recherche), Ctrl+P (export) ; rien à l'accueil
  useEffect(() => {
    const h = (e: KeyboardEvent) => {
      const key = e.key.toLowerCase();
      const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
      if (ctrl && key === 's') {
        e.preventDefault();
        void save().then((ok) => ok && sessionRef.current && notify('Document enregistré.'));
        return;
      }
      if (!sessionRef.current) return;
      if (ctrl && !e.shiftKey && key === 'f') {
        e.preventDefault();
        raccourcis.current.rechercher();
        return;
      }
      if (ctrl && !e.shiftKey && key === 'p') {
        e.preventDefault();
        raccourcis.current.exportPdf();
        return;
      }
      // Ctrl+Z / Ctrl+Y (CMP-5) : dans un champ de saisie ou une zone de texte riche, seule la frappe
      // du champ est annulée (annulation native du champ ou de l'éditeur de texte) ; hors champ, c'est
      // la dernière étape de l'audit qui est annulée
      if ((e.ctrlKey || e.metaKey) && (key === 'z' || key === 'y')) {
        if (champDeSaisie(e.target)) return;
        e.preventDefault();
        if (key === 'y' || e.shiftKey) redo();
        else undo();
      }
    };
    window.addEventListener('keydown', h);
    return () => window.removeEventListener('keydown', h);
  }, [save, notify, undo, redo]);

  // Menu « … » : fermé par Échap et par un clic hors de lui (dans le Hub, le menu est `.menu-du-hub`,
  // hors de `.barre-plus` : sans lui dans le test, l'appui sur un de ses choix le démontait avant le clic)
  useEffect(() => {
    if (!more) return;
    const down = (e: MouseEvent) => {
      if (!(e.target instanceof Element && e.target.closest('.barre-plus, .menu-du-hub, #audit-plus'))) setMore(false);
    };
    const key = (e: KeyboardEvent) => e.key === 'Escape' && setMore(false);
    // défilement de la page ou redimensionnement de la fenêtre : le menu se ferme aussi (MEN-3)
    const fermer = (e: Event) => {
      if (!(e.target instanceof Element && e.target.closest('.barre-plus, .menu-du-hub, #audit-plus'))) setMore(false);
    };
    window.addEventListener('mousedown', down);
    window.addEventListener('keydown', key);
    window.addEventListener('resize', fermer);
    window.addEventListener('scroll', fermer, true);
    return () => {
      window.removeEventListener('mousedown', down);
      window.removeEventListener('keydown', key);
      window.removeEventListener('resize', fermer);
      window.removeEventListener('scroll', fermer, true);
    };
  }, [more]);

  /** Écrit tout ce qui attend ; si l'écriture est refusée, demande s'il faut y renoncer. Faux : on reste. */
  const toutEcrireOuRenoncer = useCallback(
    async (quitter: boolean) => {
      await viderBibliotheque();
      const ecrit = await saveTout();
      if (ecrit && !biblioEnEchec.current) return true;
      return confirmer({
        title: quitter ? 'Quitter sans enregistrer ?' : 'Fermer sans enregistrer ?',
        message: "L'enregistrement a échoué : les dernières modifications seront définitivement perdues.",
        confirmLabel: quitter ? 'Quitter sans enregistrer' : 'Fermer sans enregistrer',
        cancelLabel: quitter ? "Rester dans l'application" : 'Garder le document ouvert',
        danger: true,
      });
    },
    [saveTout, viderBibliotheque],
  );

  // Fermeture de la fenêtre : on enregistre d'abord
  useEffect(
    () =>
      window.api.onRequestClose(async () => {
        if (await toutEcrireOuRenoncer(true)) window.api.closeNow();
      }),
    [toutEcrireOuRenoncer],
  );

  // ligne du haut de la fenêtre (index.html), où vont les outils du document ouvert
  const outils = useMemo(() => document.getElementById('outils-page'), []);

  /** Revient à l'accueil, ce qui attend écrit d'abord. Faux : le document reste ouvert. */
  const fermerDocument = async (): Promise<boolean> => {
    const ouverte = sessionRef.current;
    if (!ouverte) return true;
    if (!(await toutEcrireOuRenoncer(false))) return false;
    await window.api.closeAudit(ouverte.sessionId).catch(() => {});
    setSession(null);
    replaceAudit(null);
    setDirty(false);
    setSelected(INFO_ID);
    sessionRef.current = null;
    return true;
  };

  // un fichier ouvert depuis l'Explorateur : le document en cours est d'abord enregistré et fermé
  const ouvrirAilleurs = useRef<(f: string) => void>(() => {});
  ouvrirAilleurs.current = (f) =>
    void (ouvertures.current = ouvertures.current.then(async () => {
      if (await fermerDocument()) await openFile(f);
    }));
  useEffect(() => window.api.onOpenFile((f) => ouvrirAilleurs.current(f)), []);

  // ---- Actions --------------------------------------------------------------

  // boîte avant l'export : ses points sont recalculés à chaque modification (voir le rendu)
  const [exportAsk, setExportAsk] = useState<{ changed: boolean } | null>(null);

  /** Export : contrôle du rapport (jamais bloquant) et proposition de nouvelle version, puis génération. */
  const exportPdf = () => {
    if (!session || !audit || exporting) return;
    if (apercuErreur) {
      notify("Export impossible tant que l'aperçu ne peut pas être calculé : corrigez d'abord ce qu'il signale.", 'alerte');
      return;
    }
    const issues = auditIssues(audit, INFO_ID);
    const dc = audit.docControl;
    const changed = !!dc.exportedHash && dc.exportedHash !== contentHash(audit) && !!currentVersion(audit);
    if (issues.length || changed) setExportAsk({ changed });
    else void runExport({ version: null });
  };

  const runExport = async (choice: ExportChoice) => {
    if (!session || !boot) return;
    setExportAsk(null);
    // export annulé ou raté : la ligne de version et l'empreinte reviennent comme avant
    const avant = auditRef.current && structuredClone(auditRef.current.docControl);
    const revenir = () => avant && update((d) => void (d.docControl = avant));
    if (choice.version) {
      const v = choice.version;
      update((d) => void d.docControl.history.push([v.actor, v.version, new Date().toLocaleDateString('fr-FR'), v.subject]));
    }
    update((d) => void (d.docControl.exportedHash = contentHash(d)));
    const current = auditRef.current;
    if (!current) return;
    setExporting(true);
    try {
      // le PDF proposé porte le nom du .audit choisi à la création (dans son dossier)
      const file = await window.api.exportPdf(session.sessionId, buildPayload(current, boot.config), nomPdfPropose(session.path, current.meta));
      if (file) notify(`PDF exporté : ${fileName(file)}`, 'succes', montrer(file));
      else revenir();
    } catch (e) {
      revenir();
      notify(`Export impossible : ${message(e)}`, 'error');
    } finally {
      setExporting(false);
    }
  };

  const saveAs = async () => {
    if (!session || !audit) return;
    try {
      const res = await window.api.saveAuditAs(session.sessionId, audit);
      if (!res) return;
      // c'est une copie ; l'audit ouvert reste celui du dossier du client (ni son
      // chemin ni son état « à enregistrer » ne changent)
      notify(`Copie enregistrée : ${fileName(res.path)}`, 'succes', montrer(res.path));
    } catch (e) {
      notify(`Enregistrement impossible : ${message(e)}`, 'error');
    }
  };

  /** Masque du rapport les chapitres vides (ils restent dans la barre, en grisé). */
  const hideEmpty = () => {
    if (!audit) return;
    const ids = new Set(emptyChapters(audit).map((f) => f.chapter.id));
    update((d) => {
      const walk = (cs: Audit['chapters']) => cs.forEach((c) => { if (ids.has(c.id)) c.enabled = false; walk(c.children); });
      walk(d.chapters);
    });
  };
  /** Ajoute la préconisation d'un constat coché (contrôle avant export). */
  const addReco = (it: Issue) => it.reco && update((d) => void ensureReco(d, it.reco!.ref, library, '', it.reco!.domain));

  raccourcis.current = {
    exportPdf,
    rechercher: () => {
      if (auditRef.current) setSearching(true);
    },
  };

  const ctx = useMemo(
    () => (session && audit ? { sessionId: session.sessionId, audit, update, notify, library } : null),
    [session, audit, update, notify, library],
  );

  // ---- Rendu ----------------------------------------------------------------
  if (fatal) return <div className="uc-racine fatal">Démarrage impossible : {fatal}</div>;
  if (!boot) return <div className="uc-racine fatal">Chargement…</div>;

  const sharedModals = (
    <>
      {modal === 'settings' && (
        <Garde flottante cle="reglages">
          <SettingsModal
            config={boot.config}
            dataDir={boot.dataDir}
            onClose={() => setModal(null)}
            onSave={(c) =>
              window.api
                .saveConfig(c)
                .then((saved) => setBoot((b) => (b ? { ...b, config: saved } : b)))
                .catch((e) => notify(message(e), 'error'))
            }
          />
        </Garde>
      )}
      {modal === 'library' && (
        <Garde flottante cle="bibliotheque">
          <LibraryModal library={library} saveLibrary={saveLibrary} notify={notify} onClose={() => setModal(null)} />
        </Garde>
      )}
    </>
  );

  if (!session || !audit || !ctx) {
    return (
      <div className="uc-racine racine">
        <Accueil onNouveau={() => setModal('new')} onOuvrir={() => void openFile()} onReglages={() => setModal('settings')} onErreur={(m) => notify(m, 'error')} />
        <PileMessages messages={toasts} fermer={closeToast}>
          {majBibliotheque && (
          <div className="avis-bibliotheque uc-alerte uc-alerte--alerte" role="status">
            <Icon name="book" />
            <div className="uc-alerte__contenu">
              <p className="uc-alerte__titre">Bibliothèque de préconisations mise à jour (version {majBibliotheque.version})</p>
              <p className="uc-alerte__texte">L'ancienne bibliothèque est gardée en copie de secours dans le dossier des données.</p>
              <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit avis-bibliotheque__action" onClick={() => void window.api.openDataDir()}>
                <Icon name="folder" /> Ouvrir le dossier des données
              </button>
            </div>
            <button type="button" className="uc-btn uc-btn--discret uc-btn--petit uc-btn--icone" aria-label="Fermer" data-bulle="Fermer" onClick={() => setMajBibliotheque(null)}>
              <Icon name="close" />
            </button>
          </div>
          )}
        </PileMessages>
        {modal === 'new' && (
          <NewAuditDialog
            config={boot.config}
            onCancel={() => setModal(null)}
            onCreate={async (input) => {
              try {
                const a = createAudit(boot.config, input);
                const s = await window.api.newAudit(a);
                if (!s) return; // « Enregistrer sous » annulé : la boîte reste ouverte avec sa saisie
                // un fichier ouvert depuis l'Explorateur pendant que la boîte attendait
                if (!(await fermerDocument())) return void window.api.closeAudit(s.sessionId).catch(() => {});
                ouvrirSession(s, a, { savedAt: new Date().toISOString(), page: INFO_ID });
              } catch (e) {
                notify(`Création impossible : ${message(e)}`, 'error');
              }
            }}
          />
        )}
        {sharedModals}
        <DialogHost />
        <Infobulles surCible={garderLeNom} />
      </div>
    );
  }

  const heure = savedAt ? new Date(savedAt).toLocaleTimeString('fr-FR', { hour: '2-digit', minute: '2-digit' }) : '';
  // l'état réel : l'enregistrement est automatique (5 s après la dernière modification), une modification en attente s'enregistre déjà ; un échec se dit
  const status = saving ? 'Enregistrement…' : dirty && echec ? 'Non enregistré' : dirty ? 'Enregistrement…' : savedAt ? `Enregistré à ${heure}` : 'Enregistré';
  // Export (BTN-9) : un bouton de barre n'a pas de place pour une raison écrite dessous. Il reste donc
  // actif quand l'aperçu ne peut pas être calculé (un clic écrit la raison en message, voir exportPdf) ;
  // pendant l'export, son libellé visible dit « Export en cours… ».
  const exportOff = exporting;
  const exportLabel = exporting ? 'Export en cours…' : 'Exporter en PDF';
  const pageCle = `${selected}-${epoch}`;

  const actionsDuMenu = [
    { icon: 'book', label: 'Modèles de préconisations', run: () => setModal('library'), off: false, title: '' },
    { icon: 'search', label: "Rechercher dans le document", run: () => setSearching(true), off: false, title: "Rechercher dans le document (Ctrl+F)" },
    { icon: 'settings', label: 'Réglages', run: () => setModal('settings'), off: false, title: '' },
  ].sort((a, b) => a.label.localeCompare(b.label, 'fr'));
  const actions = [
    { icon: 'copy', label: 'Enregistrer une copie sous…', run: () => void saveAs(), off: false, title: '' },
    { icon: 'close', label: 'Fermer le document', run: () => void fermerDocument(), off: false, title: '' },
    ...actionsDuMenu,
  ];
  /** Après un clic sur la ligne du haut, le clavier revient au document : Ctrl+S, Ctrl+Z, Ctrl+Y et Ctrl+P y sont écoutés. */
  const auCadre = (action: () => void) => () => {
    action();
    window.focus();
  };
  return (
    <EditorContext value={ctx}>
      <div className="uc-racine racine app">
        {outils &&
          createPortal(
            <>
              <span className="uc-note" role="status" id="audit-etat">
                {status}
              </span>
              <button type="button" className="uc-btn uc-btn--petit" id="audit-exporter" onClick={auCadre(exportPdf)} disabled={exportOff} aria-busy={exporting || undefined} data-bulle="Ctrl+P">
                <Icon name="pdf" /> {exportLabel}
              </button>
              <button type="button" className="uc-btn uc-btn--petit uc-btn--icone" id="audit-plus" onClick={auCadre(() => setMore((v) => !v))} aria-expanded={more} aria-haspopup="true" data-bulle="Plus d'actions" aria-label="Plus d'actions">
                <Icon name="dots-vertical" />
              </button>
            </>,
            outils,
          )}
        {more && (
          <div className="menu menu--flottant menu-du-hub">
            {actions.map((it) => (
              <button key={it.label} type="button" disabled={it.off} data-bulle={it.title || undefined} onClick={() => (setMore(false), it.run())}>
                <Icon name={it.icon} /> {it.label}
              </button>
            ))}
          </div>
        )}

        <Garde cle={pageCle}>
          <GuideBar selected={selected} onSelect={choisir} />
        </Garde>

        <div
          className="workspace"
          // largeur de l'aperçu choisie au séparateur : posée par le DOM (COD-2) ; sinon celle de styles.css
          ref={(el) => void el?.style.setProperty('grid-template-columns', previewWidth ? `minmax(480px, 1fr) 6px ${previewWidth}px` : '')}
        >
          <main className="editor editor--pied" ref={editorRef}>
            <Garde cle={pageCle}>
              {selected === INFO_ID ? (
                <InfoPanel key={`info-${epoch}`} config={boot.config} />
              ) : selected === TODO_ID ? (
                <TodoPanel onGo={choisir} onHideEmpty={hideEmpty} />
              ) : selected === CHECKLIST_ID ? (
                <ChecklistPanel key={`controle-${epoch}`} />
              ) : (
                <ChapterEditor key={`${selected}-${epoch}`} chapterId={selected} library={library} saveLibrary={saveLibrary} />
              )}
            </Garde>
            <Garde cle={pageCle}>
              <GuideFooter selected={selected} onSelect={choisir} onExport={exportPdf} />
            </Garde>
          </main>
          <div
            className="separateur"
            role="separator"
            aria-orientation="vertical"
            aria-label="Redimensionner l'aperçu"
            data-bulle="Glisser pour redimensionner l'aperçu (double-clic : taille par défaut)"
            onDoubleClick={() => {
              setPreviewWidth(null);
              try {
                localStorage.removeItem('largeurApercu');
              } catch {
                // stockage indisponible : rien à oublier
              }
            }}
            onPointerDown={(e) => {
              e.currentTarget.setPointerCapture(e.pointerId);
              e.preventDefault();
            }}
            onPointerMove={(e) => {
              if (!e.currentTarget.hasPointerCapture(e.pointerId)) return;
              const w = Math.round(Math.min(window.innerWidth - 480, Math.max(320, window.innerWidth - e.clientX)));
              setPreviewWidth(w);
            }}
            onPointerUp={(e) => {
              e.currentTarget.releasePointerCapture(e.pointerId);
              try {
                if (previewWidth) localStorage.setItem('largeurApercu', String(previewWidth));
              } catch {
                // stockage indisponible : la largeur vaut pour cette séance
              }
            }}
          />
          <Garde cle={session.sessionId}>
            <Preview
              sessionId={session.sessionId}
              audit={audit}
              config={boot.config}
              construire={buildPayload}
              focusChapter={isPseudo(selected) ? null : selected}
              aller={aller}
              onPick={setSelected}
              onCalcError={setApercuErreur}
            />
          </Garde>
        </div>

        {searching && (
          <Garde flottante cle="recherche">
            <SearchModal onGo={choisir} onClose={() => setSearching(false)} />
          </Garde>
        )}
        {sharedModals}
        {exportAsk && (
          <Garde flottante cle="export">
            <ExportDialog
              audit={audit}
              issues={auditIssues(audit, INFO_ID)}
              changed={exportAsk.changed}
              onCancel={() => setExportAsk(null)}
              onExport={(choice) => void runExport(choice)}
              onGo={(target) => {
                setExportAsk(null);
                setSelected(target);
              }}
              onHideEmpty={hideEmpty}
              onAddReco={addReco}
            />
          </Garde>
        )}
        <PileMessages messages={toasts} fermer={closeToast} />
        <DialogHost />
        <Infobulles surCible={garderLeNom} />
      </div>
    </EditorContext>
  );
}
