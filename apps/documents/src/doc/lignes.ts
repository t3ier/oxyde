// Opérations sur les lignes d'un tableau de l'audit (menu de ligne au clic droit, entreesLigne) :
// elles modifient le tableau reçu (brouillon de la modification), chaque appel = une étape Ctrl+Z.

/** Insère une ligne vide de `largeur` cellules à l'indice `i` (borné au tableau). */
export function insererLigne(lignes: string[][], i: number, largeur: number): void {
  lignes.splice(Math.max(0, Math.min(i, lignes.length)), 0, Array.from({ length: largeur }, () => ''));
}

/** Déplace la ligne `de` à l'indice `vers` ; hors du tableau : rien. */
export function deplacerLigne<T>(lignes: T[], de: number, vers: number): void {
  if (de === vers || de < 0 || vers < 0 || de >= lignes.length || vers >= lignes.length) return;
  lignes.splice(vers, 0, lignes.splice(de, 1)[0]);
}

/** Supprime la ligne `r` ; hors du tableau : rien. */
export function supprimerLigne<T>(lignes: T[], r: number): void {
  if (r >= 0 && r < lignes.length) lignes.splice(r, 1);
}
