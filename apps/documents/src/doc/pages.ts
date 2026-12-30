// Pages de l'éditeur qui ne sont pas des chapitres du rapport.
export const INFO_ID = '__info';
export const CHECKLIST_ID = '__controle';
export const TODO_ID = '__reste';
export const isPseudo = (id: string) => id.startsWith('__');
