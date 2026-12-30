// La seule porte vers l'hôte (Rust).
import { invoke } from '@tauri-apps/api/core';
import { listen } from '@tauri-apps/api/event';
import { getCurrentWindow } from '@tauri-apps/api/window';

export const sousTauri = '__TAURI_INTERNALS__' in window;
export interface Fichier { chemin: string; texte: string }
export interface Depart { ouvert: Fichier | null; erreur: string | null; recents: string[]; brouillon: string | null }

export const hote = {
  init: () => (sousTauri ? invoke<Depart>('init') : Promise.resolve<Depart>({ ouvert: null, erreur: null, recents: [], brouillon: null })),
  lire: (chemin: string) => invoke<Fichier>('lire', { chemin }),
  choisirOuverture: (importer: boolean) => invoke<Fichier | null>('choisir_ouverture', { importer }),
  choisirDestination: (nom: string, extension: string) => invoke<string | null>('choisir_destination', { nom, extension }),
  enregistrer: (chemin: string, texte: string) => invoke<void>('enregistrer', { chemin, texte }),
  exporter: (chemin: string, octets: Uint8Array) => invoke<void>('exporter', { chemin, octets: Array.from(octets) }),
  exporterPdf: (chemin: string, pages: { svg: string; l: number; h: number }[]) => invoke<void>('exporter_pdf', { chemin, pages }),
  brouillon: (texte: string | null) => (sousTauri ? invoke<void>('brouillon', { texte }) : Promise.resolve()),
  surFichier: (f: (chemin: string) => void) => (sousTauri ? listen<string>('ouvrir-fichier', (e) => f(e.payload)) : null),
  /** La fenêtre attend que `avant` ait tout écrit ; en échec, elle reste ouverte. */
  surFermeture: (avant: () => Promise<boolean>) =>
    sousTauri
      ? listen('fenetre-fermeture', async () => {
          await invoke('fermeture_recue');
          if (await avant()) await invoke('fenetre_fermer');
        })
      : null,
};

/** Réduire, agrandir, fermer (pas de barre de titre de Windows). */
export function barreDeFenetre(): void {
  if (!sousTauri) return;
  const f = getCurrentWindow();
  const actions: Record<string, () => Promise<void>> = { reduire: () => f.minimize(), agrandir: () => f.toggleMaximize(), fermer: () => f.close() };
  for (const [id, action] of Object.entries(actions)) document.getElementById(id)?.addEventListener('click', () => void action());
}
