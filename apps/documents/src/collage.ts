// Collage en texte brut : coller dans un éditeur de texte riche ne garde que le texte (ce que Edge met dans le
// presse-papiers en copiant une adresse est un lien HTML dont seul le titre ressortait). Les sauts de ligne font des paragraphes.
import type { EditorView } from '@tiptap/pm/view';

/** `handlePaste` de ProseMirror : insère le texte brut du presse-papiers ; sans texte (image, fichier), laisse faire l'éditeur. */
export function collerEnTexteBrut(vue: EditorView, evenement: ClipboardEvent): boolean {
  const texte = evenement.clipboardData?.getData('text/plain') ?? '';
  if (texte === '') return false;
  vue.pasteText(texte, evenement);
  return true;
}
