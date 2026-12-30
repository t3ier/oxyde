// Enregistrement automatique, un seul mécanisme pour le schéma réseau et les projets : chaque
// modification est notée, écrite après `delai` ms sans nouvelle modification, ou tout de suite par
// `vider` (avant de quitter la page, de fermer la fenêtre). Les écritures passent l'une après
// l'autre (un même fichier temporaire côté hôte) ; une écriture refusée garde sa valeur, que
// la prochaine modification ou le prochain `vider` réessaie. Logique pure : aucune dépendance de React.

export type Suivi = 'enregistre' | 'en-cours' | { erreur: string };

export interface Enregistreur<T> {
  /** Note la valeur à enregistrer : écrite après le délai, ou aussitôt avec `toutDeSuite`. */
  noter(valeur: T, toutDeSuite?: boolean): void;
  /** Écrit ce qui attend et rend la main une fois toutes les écritures finies. */
  vider(): Promise<void>;
  /** Oublie ce qui attend, sans l'écrire ; une écriture déjà partie qui échoue n'est pas réessayée. */
  abandonner(): void;
}

export function creerEnregistreur<T>(ecrire: (valeur: T) => Promise<unknown>, delai: number, surSuivi: (suivi: Suivi) => void): Enregistreur<T> {
  let attente: { valeur: T } | null = null;
  let minuterie: ReturnType<typeof setTimeout> | undefined;
  let file: Promise<void> = Promise.resolve();
  /** Compte les abandons : une écriture partie avant un abandon ne remet rien en attente si elle échoue. */
  let abandons = 0;
  const vider = () => {
    clearTimeout(minuterie);
    const a = attente;
    const depart = abandons;
    // rien de neuf : on attend tout de même l'écriture en cours (avant de quitter la page)
    if (!a) return file;
    attente = null;
    file = file.then(() =>
      ecrire(a.valeur).then(
        () => {
          if (!attente) surSuivi('enregistre');
        },
        (refus: Error) => {
          // abandonnée entre-temps (projet supprimé, changé de client) : elle ne doit pas revenir
          if (depart !== abandons) return;
          // une modification plus récente prend la place ; sinon la valeur reste à réessayer
          attente ??= a;
          surSuivi({ erreur: refus.message });
        },
      ),
    );
    return file;
  };
  return {
    noter(valeur, toutDeSuite = false) {
      attente = { valeur };
      surSuivi('en-cours');
      clearTimeout(minuterie);
      if (toutDeSuite) void vider();
      else minuterie = setTimeout(vider, delai);
    },
    vider,
    abandonner() {
      clearTimeout(minuterie);
      attente = null;
      abandons++;
    },
  };
}
