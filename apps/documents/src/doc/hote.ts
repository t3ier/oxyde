// Façade de l'hôte : installe `window.api` (les méthodes de `Api`, types.ts). Hors de l'hôte (page
// ouverte dans un navigateur) `window.api` n'existe pas. Importé en tout premier par main.tsx.
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';

import type { Api } from './types';

/** Vrai dans le logiciel : l'hôte Tauri pose cet objet avant tout script de la page. */
export const sousTauri = typeof window !== 'undefined' && '__TAURI_INTERNALS__' in window;

/** Adresse d'une image servie par l'hôte : `charte/<fichier>` ou `session/<id>/images/<fichier>`. */
export function urlMedia(chemin: string): string {
  return `http://docmedia.localhost/${chemin}`;
}

/** Texte d'un rejet de commande. */
const texteErreur = (e: unknown): string => (typeof e === 'string' ? e : e instanceof Error ? e.message : JSON.stringify(e));

/** Moitiés de paire UTF-16 isolées (texte collé abîmé) : JSON.parse les accepte, l'hôte non. */
const DEMI_PAIRE = /[\uD800-\uDBFF](?![\uDC00-\uDFFF])|(?<![\uD800-\uDBFF])[\uDC00-\uDFFF]/g;

/** Copie où chaque moitié de paire isolée devient U+FFFD. */
function sansDemiPaire(valeur: unknown): unknown {
  if (typeof valeur === 'string') return valeur.replace(DEMI_PAIRE, '\uFFFD');
  if (Array.isArray(valeur)) return valeur.map(sansDemiPaire);
  if (valeur && typeof valeur === 'object') return Object.fromEntries(Object.entries(valeur).map(([cle, v]) => [sansDemiPaire(cle) as string, sansDemiPaire(v)]));
  return valeur;
}

/** Appel d'une commande : tout rejet devient un `Error` dont le message s'affiche tel quel. */
async function appel<T>(commande: string, args?: Record<string, unknown>): Promise<T> {
  try {
    return await invoke<T>(commande, args);
  } catch (e) {
    const message = texteErreur(e);
    // l'hôte refuse tout l'envoi pour une seule moitié de paire : on le refait sans elles
    if (args && /surrogate|hex escape/i.test(message)) return invoke<T>(commande, sansDemiPaire(args) as Record<string, unknown>);
    throw new Error(message);
  }
}

function installer(): void {
  const api: Api = {
    init: () => appel('init'),
    saveConfig: (cfg) => appel('config_save', { cfg }),
    saveLibrary: (list) => appel('library_save', { list }),
    exportLibrary: () => appel('library_export'),
    pickLibrary: () => appel('library_pick'),
    replaceLibrary: (list) => appel('library_replace', { list }),
    newAudit: (audit) => appel('audit_new', { audit }),
    openAudit: (file) => appel('audit_open', { file: file ?? null }),
    saveAudit: (sessionId, audit) => appel('audit_save', { sessionId, audit }),
    saveAuditAs: (sessionId, audit) => appel('audit_save_as', { sessionId, audit }),
    closeAudit: (sessionId) => appel('audit_close', { sessionId }),
    // l'image part en corps brut de la requête : en JSON, chaque octet deviendrait un nombre
    saveImage: async (sessionId, ext, data) => {
      try {
        return await invoke<string>('image_save', new Uint8Array(data), { headers: { 'x-session': sessionId, 'x-ext': ext } });
      } catch (e) {
        throw new Error(texteErreur(e));
      }
    },
    renderPreview: (sessionId, payload, known, wanted) => appel('render_preview', wanted ? { sessionId, payload, known, wanted } : { sessionId, payload, known }),
    exportPdf: (sessionId, payload, name) => appel('render_pdf', { sessionId, payload, name }),
    importerModele: () => appel('modele_importer'),
    openDataDir: () => appel('open_data_dir'),
    showFile: (file) => appel('show_file', { file }),
    onRequestClose: (cb) => {
      const arret = listen('fenetre-fermeture', () => {
        void invoke('fermeture_recue');
        cb();
      });
      return () => void arret.then((f) => f());
    },
    closeNow: () => void invoke('fenetre_fermer'),
    setWindowMode: async () => {},
    onOpenFile: (cb) => {
      const arret = listen<string>('ouvrir-fichier', (e) => cb(e.payload));
      return () => void arret.then((f) => f());
    },
  };
  window.api = api;

  // menu du moteur supprimé partout, sauf dans les champs de saisie (correcteur, copier / coller)
  const SAISIE = 'input, textarea, [contenteditable=""], [contenteditable="true"]';
  window.addEventListener('contextmenu', (e) => {
    if (!(e.target instanceof Element && e.target.closest(SAISIE))) e.preventDefault();
  }, true);
  // pas de rechargement au clavier : il perdrait la session ouverte
  window.addEventListener('keydown', (e) => {
    if (e.key === 'F5' || ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'r')) e.preventDefault();
  }, true);
  // autres raccourcis du moteur : recherche, impression, téléchargements, code source, navigation au
  // curseur, outils de développement. Annulés en fin de parcours : l'éditeur de texte ignore un
  // événement déjà annulé, et Ctrl+U y souligne. Alt exclu : AltGr vaut Ctrl+Alt.
  window.addEventListener('keydown', (e) => {
    const touche = e.key.toLowerCase();
    const ctrl = (e.ctrlKey || e.metaKey) && !e.altKey;
    if (['f3', 'f7', 'f12'].includes(touche) || (ctrl && !e.shiftKey && ['f', 'g', 'j', 'p', 'u'].includes(touche)) || (ctrl && e.shiftKey && touche === 'i')) e.preventDefault();
  });
}

if (sousTauri) installer();
