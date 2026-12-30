// Ligne du haut de la fenêtre (FRM-1 d'Oxyde : pas de barre de titre de Windows) : réduire,
// agrandir, fermer. « Fermer » passe par l'hôte, qui laisse d'abord le document s'enregistrer.
import { getCurrentWindow } from '@tauri-apps/api/window';

import { sousTauri } from './hote';

export function barreDeFenetre(): void {
  if (!sousTauri) return;
  const fenetre = getCurrentWindow();
  const actions: Record<string, () => Promise<void>> = { reduire: () => fenetre.minimize(), agrandir: () => fenetre.toggleMaximize(), fermer: () => fenetre.close() };
  for (const [id, action] of Object.entries(actions)) document.getElementById(id)?.addEventListener('click', () => void action());
}
