// Les formes proposées, dessinées en SVG. Un seul dessin pour l'écran, la palette et les exports :
// des chaînes SVG, sans classe ni variable CSS (le PDF ne les lirait pas).
import type { Forme } from './modele';

type Trace = (l: number, h: number) => string;
export interface Gabarit {
  type: string;
  nom: string;
  l: number;
  h: number;
  /** Corps de la forme, à l'origine ; fond et trait sont posés par `rendu.ts`. */
  trace: Trace;
  /** Où va le texte : au centre (défaut), sous un symbole, ou en titre en haut (conteneur). */
  texte?: 'centre' | 'bas' | 'titre';
  /** Symbole dessiné dans un carré de 24, en haut de la forme. */
  symbole?: string;
  /** Une zone : passe sous les liaisons et emmène ce qu'elle contient. */
  conteneur?: boolean;
  fond?: string;
  trait?: string;
}

const rect = (r = 0): Trace => (l, h) => `<rect width="${l}" height="${h}" rx="${r}"/>`;
const chemin = (f: (l: number, h: number) => string): Trace => (l, h) => `<path d="${f(l, h)}"/>`;
const polygone = (f: (l: number, h: number) => number[]): Trace => (l, h) => `<polygon points="${f(l, h).join(' ')}"/>`;
const ellipse: Trace = (l, h) => `<ellipse cx="${l / 2}" cy="${h / 2}" rx="${l / 2}" ry="${h / 2}"/>`;
const nuage = chemin((l, h) => `M${l * 0.25} ${h * 0.85}C${l * 0.02} ${h * 0.85} ${-l * 0.02} ${h * 0.45} ${l * 0.2} ${h * 0.42}C${l * 0.18} ${h * 0.1} ${l * 0.48} ${h * 0.02} ${l * 0.58} ${h * 0.24}C${l * 0.78} ${h * 0.1} ${l * 0.95} ${h * 0.28} ${l * 0.84} ${h * 0.46}C${l * 1.04} ${h * 0.52} ${l} ${h * 0.86} ${l * 0.76} ${h * 0.85}Z`);

const SIMPLES: Gabarit[] = [
  { type: 'rectangle', nom: 'Rectangle', l: 128, h: 64, trace: rect() },
  { type: 'arrondi', nom: 'Rectangle arrondi', l: 128, h: 64, trace: rect(12) },
  { type: 'ellipse', nom: 'Ellipse', l: 112, h: 80, trace: ellipse },
  { type: 'triangle', nom: 'Triangle', l: 96, h: 80, trace: polygone((l, h) => [l / 2, 0, l, h, 0, h]) },
  { type: 'losange', nom: 'Losange', l: 112, h: 80, trace: polygone((l, h) => [l / 2, 0, l, h / 2, l / 2, h, 0, h / 2]) },
  { type: 'hexagone', nom: 'Hexagone', l: 128, h: 72, trace: polygone((l, h) => [l * 0.2, 0, l * 0.8, 0, l, h / 2, l * 0.8, h, l * 0.2, h, 0, h / 2]) },
  { type: 'cylindre', nom: 'Cylindre', l: 80, h: 96, trace: (l, h) => `<path d="M0 10C0 -3 ${l} -3 ${l} 10V${h - 10}C${l} ${h + 3} 0 ${h + 3} 0 ${h - 10}Z"/><path fill="none" d="M0 10C0 23 ${l} 23 ${l} 10"/>` },
  { type: 'nuage', nom: 'Nuage', l: 144, h: 96, trace: nuage },
  { type: 'bloc-fleche', nom: 'Flèche', l: 128, h: 64, trace: polygone((l, h) => [0, h * 0.25, l * 0.65, h * 0.25, l * 0.65, 0, l, h / 2, l * 0.65, h, l * 0.65, h * 0.75, 0, h * 0.75]) },
  { type: 'note', nom: 'Note', l: 128, h: 96, fond: '#fff3b0', trait: '#b59a1c', trace: (l, h) => `<path d="M0 0H${l - 16}L${l} 16V${h}H0Z"/><path fill="none" d="M${l - 16} 0V16H${l}"/>` },
  { type: 'texte', nom: 'Texte', l: 128, h: 32, fond: '', trait: '', trace: rect() },
  { type: 'zone', nom: 'Zone', l: 320, h: 224, fond: '#f4f6ff', trait: '#3b55e6', texte: 'titre', conteneur: true, trace: rect() },
];

const ORGANIGRAMME: Gabarit[] = [
  { type: 'processus', nom: 'Étape', l: 144, h: 64, trace: rect() },
  { type: 'terminateur', nom: 'Début / fin', l: 144, h: 56, trace: (l, h) => rect(h / 2)(l, h) },
  { type: 'decision', nom: 'Décision', l: 144, h: 88, trace: polygone((l, h) => [l / 2, 0, l, h / 2, l / 2, h, 0, h / 2]) },
  { type: 'donnees', nom: 'Données', l: 144, h: 64, trace: polygone((l, h) => [l * 0.16, 0, l, 0, l * 0.84, h, 0, h]) },
  { type: 'document', nom: 'Document', l: 144, h: 72, trace: chemin((l, h) => `M0 0H${l}V${h - 10}C${l * 0.7} ${h - 26} ${l * 0.35} ${h + 10} 0 ${h - 8}Z`) },
  { type: 'sous-processus', nom: 'Sous-processus', l: 144, h: 64, trace: (l, h) => `<rect width="${l}" height="${h}"/><path fill="none" d="M12 0V${h}M${l - 12} 0V${h}"/>` },
  { type: 'preparation', nom: 'Préparation', l: 144, h: 64, trace: polygone((l, h) => [l * 0.14, 0, l * 0.86, 0, l, h / 2, l * 0.86, h, l * 0.14, h, 0, h / 2]) },
  { type: 'saisie', nom: 'Saisie manuelle', l: 144, h: 64, trace: polygone((l, h) => [0, h * 0.25, l, 0, l, h, 0, h]) },
];

const personne = '<circle cx="12" cy="8" r="4.5"/><path d="M3 22c0-5 4-7.5 9-7.5s9 2.5 9 7.5"/>';
const ORGANISATION: Gabarit[] = [
  { type: 'personne', nom: 'Personne', l: 144, h: 96, texte: 'bas', symbole: personne, trace: rect(8) },
  { type: 'poste-organigramme', nom: 'Fonction', l: 160, h: 56, trace: rect(4) },
  { type: 'equipe', nom: 'Équipe', l: 160, h: 96, texte: 'bas', symbole: '<circle cx="8" cy="9" r="3.5"/><circle cx="17" cy="9" r="3.5"/><path d="M1 21c0-4 3-6 7-6s7 2 7 6M14 15.3c5-1 9 1 9 5.7"/>', trace: rect(8) },
];

const appareil = (type: string, nom: string, symbole: string): Gabarit => ({ type, nom, l: 144, h: 96, texte: 'bas', symbole, trace: rect(4) });
const RESEAU: Gabarit[] = [
  { type: 'internet', nom: 'Internet', l: 160, h: 96, trace: nuage },
  appareil('box', 'Box Internet', '<rect x="2" y="13" width="20" height="8"/><path d="M6 17h.5M10 17h.5M17 13V7M13.5 7a5 5 0 0 1 7 0"/>'),
  appareil('routeur', 'Routeur', '<circle cx="12" cy="12" r="10"/><path d="M5 9h7M9.5 6.5L12 9l-2.5 2.5M19 15h-7M14.5 12.5L12 15l2.5 2.5"/>'),
  appareil('parefeu', 'Pare-feu', '<rect x="2" y="4" width="20" height="16"/><path d="M2 9.3h20M2 14.6h20M9 4v5.3M16 9.3v5.3M9 14.6V20"/>'),
  appareil('switch', 'Switch', '<rect x="1" y="7" width="22" height="10"/><path d="M5 11v2M9 11v2M13 11v2M17 11v2"/>'),
  appareil('wifi', 'Borne Wi-Fi', '<path d="M2 9a15 15 0 0 1 20 0M5.5 13a10 10 0 0 1 13 0M9 17a5 5 0 0 1 6 0"/><circle cx="12" cy="20" r="1"/>'),
  appareil('serveur', 'Serveur', '<rect x="4" y="2" width="16" height="6"/><rect x="4" y="9" width="16" height="6"/><rect x="4" y="16" width="16" height="6"/><path d="M7 5h.5M7 12h.5M7 19h.5"/>'),
  appareil('vm', 'Machine virtuelle', '<rect x="2" y="7" width="15" height="15"/><path d="M7 7V2h15v15h-5"/>'),
  appareil('nas', 'NAS', '<rect x="4" y="3" width="16" height="18"/><path d="M8 7v9M12 7v9M16 7v9M8 19h.5"/>'),
  appareil('poste', 'Poste', '<rect x="2" y="3" width="20" height="14"/><path d="M8 21h8M12 17v4"/>'),
  appareil('portable', 'Portable', '<rect x="4" y="5" width="16" height="11"/><path d="M1 20h22l-3-4H4Z"/>'),
  appareil('imprimante', 'Imprimante', '<path d="M7 8V3h10v5M7 17H3V8h18v9h-4"/><rect x="7" y="14" width="10" height="7"/>'),
  appareil('telephone', 'Téléphone', '<rect x="6" y="2" width="12" height="20" rx="2"/><path d="M10 18h4"/>'),
  appareil('camera', 'Caméra', '<rect x="2" y="7" width="14" height="10"/><path d="M16 10l6-3v10l-6-3"/>'),
  appareil('onduleur', 'Onduleur', '<rect x="5" y="2" width="14" height="20"/><path d="M13 6l-4 7h3l-1 5 4-7h-3Z"/>'),
  appareil('equipement', 'Autre équipement', '<rect x="3" y="6" width="18" height="12"/><path d="M7 12h.5M11 12h6"/>'),
];

const PLAN: Gabarit[] = [
  { type: 'piece', nom: 'Pièce', l: 320, h: 224, fond: '#ffffff', trait: '#1b1e25', texte: 'titre', conteneur: true, trace: rect() },
  { type: 'mur', nom: 'Mur', l: 192, h: 16, fond: '#3a3f4b', trait: '#3a3f4b', trace: rect() },
  { type: 'porte', nom: 'Porte', l: 64, h: 64, fond: '', trace: (l, h) => `<path fill="none" d="M0 ${h}V0M0 0C${l * 0.55} 0 ${l} ${h * 0.45} ${l} ${h}"/>` },
  { type: 'fenetre', nom: 'Fenêtre', l: 96, h: 16, trace: (l, h) => `<rect width="${l}" height="${h}"/><path fill="none" d="M0 ${h / 2}H${l}"/>` },
  { type: 'bureau', nom: 'Bureau', l: 128, h: 64, fond: '#eee3d3', trace: rect(2) },
  { type: 'table', nom: 'Table ronde', l: 96, h: 96, fond: '#eee3d3', trace: ellipse },
  { type: 'chaise', nom: 'Chaise', l: 32, h: 32, trace: (l, h) => `<rect y="${h * 0.25}" width="${l}" height="${h * 0.75}" rx="4"/><rect x="${l * 0.1}" width="${l * 0.8}" height="${h * 0.18}"/>` },
  { type: 'armoire', nom: 'Armoire', l: 96, h: 40, trace: (l, h) => `<rect width="${l}" height="${h}"/><path fill="none" d="M0 0L${l} ${h}M${l} 0L0 ${h}"/>` },
  { type: 'baie', nom: 'Baie informatique', l: 64, h: 96, fond: '#e3e6ee', trace: (l, h) => `<rect width="${l}" height="${h}"/><path fill="none" d="M6 ${h * 0.2}H${l - 6}M6 ${h * 0.4}H${l - 6}M6 ${h * 0.6}H${l - 6}M6 ${h * 0.8}H${l - 6}"/>` },
  { type: 'escalier', nom: 'Escalier', l: 64, h: 128, trace: (l, h) => `<rect width="${l}" height="${h}"/><path fill="none" d="${[1, 2, 3, 4, 5, 6, 7].map((i) => `M0 ${(h * i) / 8}H${l}`).join('')}"/>` },
];

export const BIBLIOTHEQUES: { nom: string; formes: Gabarit[] }[] = [
  { nom: 'Formes simples', formes: SIMPLES },
  { nom: 'Organigramme', formes: ORGANIGRAMME },
  { nom: 'Organisation', formes: ORGANISATION },
  { nom: 'Réseau', formes: RESEAU },
  { nom: 'Plan', formes: PLAN },
];
const TOUS = new Map(BIBLIOTHEQUES.flatMap((b) => b.formes).map((g) => [g.type, g]));
export const gabarit = (type: string): Gabarit => TOUS.get(type) ?? TOUS.get('rectangle')!;

export function nouvelleForme(type: string, id: string, x: number, y: number): Forme {
  const g = gabarit(type);
  const vierge = g.type === 'texte' ? 'Texte' : g.texte ? g.nom : '';
  return { id, type: g.type, x, y, l: g.l, h: g.h, texte: vierge, fond: g.fond ?? '#ffffff', trait: g.trait ?? '#3a3f4b', encre: '#1b1e25', epaisseur: 1.5, tirets: false, corps: 13 };
}
