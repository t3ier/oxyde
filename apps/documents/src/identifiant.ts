/** Identifiant court, unique en pratique : lettres et chiffres (sert aussi de clé du navigateur intégré). */
export function nouvelId(): string {
  return `${Date.now().toString(36)}${Math.random().toString(36).slice(2, 8)}`;
}
