// Le dessin d'un schéma réseau (SCH-1, format 2) : **une seule source** pour l'éditeur à l'écran,
// l'image exportée et le schéma inséré dans un document de l'audit. `DessinSchema` écrit zones,
// liaisons, boîtes, ports et légende ; chaque couleur y est un jeton de la charte, passé par
// `couleurs` : `var(--uc-…)` à l'écran (le thème du poste), la valeur du thème clair à l'export
// (lue dans tokens.css, l'image ne dépend d'aucune feuille). L'éditeur y ajoute seulement ce qui se
// manipule (`editeur` : focus, sélection, prises des liaisons, coin des zones) ; ses états
// (survol, choisi, focus) sont dans composants.css. L'export ne peut donc pas diverger de l'écran.
import type { ReactNode } from 'react';
import { flushSync } from 'react-dom';
import { createRoot } from 'react-dom/client';
import { Icone } from './composants/Icone';
import { INTERLIGNE, PASTILLE, VM_NOM_Y, largeurTexte, placerPorts, type Cadre } from './plan';
import {
  COULEURS_VLAN,
  GENRES_ZONE,
  TYPES_LIEN,
  ZONE_BANDEAU,
  cadre,
  cadreZone,
  centre,
  genre,
  hoteDe,
  taille,
  vlanDe,
  type GenreZone,
  type Lien,
  type Noeud,
  type Schema,
  type TypeLien,
} from './schema';

/** Jetons de la charte (sans `--uc-`) dont le dessin a besoin : rien d'autre n'y colore quoi que ce soit. */
export const JETONS = [
  'police',
  'fond',
  'fond-2',
  'fond-3',
  'bord',
  'texte',
  'texte-2',
  'atone',
  'sur-anthracite',
  'schema-lien',
  'schema-fibre',
  'schema-wifi',
  'schema-wan',
  'schema-vpn',
  ...COULEURS_VLAN.map((_, i) => `schema-vlan-${i + 1}`),
  ...GENRES_ZONE.flatMap((z) => [`schema-zone-${z.id}`, `schema-zone-${z.id}-fond`]),
];
/** Valeur d'un jeton pour le dessin. */
export type Couleurs = (jeton: string) => string;
/** À l'écran : les jetons eux-mêmes, qui suivent le thème du poste. */
const COULEURS_ECRAN: Couleurs = (jeton) => `var(--uc-${jeton})`;

/** Trait d'une liaison selon son type (SCH-4) : couleur (jeton), épaisseur, tirets, double trait. */
const STYLES_LIEN: Record<TypeLien, { couleur: string; epaisseur: number; tirets?: string; double?: true }> = {
  cuivre: { couleur: 'schema-lien', epaisseur: 1.5 },
  fibre: { couleur: 'schema-fibre', epaisseur: 2.5 },
  agregat: { couleur: 'schema-lien', epaisseur: 5, double: true },
  wifi: { couleur: 'schema-wifi', epaisseur: 1.5, tirets: '2 4' },
  wan: { couleur: 'schema-wan', epaisseur: 3 },
  vpn: { couleur: 'schema-vpn', epaisseur: 2, tirets: '8 4' },
  virtuel: { couleur: 'schema-lien', epaisseur: 1.5, tirets: '1 3' },
};

const r1 = (v: number) => Math.round(v * 10) / 10;
/** Écart entre le contenu et la légende. */
const MARGE = 24;
/** Marge autour du dessin cadré (export, document) : juste de quoi ne rien rogner (traits, coins). */
const MARGE_CADRE = 8;
type Rect = Cadre;
const englobe = (rs: Rect[]): Rect => {
  const [x0, y0] = [Math.min(...rs.map((r) => r.x)), Math.min(...rs.map((r) => r.y))];
  return { x: x0, y: y0, l: Math.max(...rs.map((r) => r.x + r.l)) - x0, h: Math.max(...rs.map((r) => r.y + r.h)) - y0 };
};

// ---- légende
type LigneLegende = { genre: 'lien'; type: TypeLien; texte: string } | { genre: 'vlan'; couleur: number | null; texte: string } | { genre: 'zone'; zone: GenreZone; texte: string };
/** Légende : place et lignes (types de liaisons utilisés, natures de zones, VLAN déclarés ou cités). */
interface Legende extends Rect {
  lignes: LigneLegende[];
}
const LEGENDE = { marge: 12, titre: 24, ligne: 20, echantillon: 28 };
/** Ce qui est dessiné hors légende : zones, boîtes libres et `autour` (le reste de la page) ; nul si tout est vide. */
function contenu(s: Schema, autour?: Rect | null): Rect | null {
  const rs = [...(autour ? [autour] : []), ...s.zones.map((z) => cadreZone(s, z)), ...s.noeuds.filter((n) => !hoteDe(s, n)).map((n) => cadre(n, s))];
  return rs.length ? englobe(rs) : null;
}
/** La légende du schéma, posée sous ce qui est dessiné ; nulle s'il n'y a ni liaison, ni VLAN, ni zone d'une nature. */
function legende(s: Schema, autour?: Rect | null): Legende | null {
  const c = contenu(s, autour);
  if (!c) return null;
  const types = TYPES_LIEN.filter((t) => s.liens.some((l) => l.type === t.id));
  const zones = GENRES_ZONE.filter((g) => g.id !== 'libre' && s.zones.some((z) => z.genre === g.id));
  const cites = [...new Set([...s.noeuds.flatMap((n) => n.vlans), ...s.liens.flatMap((l) => l.vlans), ...s.vlans.map((v) => v.numero)])].sort((a, b) => a - b);
  const lignes: LigneLegende[] = [
    ...types.map((t) => ({ genre: 'lien' as const, type: t.id, texte: t.libelle })),
    ...zones.map((z) => ({ genre: 'zone' as const, zone: z.id, texte: `Zone ${z.libelle}` })),
    ...cites.map((n) => {
      const v = vlanDe(s, n);
      return { genre: 'vlan' as const, couleur: v ? v.couleur : null, texte: v ? `VLAN ${n}${v.nom.trim() ? ` · ${v.nom.trim()}` : ''}` : `VLAN ${n} (non déclaré)` };
    }),
  ];
  if (!lignes.length) return null;
  const l = Math.ceil(Math.max(largeurTexte('Légende', 'nom'), ...lignes.map((x) => LEGENDE.echantillon + 8 + largeurTexte(x.texte, 'ligne'))) + 2 * LEGENDE.marge);
  const h = LEGENDE.titre + lignes.length * LEGENDE.ligne + LEGENDE.marge;
  return { x: c.x, y: c.y + c.h + MARGE, l, h, lignes };
}
/** Tout ce qui est dessiné (légende comprise), avec la marge de l'export ; nul pour un schéma vide. */
export function cadrage(s: Schema, autour?: Rect | null): Rect | null {
  const c = contenu(s, autour);
  if (!c) return null;
  const lg = legende(s, autour);
  const r = englobe(lg ? [c, lg] : [c]);
  return { x: Math.floor(r.x - MARGE_CADRE), y: Math.floor(r.y - MARGE_CADRE), l: Math.ceil(r.l + 2 * MARGE_CADRE), h: Math.ceil(r.h + 2 * MARGE_CADRE) };
}

/** Ce que l'éditeur ajoute au dessin : ce qui est choisi, l'équipement d'où part une liaison. */
interface EtatEditeur {
  selection: string[];
  liaison: string | null;
}

/**
 * Le dessin du schéma (un `<g>` à poser dans un `<svg>`), dans l'ordre : zones (les plus grandes
 * d'abord), liaisons, boîtes, liaisons vers une machine virtuelle et petites boîtes des machines
 * virtuelles, ports et étiquettes des liaisons (par-dessus tout, jamais cachés), légende.
 */
export function DessinSchema({ schema: s, couleurs: c = COULEURS_ECRAN, editeur, fonds = [], traits, autour }: {
  schema: Schema;
  couleurs?: Couleurs;
  editeur?: EtatEditeur;
  /** Autres fonds de la page (pièces…), empilés avec les zones, du plus grand au plus petit. */
  fonds?: { r: Rect; dessin: ReactNode }[];
  /** Autres traits de la page, sous les boîtes comme les liaisons. */
  traits?: ReactNode;
  /** Ce qu'occupe le reste de la page : la légende se pose dessous. */
  autour?: Rect | null;
}) {
  const parId = new Map(s.noeuds.map((n) => [n.id, n]));
  const dansUnServeur = s.noeuds.filter((n) => hoteDe(s, n));
  const libres = s.noeuds.filter((n) => !hoteDe(s, n));
  const versVm = new Set(dansUnServeur.map((n) => n.id));
  const choisi = (id: string) => editeur?.selection.includes(id) || undefined;
  const zones = [...fonds.map((f) => ({ ...f, z: null })), ...s.zones.map((z) => ({ z, r: cadreZone(s, z), dessin: null }))].sort((a, b) => b.r.l * b.r.h - a.r.l * a.r.h);

  /** Trait d'une liaison, d'un centre de boîte à l'autre (sous les boîtes). */
  const trait = (l: Lien) => {
    const [a, b] = [parId.get(l.a), parId.get(l.b)];
    if (!a || !b) return null;
    const [ca, cb] = [centre(a, s), centre(b, s)];
    const st = STYLES_LIEN[l.type];
    const ligne = { x1: r1(ca.x), y1: r1(ca.y), x2: r1(cb.x), y2: r1(cb.y) };
    return (
      <g key={l.id} className="uc-schema__lien" data-lien={l.id} data-type={l.type} aria-current={choisi(l.id)}>
        <line className="uc-schema__trait" {...ligne} stroke={c(st.couleur)} strokeWidth={st.epaisseur} strokeDasharray={st.tirets} />
        {st.double && <line className="uc-schema__creux" {...ligne} stroke={c('fond')} strokeWidth={st.epaisseur - 3} />}
        {/* trait large et invisible : la liaison se choisit sans viser au pixel */}
        {editeur && <line className="uc-schema__prise" {...ligne} />}
      </g>
    );
  };

  /** Pastilles d'une boîte : VLAN à leur couleur (gris si non déclaré), puis rôles réseau. */
  const couleurPastille = (n: Noeud, i: number) => {
    const vlans = [...n.vlans].sort((a, b) => a - b);
    if (i >= vlans.length) return { fond: c('fond-3'), texte: c('texte-2') };
    const v = vlanDe(s, vlans[i]);
    return v ? { fond: c(`schema-vlan-${v.couleur}`), texte: c('sur-anthracite') } : { fond: c('fond-3'), texte: c('texte-2') };
  };

  /** Boîte d'un équipement (à la taille de son texte : `miseEnBoite`) ; `vm` : petite boîte d'une machine virtuelle dans son serveur. */
  const boite = (n: Noeud, vm: boolean) => {
    const t = taille(n, s);
    const r = cadre(n, s);
    const sousLeNom = vm ? VM_NOM_Y + INTERLIGNE.nom * (t.nom.length - 1) + 15 : 43 + INTERLIGNE.nom * (t.nom.length - 1);
    const interactif = editeur
      ? { tabIndex: 0, role: 'button', 'aria-label': `${genre(n.genre).libelle} ${n.nom}`, 'aria-pressed': editeur.selection.includes(n.id), 'aria-current': editeur.liaison === n.id || undefined }
      : {};
    return (
      <g key={n.id} className={vm ? 'uc-schema__boite uc-schema__boite--vm' : 'uc-schema__boite'} data-noeud={n.id} data-hote={vm ? n.hote : undefined} transform={`translate(${r.x} ${r.y})`} {...interactif}>
        <rect width={t.l} height={t.h} rx={vm ? 4 : 5} fill={c(vm ? 'fond-2' : 'fond')} stroke={c('bord')} strokeWidth={1} />
        <g transform={vm ? 'translate(8 8)' : 'translate(10 10)'} color={c('atone')}>
          <Icone nom={genre(n.genre).icone} taille={vm ? 16 : 20} />
        </g>
        <text className="uc-schema__nom" x={vm ? 30 : 38} y={vm ? VM_NOM_Y : 24} fill={c('texte')} fontSize={12} fontWeight={600}>
          {t.nom.map((ligne, i) => (
            <tspan key={i} x={vm ? 30 : 38} dy={i ? INTERLIGNE.nom : 0}>
              {ligne}
            </tspan>
          ))}
        </text>
        {t.lignes.map((texte, i) => (
          <text key={i} x={10} y={sousLeNom + INTERLIGNE.ligne * i} fill={c('texte-2')} fontSize={11}>
            {texte}
          </text>
        ))}
        {t.pastilles.map((p, i) => {
          const couleur = couleurPastille(n, i);
          return (
            <g key={`p${i}`} className="uc-schema__pastille">
              <rect x={p.x} y={p.y} width={p.l} height={PASTILLE.h} rx={PASTILLE.h / 2} fill={couleur.fond} />
              <text x={r1(p.x + p.l / 2)} y={p.y + 12} textAnchor="middle" fill={couleur.texte} fontSize={11} fontWeight={600}>
                {p.texte}
              </text>
            </g>
          );
        })}
      </g>
    );
  };

  /** Ports aux deux bouts d'une liaison, et son étiquette (texte, VLAN) au milieu : par-dessus les boîtes. */
  const texteSurTrait = { fill: c('texte'), stroke: c('fond-2'), strokeWidth: 4, strokeLinejoin: 'round' as const, paintOrder: 'stroke', fontSize: 11, fontWeight: 600, textAnchor: 'middle' as const };
  const ports = (l: Lien) => {
    const [a, b] = [parId.get(l.a), parId.get(l.b)];
    if (!a || !b) return null;
    const [ta, tb] = [l.portA.trim(), l.portB.trim()];
    const milieu = [l.etiquette.trim(), l.vlans.length ? `VLAN ${[...l.vlans].sort((x, y) => x - y).join(', ')}` : ''].filter(Boolean).join(' · ');
    if (!ta && !tb && !milieu) return null;
    const etiquette = (t: string) => (t ? { l: largeurTexte(t, 'nom') * (11 / 12) + 8, h: 14 } : null);
    const p = placerPorts(cadre(a, s), cadre(b, s), etiquette(ta), etiquette(tb));
    const [ca, cb] = [centre(a, s), centre(b, s)];
    return (
      <g key={l.id}>
        <g data-ports={l.id}>
          {p.a && (
            <text className="uc-schema__port" x={r1(p.a.x)} y={r1(p.a.y + 4)} {...texteSurTrait}>
              {ta}
            </text>
          )}
          {p.b && (
            <text className="uc-schema__port" x={r1(p.b.x)} y={r1(p.b.y + 4)} {...texteSurTrait}>
              {tb}
            </text>
          )}
        </g>
        {milieu && (
          <text className="uc-schema__etiquette" data-etiquette={l.id} x={r1((ca.x + cb.x) / 2)} y={r1((ca.y + cb.y) / 2 + 4)} {...texteSurTrait} fill={c('texte-2')}>
            {milieu}
          </text>
        )}
      </g>
    );
  };

  const lg = legende(s, autour);
  return (
    <g className="uc-schema__dessin" fontFamily={c('police')}>
      {zones.map(({ z, r, dessin }) => !z ? dessin : (
        <g
          key={z.id}
          className="uc-schema__zone"
          data-zone={z.id}
          data-genre={z.genre}
          {...(editeur ? { tabIndex: 0, role: 'button', 'aria-label': `Zone ${z.nom || 'sans nom'}`, 'aria-current': choisi(z.id) } : {})}
        >
          <rect x={r.x} y={r.y} width={r.l} height={r.h} rx={6} fill={c(`schema-zone-${z.genre}-fond`)} stroke={c(`schema-zone-${z.genre}`)} strokeWidth={1} />
          {/* bandeau du titre, coins du haut arrondis comme la zone */}
          <path className="uc-schema__bandeau" d={`M${r.x} ${r.y + ZONE_BANDEAU}V${r.y + 6}Q${r.x} ${r.y} ${r.x + 6} ${r.y}H${r.x + r.l - 6}Q${r.x + r.l} ${r.y} ${r.x + r.l} ${r.y + 6}V${r.y + ZONE_BANDEAU}Z`} fill={c(`schema-zone-${z.genre}`)} />
          <text x={r.x + 10} y={r.y + 19} fill={c('sur-anthracite')} fontSize={12} fontWeight={600}>
            {z.nom}
          </text>
          {editeur && <rect className="uc-schema__coin" x={r.x + r.l - 14} y={r.y + r.h - 14} width={14} height={14} />}
        </g>
      ))}
      {/* les liaisons ordinaires sous les boîtes ; celles d'une machine virtuelle (dans son serveur) par-dessus les serveurs, jusqu'à sa petite boîte */}
      {traits}
      {s.liens.filter((l) => !versVm.has(l.a) && !versVm.has(l.b)).map(trait)}
      {libres.map((n) => boite(n, false))}
      {s.liens.filter((l) => versVm.has(l.a) || versVm.has(l.b)).map(trait)}
      {dansUnServeur.map((n) => boite(n, true))}
      {s.liens.map(ports)}
      {lg && (
        <g className="uc-schema__legende" transform={`translate(${lg.x} ${lg.y})`}>
          <rect width={lg.l} height={lg.h} rx={6} fill={c('fond')} stroke={c('bord')} strokeWidth={1} />
          <text x={LEGENDE.marge} y={20} fill={c('texte')} fontSize={12} fontWeight={600}>
            Légende
          </text>
          {lg.lignes.map((x, i) => {
            const y = LEGENDE.titre + i * LEGENDE.ligne + LEGENDE.ligne / 2;
            const xe = LEGENDE.marge;
            let echantillon;
            if (x.genre === 'lien') {
              const st = STYLES_LIEN[x.type];
              const ligne = { x1: xe, y1: y, x2: xe + LEGENDE.echantillon, y2: y };
              echantillon = (
                <>
                  <line {...ligne} stroke={c(st.couleur)} strokeWidth={st.epaisseur} strokeDasharray={st.tirets} />
                  {st.double && <line {...ligne} stroke={c('fond')} strokeWidth={st.epaisseur - 3} />}
                </>
              );
            } else if (x.genre === 'zone') {
              echantillon = <rect x={xe} y={y - 6} width={LEGENDE.echantillon} height={12} rx={2} fill={c(`schema-zone-${x.zone}-fond`)} stroke={c(`schema-zone-${x.zone}`)} strokeWidth={1} />;
            } else {
              echantillon = <rect x={xe + 8} y={y - 6} width={12} height={12} rx={2} fill={x.couleur ? c(`schema-vlan-${x.couleur}`) : c('fond-3')} stroke={x.couleur ? undefined : c('atone')} strokeWidth={x.couleur ? undefined : 1} />;
            }
            return (
              <g key={i} data-legende={x.genre}>
                {echantillon}
                <text x={xe + LEGENDE.echantillon + 8} y={y + 4} fill={c('texte-2')} fontSize={11}>
                  {x.texte}
                </text>
              </g>
            );
          })}
        </g>
      )}
    </g>
  );
}

/** Le schéma entier, autonome : cadré sur ce qui est dessiné (légende comprise), sur le fond du plan. Nul pour un schéma vide. */
export function SvgSchema({ schema: s, couleurs: c }: { schema: Schema; couleurs: Couleurs }) {
  const r = cadrage(s);
  if (!r) return null;
  return (
    <svg xmlns="http://www.w3.org/2000/svg" viewBox={`${r.x} ${r.y} ${r.l} ${r.h}`} width={r.l} height={r.h}>
      <rect x={r.x} y={r.y} width={r.l} height={r.h} fill={c('fond-2')} />
      <DessinSchema schema={s} couleurs={c} />
    </svg>
  );
}

// ---- export : image PNG (rubrique Schéma réseau) et insertion dans un document (audit)
/** Les jetons du dessin dans le thème clair, lus dans la feuille de la charte du document. */
function couleursClaires(): Couleurs {
  const sonde = document.createElement('div');
  sonde.setAttribute('data-uc-theme', 'clair');
  sonde.hidden = true;
  document.body.append(sonde);
  const lu = getComputedStyle(sonde);
  const valeurs = new Map(JETONS.map((j) => [j, lu.getPropertyValue(`--uc-${j}`).trim()]));
  sonde.remove();
  return (j) => valeurs.get(j) ?? '';
}

/** La police de l'interface, embarquée dans l'image (une image SVG ne lit aucune police de la page). */
async function polices(): Promise<string> {
  const regles: string[] = [];
  for (const feuille of [...document.styleSheets]) {
    let liste: CSSRule[];
    try {
      liste = [...feuille.cssRules];
    } catch {
      continue;
    }
    for (const regle of liste) {
      if (!(regle instanceof CSSFontFaceRule) || !/Manrope/.test(regle.style.getPropertyValue('font-family'))) continue;
      const source = /url\(["']?([^"')]+)["']?\)/.exec(regle.style.getPropertyValue('src'))?.[1];
      if (!source) continue;
      const fichier = await fetch(new URL(source, feuille.href ?? location.href)).then((r) => r.blob());
      const donnees = await new Promise<string>((fini, refus) => {
        const lecteur = new FileReader();
        lecteur.onload = () => fini(String(lecteur.result));
        lecteur.onerror = () => refus(lecteur.error);
        lecteur.readAsDataURL(fichier);
      });
      regles.push(regle.cssText.replace(/url\([^)]*\)/, `url("${donnees}")`));
    }
  }
  return regles.join('\n');
}

/** Le SVG autonome du schéma, en thème clair quel que soit le thème du poste, police embarquée. Schéma vide : chaîne vide. */
async function svgDuSchema(s: Schema): Promise<string> {
  if (!cadrage(s)) return '';
  const couleurs = couleursClaires();
  const hote = document.createElement('div');
  const racine = createRoot(hote);
  try {
    flushSync(() => racine.render(<SvgSchema schema={s} couleurs={couleurs} />));
    const svg = hote.querySelector('svg');
    if (!svg) return '';
    const police = await polices().catch(() => '');
    if (police) {
      const feuille = document.createElementNS('http://www.w3.org/2000/svg', 'style');
      feuille.textContent = police;
      svg.prepend(feuille);
    }
    return new XMLSerializer().serializeToString(svg);
  } finally {
    racine.unmount();
  }
}

/** L'image PNG du schéma, `echelle` fois sa taille (deux par défaut : nette à l'impression). */
export async function pngDuSchema(s: Schema, echelle = 2): Promise<Blob> {
  const svg = await svgDuSchema(s);
  if (!svg) throw new Error('le schéma est vide.');
  const adresse = URL.createObjectURL(new Blob([svg], { type: 'image/svg+xml' }));
  try {
    const image = new Image();
    image.src = adresse;
    await image.decode();
    const toile = document.createElement('canvas');
    [toile.width, toile.height] = [image.width * echelle, image.height * echelle];
    toile.getContext('2d')!.drawImage(image, 0, 0, toile.width, toile.height);
    const png = await new Promise<Blob | null>((fini) => toile.toBlob(fini, 'image/png'));
    if (!png) throw new Error("l'image n'a pas pu être fabriquée.");
    return png;
  } finally {
    URL.revokeObjectURL(adresse);
  }
}
