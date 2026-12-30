// Emplacement des fichiers d'un document : le fichier est choisi à la création (boîte « Enregistrer
// sous »), tout s'enregistre ensuite dans ce fichier, et le PDF proposé en porte le nom.

/** Nom du PDF proposé à l'export : celui du fichier de la session, sinon « <client> - <titre> ». */
export function nomPdfPropose(chemin: string | null | undefined, meta: { clientName?: string; title?: string }): string {
  const nom = chemin ? (chemin.split(/[\\/]/).pop() ?? '').replace(/\.(oxydoc|audit)$/i, '') : '';
  return nom || `${meta.clientName ?? ''} - ${meta.title ?? ''}`;
}
