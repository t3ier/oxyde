// Petits outils de rédaction des messages de l'interface.

/**
 * Nombre suivi du mot accordé : « 1 équipement », « 3 équipements », « 0 équipement » (en français, 0 et 1
 * sont au singulier). Le pluriel par défaut ajoute un « s » ; le donner pour les autres formes
 * (« réseau » → « réseaux », « est » → « sont »). Un mot composé s'accorde en entier :
 * `pluriel(n, 'constat coché', 'constats cochés')`.
 */
export function pluriel(n: number, mot: string, forme?: string): string {
  return `${n} ${motAccorde(n, mot, forme)}`;
}

/** Le mot seul, accordé au nombre (sans le nombre). */
export function motAccorde(n: number, mot: string, forme?: string): string {
  return Math.abs(n) >= 2 ? (forme ?? `${mot}s`) : mot;
}
