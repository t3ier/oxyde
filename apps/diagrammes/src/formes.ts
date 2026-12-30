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
  texte?: 'centre' | 'carte' | 'titre';
  /** Couleur de la pastille du symbole (cartes). */
  teinte?: string;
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

/** Polygone aux sommets adoucis : chaque angle est remplacé par une courbe d'au plus `r` px. */
const doux = (f: (l: number, h: number) => number[], r = 8): Trace => (l, h) => {
  const c = f(l, h);
  const pts = c.filter((_, i) => i % 2 === 0).map((x, i) => [x, c[2 * i + 1]]);
  const vers = (a: number[], b: number[]) => {
    const t = Math.min(0.5, r / Math.hypot(b[0] - a[0], b[1] - a[1]));
    return `${Math.round((a[0] + (b[0] - a[0]) * t) * 10) / 10} ${Math.round((a[1] + (b[1] - a[1]) * t) * 10) / 10}`;
  };
  const d = pts.map((p, i) => `${i ? 'L' : 'M'}${vers(p, pts[(i + pts.length - 1) % pts.length])}Q${p[0]} ${p[1]} ${vers(p, pts[(i + 1) % pts.length])}`).join('');
  return `<path d="${d}Z"/>`;
};

/** Une couleur de famille : fond à peine teinté et trait adouci, comme les cartes d'un schéma. */
const BLEU = { fond: '#f6f8ff', trait: '#8595e8' };
const VERT = { fond: '#f4fbf6', trait: '#68ad83' };
const AMBRE = { fond: '#fffbee', trait: '#d3a73a' };
const SARCELLE = { fond: '#f3fafb', trait: '#64a9b6' };
const VIOLET = { fond: '#f9f7fe', trait: '#a08bd8' };
const ORANGE = { fond: '#fef8f3', trait: '#d99266' };
const ARDOISE = { fond: '#f8f9fb', trait: '#9aa4b5' };

const SIMPLES: Gabarit[] = [
  { type: 'rectangle', nom: 'Rectangle', l: 144, h: 72, ...BLEU, trace: rect(6) },
  { type: 'arrondi', nom: 'Arrondi', l: 144, h: 72, ...BLEU, trace: rect(16) },
  { type: 'ellipse', nom: 'Ellipse', l: 120, h: 80, ...BLEU, trace: ellipse },
  { type: 'triangle', nom: 'Triangle', l: 104, h: 88, ...BLEU, trace: doux((l, h) => [l / 2, 0, l, h, 0, h]) },
  { type: 'losange', nom: 'Losange', l: 112, h: 88, ...BLEU, trace: doux((l, h) => [l / 2, 0, l, h / 2, l / 2, h, 0, h / 2]) },
  { type: 'hexagone', nom: 'Hexagone', l: 128, h: 72, ...BLEU, trace: doux((l, h) => [l * 0.2, 0, l * 0.8, 0, l, h / 2, l * 0.8, h, l * 0.2, h, 0, h / 2]) },
  { type: 'cylindre', nom: 'Cylindre', l: 88, h: 104, ...BLEU, trace: (l, h) => `<path d="M0 11C0 -3 ${l} -3 ${l} 11V${h - 11}C${l} ${h + 3} 0 ${h + 3} 0 ${h - 11}Z"/><path fill="none" d="M0 11C0 25 ${l} 25 ${l} 11"/>` },
  { type: 'nuage', nom: 'Nuage', l: 160, h: 104, ...BLEU, trace: nuage },
  { type: 'bloc-fleche', nom: 'Flèche', l: 128, h: 72, ...BLEU, trace: doux((l, h) => [0, h * 0.25, l * 0.64, h * 0.25, l * 0.64, 0, l, h / 2, l * 0.64, h, l * 0.64, h * 0.75, 0, h * 0.75]) },
  { type: 'note', nom: 'Note', l: 144, h: 104, fond: '#fff6d6', trait: '#d9b95a', trace: (l, h) => `<path d="M0 0H${l - 18}L${l} 18V${h}H0Z"/><path fill="#f3e2a6" d="M${l - 18} 0V18H${l}Z"/>` },
  { type: 'texte', nom: 'Texte', l: 128, h: 32, fond: '', trait: '', trace: rect() },
  { type: 'zone', nom: 'Zone', l: 352, h: 240, ...BLEU, fond: '#f7f8ff', texte: 'titre', conteneur: true, trace: rect(8) },
];

const ORGANIGRAMME: Gabarit[] = [
  { type: 'terminateur', nom: 'Début / fin', l: 144, h: 56, ...VERT, trace: (l, h) => rect(h / 2)(l, h) },
  { type: 'processus', nom: 'Étape', l: 160, h: 64, ...BLEU, trace: rect(8) },
  { type: 'decision', nom: 'Décision', l: 152, h: 96, ...AMBRE, trace: doux((l, h) => [l / 2, 0, l, h / 2, l / 2, h, 0, h / 2]) },
  { type: 'donnees', nom: 'Données', l: 160, h: 64, ...SARCELLE, trace: doux((l, h) => [l * 0.14, 0, l, 0, l * 0.86, h, 0, h]) },
  { type: 'document', nom: 'Document', l: 152, h: 80, ...VIOLET, trace: chemin((l, h) => `M0 0H${l}V${h - 10}C${l * 0.7} ${h - 28} ${l * 0.35} ${h + 12} 0 ${h - 8}Z`) },
  { type: 'sous-processus', nom: 'Sous-processus', l: 160, h: 64, ...BLEU, trace: (l, h) => `<rect width="${l}" height="${h}" rx="8"/><path fill="none" d="M14 0V${h}M${l - 14} 0V${h}"/>` },
  { type: 'preparation', nom: 'Préparation', l: 160, h: 64, ...ORANGE, trace: doux((l, h) => [l * 0.14, 0, l * 0.86, 0, l, h / 2, l * 0.86, h, l * 0.14, h, 0, h / 2]) },
  { type: 'saisie', nom: 'Saisie manuelle', l: 160, h: 64, ...ARDOISE, trace: doux((l, h) => [0, h * 0.28, l, 0, l, h, 0, h]) },
];

/** Une carte : pastille du symbole à gauche, nom et informations à droite. */
const carte = (type: string, nom: string, teinte: string, symbole: string): Gabarit => ({ type, nom, l: 176, h: 64, texte: 'carte', teinte, symbole, fond: '#ffffff', trait: '#cfd5e1', trace: rect(8) });

const ORGANISATION: Gabarit[] = [
  carte('personne', 'Personne', '#3b55e6', '<circle cx="12" cy="8" r="4"/><path d="M4 21c0-4.5 3.5-7 8-7s8 2.5 8 7"/>'),
  carte('poste-organigramme', 'Fonction', '#6b4fbb', '<rect x="3" y="8" width="18" height="12" rx="2"/><path d="M9 8V5h6v3M3 13h18"/>'),
  carte('equipe', 'Équipe', '#1a7741', '<circle cx="9" cy="8" r="3.5"/><path d="M2 20c0-4 3-6 7-6s7 2 7 6M16 5a3.5 3.5 0 0 1 0 7M18 14.5c2.5.8 4 2.700 4 5.500"/>'),
];

const INTERNET = '#1c6d9e';
const RESEAUX = '#3b55e6';
const SECURITE = '#c0392b';
const SERVEURS = '#6b4fbb';
const TERMINAUX = '#5a6472';
const ENERGIE = '#8f6400';
const RESEAU: Gabarit[] = [
  carte('internet', 'Internet', INTERNET, '<circle cx="12" cy="12" r="9"/><path d="M3 12h18M12 3c3 3 3 15 0 18M12 3c-3 3-3 15 0 18"/>'),
  carte('box', 'Box Internet', INTERNET, '<rect x="3" y="13" width="18" height="7" rx="2"/><path d="M7 16.500h.01M11 16.500h.01M17 13V9M14 7a4.500 4.500 0 0 1 6 0"/>'),
  carte('routeur', 'Routeur', RESEAUX, '<circle cx="12" cy="12" r="9"/><path d="M6 9.500h8M11.500 7L14 9.500 11.500 12M18 14.500h-8M12.500 12L10 14.500l2.500 2.500"/>'),
  carte('parefeu', 'Pare-feu', SECURITE, '<rect x="3" y="4" width="18" height="16" rx="2"/><path d="M3 9.300h18M3 14.700h18M9 4v5.300M15 9.300v5.400M9 14.700V20"/>'),
  carte('switch', 'Switch', RESEAUX, '<rect x="2" y="7" width="20" height="10" rx="2"/><path d="M6 11v2M10 11v2M14 11v2M18 11v2"/>'),
  carte('wifi', 'Borne Wi-Fi', RESEAUX, '<path d="M3 9a13 13 0 0 1 18 0M6 12.500a9 9 0 0 1 12 0M9 16a4.500 4.500 0 0 1 6 0"/><path d="M12 19h.01"/>'),
  carte('serveur', 'Serveur', SERVEURS, '<rect x="4" y="4" width="16" height="7" rx="2"/><rect x="4" y="13" width="16" height="7" rx="2"/><path d="M8 7.500h.01M8 16.500h.01M12 7.500h4M12 16.500h4"/>'),
  carte('vm', 'Machine virtuelle', SERVEURS, '<rect x="3" y="8" width="13" height="13" rx="2"/><path d="M8 8V5a2 2 0 0 1 2-2h9a2 2 0 0 1 2 2v9a2 2 0 0 1-2 2h-3"/>'),
  carte('nas', 'NAS', SERVEURS, '<rect x="4" y="3" width="16" height="18" rx="2"/><path d="M8 7v9M12 7v9M16 7v9M8 19h.01"/>'),
  carte('poste', 'Poste', TERMINAUX, '<rect x="3" y="4" width="18" height="13" rx="2"/><path d="M8 21h8M12 17v4"/>'),
  carte('portable', 'Portable', TERMINAUX, '<rect x="5" y="5" width="14" height="10" rx="1.500"/><path d="M2 19h20"/>'),
  carte('imprimante', 'Imprimante', TERMINAUX, '<path d="M7 8V3h10v5M7 17H5a2 2 0 0 1-2-2v-5a2 2 0 0 1 2-2h14a2 2 0 0 1 2 2v5a2 2 0 0 1-2 2h-2"/><rect x="7" y="14" width="10" height="7" rx="1"/>'),
  carte('telephone', 'Téléphone', TERMINAUX, '<rect x="7" y="3" width="10" height="18" rx="2"/><path d="M11 18h2"/>'),
  carte('camera', 'Caméra', SECURITE, '<rect x="3" y="7" width="12" height="10" rx="2"/><path d="M15 10.500l6-3v9l-6-3"/>'),
  carte('onduleur', 'Onduleur', ENERGIE, '<rect x="5" y="3" width="14" height="18" rx="2"/><path d="M13 7l-4 6h3l-1 4 4-6h-3z"/>'),
  carte('equipement', 'Équipement', TERMINAUX, '<rect x="4" y="7" width="16" height="10" rx="2"/><path d="M8 12h.01M12 12h4"/>'),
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
  return { id, type: g.type, x, y, l: g.l, h: g.h, texte: vierge, fond: g.fond ?? '#ffffff', trait: g.trait ?? '#3a3f4b', encre: '#1b1e25', epaisseur: 1.5, tirets: false, corps: g.texte === 'carte' ? 12 : 13 };
}
