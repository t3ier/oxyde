// L'audit en cours d'édition : ses modifications (avec ce qui en découle : constats de fin de
// support, préconisations automatiques), l'annulation, et l'enregistrement dans son fichier.
// Sorti d'App.tsx, qui ne garde que l'écran.
import { produce } from 'immer';
import { useCallback, useRef, useState } from 'react';
import { syncAutoRecos } from './actions';
import { ensureConstats } from './model';
import { cocherObsolescence, obsolescenceAccrue } from './obsolescence';
import { pluriel } from './texte';
import type { Audit, GenreMessage, RecoTemplate, Session } from './types';

type Notifier = (msg: string, kind?: GenreMessage) => void;

/**
 * `bibliotheque`, `notifier` : lus au moment de la modification (refs), pour que `update` reste stable.
 * `remplacer(a)` : un autre audit (ou aucun) ; l'annulation repart de zéro.
 */
export function useEditionAudit(bibliotheque: React.RefObject<RecoTemplate[]>, notifier: React.RefObject<Notifier>) {
  const [audit, setAudit] = useState<Audit | null>(null);
  const [dirty, setDirty] = useState(false);
  const auditRef = useRef(audit);
  // augmente à chaque modification : un enregistrement ne marque « enregistré » que s'il n'y en a pas eu d'autre entre-temps
  const revision = useRef(0);
  // dernière révision écrite dans le fichier
  const ecrite = useRef(0);
  // Annuler / rétablir : pile d'états de l'audit (les états sont immuables, donc peu coûteux à conserver)
  const undoStack = useRef<Audit[]>([]);
  const redoStack = useRef<Audit[]>([]);
  const lastEdit = useRef(0);
  const [epoch, setEpoch] = useState(0); // change à chaque annulation : les éditeurs de texte se rechargent

  const remplacer = useCallback((a: Audit | null) => {
    auditRef.current = a;
    ecrite.current = revision.current;
    undoStack.current = [];
    redoStack.current = [];
    setAudit(a);
  }, []);

  /** Modifie l'audit. La modification est appliquée immédiatement (l'appelant peut lire le résultat de `fn`). */
  const update = useCallback((fn: (draft: Audit) => void) => {
    const cur = auditRef.current;
    if (!cur) return;
    let next = produce(cur, (d) => {
      fn(d);
      ensureConstats(d.chapters); // les constats suivent le titre des chapitres
    });
    if (next === cur) return;
    // un poste ou un serveur devient obsolète (saisie) : constats « fin de support » cochés
    if (obsolescenceAccrue(cur, next)) {
      let coches: string[] = [];
      next = produce(next, (d) => void (coches = cocherObsolescence(d, bibliotheque.current)));
      // constats cochés automatiquement : à vérifier (NOT-5)
      // une ligne, chiffres d'abord, sans liste (TXT-7)
      if (coches.length) notifier.current(`${pluriel(coches.length, 'constat coché', 'constats cochés')} pour fin de support, à vérifier.`, 'alerte');
    }
    // les préconisations suivent l'état des points de contrôle
    if (next.checklist !== cur.checklist) {
      let res = { added: [] as string[], removed: [] as string[] };
      next = produce(next, (d) => void (res = syncAutoRecos(d, bibliotheque.current)));
      // une ligne, chiffres d'abord, sans liste (TXT-7) ; pluriels accordés (TXT-5) ; les préconisations
      // devenues inutiles disparaissent de l'audit : « supprimées » (TXT-10)
      const parts = [
        res.added.length ? pluriel(res.added.length, 'préconisation ajoutée', 'préconisations ajoutées') : '',
        res.removed.length ? pluriel(res.removed.length, 'préconisation supprimée', 'préconisations supprimées') : '',
      ].filter(Boolean);
      if (parts.length) notifier.current(`${parts.join(', ')} d'après les points de contrôle.`, 'alerte');
    }
    // une rafale de modifications rapprochées (frappe au clavier) forme une seule étape d'annulation
    const now = Date.now();
    if (now - lastEdit.current > 900) {
      undoStack.current.push(cur);
      if (undoStack.current.length > 100) undoStack.current.shift();
    }
    lastEdit.current = now;
    redoStack.current = [];
    auditRef.current = next;
    revision.current++;
    setAudit(next);
    setDirty(true);
  }, []);

  const travel = useCallback((from: React.RefObject<Audit[]>, to: React.RefObject<Audit[]>) => {
    const cur = auditRef.current;
    const target = from.current.pop();
    if (!cur || !target) return;
    to.current.push(cur);
    lastEdit.current = 0;
    auditRef.current = target;
    revision.current++;
    setAudit(target);
    setDirty(true);
    setEpoch((e) => e + 1);
  }, []);
  const undo = useCallback(() => travel(undoStack, redoStack), [travel]);
  const redo = useCallback(() => travel(redoStack, undoStack), [travel]);

  return { audit, auditRef, dirty, setDirty, revision, ecrite, epoch, remplacer, update, undo, redo };
}

/** Répète `ecrire` tant que `aJour` est faux ; s'arrête (faux) à la première écriture refusée. */
export async function ecrireJusquAJour(aJour: () => boolean, ecrire: () => Promise<boolean>): Promise<boolean> {
  while (!aJour()) if (!(await ecrire())) return false;
  return true;
}

/**
 * Les enregistrements passent l'un après l'autre (jamais deux écritures du même fichier en même
 * temps). Une demande faite pendant une écriture attend sa fin ; plusieurs demandes faites entre-temps
 * partagent la même passe, qui lit l'audit au moment où elle commence (donc le plus récent).
 */
export function useEnregistrement(
  sessionRef: React.RefObject<Session | null>,
  { auditRef, revision, ecrite, setDirty }: Pick<ReturnType<typeof useEditionAudit>, 'auditRef' | 'revision' | 'ecrite' | 'setDirty'>,
  notify: Notifier,
  message: (e: unknown) => string,
) {
  const [saving, setSaving] = useState(false);
  const [savedAt, setSavedAt] = useState<string | null>(null);
  /** La dernière écriture a échoué : l'état affiché le dit au lieu d'« Enregistrement… ». */
  const [echec, setEchec] = useState(false);
  const fileSave = useRef<{ fin: Promise<unknown>; attente: Promise<boolean> | null }>({ fin: Promise.resolve(), attente: null });
  const save = useCallback((): Promise<boolean> => {
    const f = fileSave.current;
    if (f.attente) return f.attente;
    const passe: Promise<boolean> = f.fin.then(async () => {
      if (f.attente === passe) f.attente = null;
      const s = sessionRef.current;
      const a = auditRef.current;
      if (!s || !a) return true;
      const rev = revision.current;
      setSaving(true);
      try {
        const res = await window.api.saveAudit(s.sessionId, a);
        setSavedAt(res.savedAt);
        setEchec(false);
        ecrite.current = rev;
        if (revision.current === rev) setDirty(false);
        return true;
      } catch (e) {
        notify(`Enregistrement impossible : ${message(e)}`, 'error');
        setEchec(true);
        return false;
      } finally {
        setSaving(false);
      }
    });
    f.attente = passe;
    f.fin = passe; // une passe ne rejette jamais
    return passe;
  }, [notify]);
  /** Écrit tout, frappe faite pendant une écriture comprise ; faux si l'écriture est refusée. */
  const saveTout = useCallback(() => ecrireJusquAJour(() => !sessionRef.current || ecrite.current === revision.current, save), [save]);
  return { save, saveTout, saving, savedAt, setSavedAt, echec };
}
