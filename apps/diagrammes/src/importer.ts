// Reprise d'un schéma réseau (JSON « format 2 » : noeuds, liens, zones, VLAN) en une page de
// diagramme. Rien n'est perdu : ce qui ne se dessine pas reste dans les données de la forme.
import { nouvelleForme } from './formes';
import { cadre, nouvelId, type Forme, type Lien, type Page } from './modele';

type Brut = Record<string, unknown>;
const texte = (v: unknown) => (typeof v === 'string' ? v : '');
const nombre = (v: unknown, d = 0) => (typeof v === 'number' && Number.isFinite(v) ? v : d);
const liste = (v: unknown) => (Array.isArray(v) ? (v as Brut[]) : []);

const STYLES: Record<string, { trait: string; epaisseur: number; tirets: boolean }> = {
  cuivre: { trait: '#3a3f4b', epaisseur: 1.5, tirets: false },
  fibre: { trait: '#c2571a', epaisseur: 2.5, tirets: false },
  agregat: { trait: '#3a3f4b', epaisseur: 4, tirets: false },
  wifi: { trait: '#1f7a8c', epaisseur: 1.5, tirets: true },
  wan: { trait: '#6b3fa0', epaisseur: 2, tirets: false },
  vpn: { trait: '#1a7f4b', epaisseur: 2, tirets: true },
  virtuel: { trait: '#8a8f9c', epaisseur: 1.5, tirets: true },
};

const donnees = (o: Brut, cles: string[]) => {
  const r: Record<string, string> = {};
  for (const c of cles) {
    const v = Array.isArray(o[c]) ? (o[c] as unknown[]).join(', ') : texte(o[c]);
    if (v) r[c] = v;
  }
  return r;
};

export function importerSchema(source: string, nom: string): Page {
  const s = JSON.parse(source) as Brut;
  if (!Array.isArray(s.noeuds)) throw new Error("Ce fichier n'est pas un schéma réseau.");
  // les boîtes des formes sont plus hautes que celles du schéma : on étire les hauteurs
  const [ex, ey] = [1, 1.4];
  const zones = liste(s.zones).map((z): Forme => ({ ...nouvelleForme('zone', texte(z.id) || nouvelId(), nombre(z.x) * ex, Math.round(nombre(z.y) * ey)), l: nombre(z.l, 320), h: Math.round(nombre(z.h, 224) * ey), texte: texte(z.nom), infos: donnees(z, ['genre']) }));
  const rang = new Map<string, number>();
  const hotes = new Map(liste(s.noeuds).map((n) => [texte(n.id), n]));
  const liens: Lien[] = [];
  const formes = liste(s.noeuds).map((n): Forme => {
    const genre = texte(n.genre);
    const type = genre === 'autre' ? 'equipement' : genre;
    let x = nombre(n.x) * ex;
    let y = Math.round(nombre(n.y) * ey);
    const hote = hotes.get(texte(n.hote));
    if (hote) {
      // machines virtuelles : rangées sous leur serveur et reliées à lui
      const i = rang.get(texte(n.hote)) ?? 0;
      rang.set(texte(n.hote), i + 1);
      x = nombre(hote.x) * ex;
      y = Math.round(nombre(hote.y) * ey) + 120 * (i + 1);
      liens.push({ id: nouvelId(), a: { forme: texte(n.hote), cote: 'bas' }, b: { forme: texte(n.id), cote: 'haut' }, texte: '', ...STYLES.virtuel, debut: 'aucune', fin: 'aucune', route: 'angle' });
    }
    const f = nouvelleForme(type, texte(n.id) || nouvelId(), x, y);
    const nomForme = texte(n.nom) || f.texte;
    f.texte = [nomForme, texte(n.ip) || texte(n.role)].filter(Boolean).join('\n');
    f.corps = 12;
    f.infos = donnees(n, ['role', 'modele', 'ip', 'mac', 'vlans', 'badges']);
    f.l = 160;
    return f;
  });
  for (const l of liste(s.liens)) {
    const style = STYLES[texte(l.type)] ?? STYLES.cuivre;
    const ports = [texte(l.portA), texte(l.portB)].filter(Boolean).join(' – ');
    liens.push({ id: texte(l.id) || nouvelId(), a: { forme: texte(l.a), cote: 'auto' }, b: { forme: texte(l.b), cote: 'auto' }, texte: [texte(l.etiquette), ports].filter(Boolean).join('\n'), ...style, debut: 'aucune', fin: 'aucune', route: 'angle', infos: donnees(l, ['type', 'vlans']) });
  }
  // les zones grandissent pour contenir leurs équipements (et les machines virtuelles de ceux-ci)
  const parId = new Map(formes.map((f) => [f.id, f]));
  for (const z of zones) {
    const membres = liste(s.noeuds).filter((n) => texte(n.zone) === z.id || texte(hotes.get(texte(n.hote))?.zone) === z.id);
    const c = cadre(membres.flatMap((n) => parId.get(texte(n.id)) ?? []));
    if (!c) continue;
    const g = Math.min(z.x, c.x - 16);
    const h = Math.min(z.y, c.y - 32);
    z.l = Math.max(z.x + z.l, c.x + c.l + 16) - g;
    z.h = Math.max(z.y + z.h, c.y + c.h + 16) - h;
    z.x = g;
    z.y = h;
  }
  const vlans = liste(s.vlans);
  if (vlans.length) {
    const bas = Math.max(0, ...formes.map((f) => f.y + f.h), ...zones.map((z) => z.y + z.h));
    const legende = nouvelleForme('rectangle', nouvelId(), 0, bas + 32);
    legende.texte = ['VLAN', ...vlans.map((v) => `${nombre(v.numero)} ${texte(v.nom)}`.trim())].join('\n');
    legende.l = 192;
    legende.h = Math.ceil((vlans.length + 1) * 17) + 16;
    legende.corps = 12;
    legende.infos = Object.fromEntries(vlans.filter((v) => v.couleur !== undefined).map((v) => [`couleur VLAN ${nombre(v.numero)}`, String(v.couleur)]));
    formes.push(legende);
  }
  return { id: nouvelId(), nom, formes: [...zones, ...formes], liens };
}
