// Contexte de l'éditeur d'audit : une seule source pour l'audit ouvert, hors de Blocks.tsx (pas d'importation circulaire).
import { createContext, use } from 'react';
import type { ActionMessage, Audit, GenreMessage, RecoTemplate } from '../types';

interface EditorContextValue {
  sessionId: string;
  audit: Audit;
  update: (fn: (draft: Audit) => void) => void;
  notify: (message: string, kind?: GenreMessage, action?: ActionMessage) => void;
  /** modèles de préconisations (pour les constats et les propositions automatiques) */
  library: RecoTemplate[];
}

export const EditorContext = createContext<EditorContextValue | null>(null);
export function useEditorCtx(): EditorContextValue {
  const ctx = use(EditorContext);
  if (!ctx) throw new Error('useEditorCtx : composant hors de <EditorContext> (App.tsx)');
  return ctx;
}
