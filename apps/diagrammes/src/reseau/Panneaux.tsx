// Panneaux d'une page « Schéma réseau » : la liste des équipements (à gauche) et la fiche de ce
// qui est choisi (à droite) : équipement, liaison, zone, ou le schéma (VLAN, points à vérifier).
import { Icone } from '../../../documents/src/composants/Icone';
import {
  BADGES,
  COULEURS_VLAN,
  GENRES,
  GENRES_ZONE,
  TYPES_LIEN,
  ajouterVlan,
  ajusterZone,
  avertissements,
  basculerVlan,
  changerGenre,
  changerHote,
  changerVlan,
  changerZone,
  declarerVlan,
  membres,
  nomAffiche,
  numeroVlanLibre,
  retirerVlan,
  serveurs,
  hoteDe,
  type Genre,
  type GenreZone,
  type Lien,
  type Noeud,
  type TypeLien,
} from '../../../documents/src/schema';
import { supprimer } from './operations';
import type { EditeurReseau } from './ToileReseau';

export function PaletteReseau({ ajouter, zone }: { ajouter: (g: Genre) => void; zone: () => void }) {
  return (
    <aside className="palette" aria-label="Équipements">
      <h2 className="palette__entete">Équipements</h2>
      <div className="palette__liste">
        {GENRES.map((g) => (
          <button key={g.id} type="button" draggable onDragStart={(e) => e.dataTransfer.setData('text/genre', g.id)} onClick={() => ajouter(g.id)}>
            <Icone nom={g.icone} taille={16} />
            {g.libelle}
          </button>
        ))}
      </div>
      <h2 className="palette__entete">Plan</h2>
      <div className="palette__liste">
        <button type="button" onClick={zone}>
          <span className="palette__zone" aria-hidden="true" />
          Zone
        </button>
      </div>
    </aside>
  );
}

function Champ({ nom, valeur, ecrire, exemple, id }: { nom: string; valeur: string; ecrire: (v: string) => void; exemple?: string; id?: string }) {
  return (
    <label className="champ">
      {nom}
      <input id={id} type="text" autoComplete="off" spellCheck={false} placeholder={exemple} value={valeur} onChange={(e) => ecrire(e.target.value)} />
    </label>
  );
}

function Choix<T extends string>({ nom, valeur, liste, ecrire }: { nom: string; valeur: T; liste: { id: T; libelle: string }[]; ecrire: (v: T) => void }) {
  return (
    <label className="champ">
      {nom}
      <select value={valeur} onChange={(e) => ecrire(e.target.value as T)}>
        {liste.map((x) => (
          <option key={x.id} value={x.id}>{x.libelle}</option>
        ))}
      </select>
    </label>
  );
}

export function FicheReseau(p: EditeurReseau) {
  const s = p.schema;
  const choisis = [...p.selection];
  const seul = choisis.length === 1 ? choisis[0] : null;
  const noeud = s.noeuds.find((n) => n.id === seul);
  const lien = s.liens.find((l) => l.id === seul);
  const zone = s.zones.find((z) => z.id === seul);
  const changer = <T extends { id: string }>(liste: T[], id: string, champs: Partial<T>) => liste.map((x) => (x.id === id ? { ...x, ...champs } : x));
  const retirer = () => {
    p.modifier(supprimer(s, choisis));
    p.selectionner(new Set());
  };
  const boutonRetirer = (
    <button type="button" className="btn" onClick={retirer}>Supprimer</button>
  );

  /** Cases des VLAN déclarés (et de ceux cités sans l'être) ; « Nouveau VLAN » en déclare un et le coche. */
  const vlans = (valeur: number[], ecrire: (v: number[]) => void, declarer: (numero: number) => void) => (
    <fieldset>
      <legend>VLAN</legend>
      {[...new Set([...s.vlans.map((v) => v.numero), ...valeur])].sort((a, b) => a - b).map((n) => (
        <label key={n} className="case">
          <input type="checkbox" checked={valeur.includes(n)} onChange={() => ecrire(basculerVlan(valeur, n))} />
          <i className={`nuance nuance--${s.vlans.find((v) => v.numero === n)?.couleur ?? 0}`} />
          {n} {s.vlans.find((v) => v.numero === n)?.nom}
        </label>
      ))}
      <div className="boutons">
        <button type="button" className="btn" onClick={() => declarer(numeroVlanLibre(s))}>Nouveau VLAN</button>
      </div>
    </fieldset>
  );

  if (choisis.length > 1) {
    return (
      <aside className="reglages" aria-label="Fiche">
        <div className="fiche">
          <h2>{choisis.length} éléments choisis</h2>
          <p className="aide">Glissez-en un ou utilisez les flèches pour les déplacer ensemble. Ctrl + D les duplique.</p>
          <div className="boutons">{boutonRetirer}</div>
        </div>
      </aside>
    );
  }

  if (noeud) {
    const ecrire = (champs: Partial<Noeud>, etape?: string) => p.modifier({ ...s, noeuds: changer(s.noeuds, noeud.id, champs) }, etape && `${noeud.id}:${etape}`);
    const hote = hoteDe(s, noeud);
    return (
      <aside className="reglages" aria-label="Fiche">
        <div className="fiche">
          <h2>Équipement</h2>
          <Champ id="fiche-nom" nom="Nom" valeur={noeud.nom} ecrire={(nom) => ecrire({ nom }, 'nom')} />
          <Choix nom="Type" valeur={noeud.genre} liste={GENRES} ecrire={(g) => p.modifier(changerGenre(s, noeud.id, g))} />
          {noeud.genre === 'vm' && (
            <Choix nom="Tourne sur" valeur={hote?.id ?? ''} liste={[...serveurs(s).map((x) => ({ id: x.id, libelle: nomAffiche(x) })), { id: '', libelle: 'Aucun serveur' }]} ecrire={(h) => p.modifier(changerHote(s, noeud.id, h || null))} />
          )}
          {!hote && s.zones.length > 0 && (
            <Choix nom="Zone" valeur={noeud.zone ?? ''} liste={[{ id: '', libelle: 'Hors zone' }, ...s.zones.map((z) => ({ id: z.id, libelle: z.nom || 'Zone sans nom' }))]} ecrire={(z) => p.modifier(changerZone(s, noeud.id, z || null))} />
          )}
          <Champ nom="Rôle" valeur={noeud.role} ecrire={(role) => ecrire({ role }, 'role')} exemple="Cœur de réseau" />
          <Champ nom="Modèle" valeur={noeud.modele} ecrire={(modele) => ecrire({ modele }, 'modele')} />
          <Champ nom="Adresse IP" valeur={noeud.ip} ecrire={(ip) => ecrire({ ip }, 'ip')} exemple="192.168.1.1" />
          <Champ nom="Adresse MAC" valeur={noeud.mac} ecrire={(mac) => ecrire({ mac }, 'mac')} />
          {vlans(noeud.vlans, (v) => ecrire({ vlans: v }), (numero) => {
            const suite = declarerVlan(s, numero, '');
            p.modifier({ ...suite, noeuds: changer(suite.noeuds, noeud.id, { vlans: basculerVlan(noeud.vlans, numero) }) });
          })}
          <fieldset>
            <legend>Rôles réseau</legend>
            {BADGES.map((b) => (
              <label key={b.id} className="case">
                <input type="checkbox" checked={noeud.badges.includes(b.id)} onChange={() => ecrire({ badges: BADGES.map((x) => x.id).filter((x) => (x === b.id) !== noeud.badges.includes(x)) })} />
                {b.libelle}
              </label>
            ))}
          </fieldset>
          <div className="boutons">
            <button type="button" className="btn" onClick={() => p.lier(noeud.id)}>Lier</button>
            {boutonRetirer}
          </div>
        </div>
      </aside>
    );
  }

  if (lien) {
    const ecrire = (champs: Partial<Lien>, etape?: string) => p.modifier({ ...s, liens: changer(s.liens, lien.id, champs) }, etape && `${lien.id}:${etape}`);
    const nom = (id: string) => {
      const n = s.noeuds.find((x) => x.id === id);
      return n ? nomAffiche(n) : '?';
    };
    return (
      <aside className="reglages" aria-label="Fiche">
        <div className="fiche">
          <h2>Liaison</h2>
          <Choix<TypeLien> nom="Type" valeur={lien.type} liste={TYPES_LIEN} ecrire={(type) => ecrire({ type })} />
          <Champ nom={`Port sur ${nom(lien.a)}`} valeur={lien.portA} ecrire={(portA) => ecrire({ portA }, 'portA')} exemple="1" />
          <Champ nom={`Port sur ${nom(lien.b)}`} valeur={lien.portB} ecrire={(portB) => ecrire({ portB }, 'portB')} exemple="24" />
          <Champ nom="Étiquette" valeur={lien.etiquette} ecrire={(etiquette) => ecrire({ etiquette }, 'etiquette')} exemple="1 Gbit/s" />
          {vlans(lien.vlans, (v) => ecrire({ vlans: v }), (numero) => {
            const suite = declarerVlan(s, numero, '');
            p.modifier({ ...suite, liens: changer(suite.liens, lien.id, { vlans: basculerVlan(lien.vlans, numero) }) });
          })}
          <div className="boutons">{boutonRetirer}</div>
        </div>
      </aside>
    );
  }

  if (zone) {
    return (
      <aside className="reglages" aria-label="Fiche">
        <div className="fiche">
          <h2>Zone</h2>
          <Champ id="fiche-nom" nom="Nom" valeur={zone.nom} ecrire={(nom) => p.modifier({ ...s, zones: changer(s.zones, zone.id, { nom }) }, `${zone.id}:nom`)} exemple="Siège, LAN, DMZ…" />
          <Choix<GenreZone> nom="Nature" valeur={zone.genre} liste={GENRES_ZONE} ecrire={(genre) => p.modifier({ ...s, zones: changer(s.zones, zone.id, { genre }) })} />
          <p className="aide">Glissez son titre pour la déplacer avec son contenu, son coin bas droit pour l'agrandir.</p>
          <div className="boutons">
            <button type="button" className="btn" disabled={!membres(s, zone.id).length} onClick={() => p.modifier(ajusterZone(s, zone.id))}>Ajuster au contenu</button>
            {boutonRetirer}
          </div>
        </div>
      </aside>
    );
  }

  const points = avertissements(s);
  return (
    <aside className="reglages" aria-label="Fiche">
      <div className="fiche">
        <h2>VLAN</h2>
        {s.vlans.map((v) => (
          <div key={v.id} className="vlan">
            <i className={`nuance nuance--${v.couleur}`} />
            <input
              key={`${v.id}:${v.numero}`}
              type="number"
              min={1}
              max={4094}
              aria-label="Numéro du VLAN"
              defaultValue={v.numero}
              // pris en compte à la sortie du champ : chaque frappe renuméroterait les équipements au passage
              onBlur={(e) => {
                const numero = Number(e.target.value);
                if (Number.isInteger(numero) && numero >= 1 && numero <= 4094 && !s.vlans.some((x) => x.numero === numero)) p.modifier(changerVlan(s, v.id, { numero }));
                else e.target.value = String(v.numero);
              }}
              onKeyDown={(e) => e.key === 'Enter' && e.currentTarget.blur()}
            />
            <input type="text" aria-label={`Nom du VLAN ${v.numero}`} placeholder="Nom" value={v.nom} onChange={(e) => p.modifier(changerVlan(s, v.id, { nom: e.target.value }), `${v.id}:nom`)} />
            <select aria-label={`Couleur du VLAN ${v.numero}`} value={v.couleur} onChange={(e) => p.modifier(changerVlan(s, v.id, { couleur: Number(e.target.value) }))}>
              {COULEURS_VLAN.map((c, i) => (
                <option key={c} value={i + 1}>{c}</option>
              ))}
            </select>
            <button type="button" className="btn" aria-label={`Supprimer le VLAN ${v.numero}`} onClick={() => p.modifier(retirerVlan(s, v.id))}>×</button>
          </div>
        ))}
        <div className="boutons">
          <button type="button" className="btn" onClick={() => p.modifier(ajouterVlan(s))}>Ajouter un VLAN</button>
        </div>
      </div>
      {points.length > 0 && (
        <div className="fiche">
          <h2>Points à vérifier ({points.length})</h2>
          {points.map((x) => (
            <button key={x.cle} type="button" className="point" onClick={() => !x.cible.startsWith('vlan:') && p.selectionner(new Set([x.cible]))}>{x.texte}</button>
          ))}
        </div>
      )}
      <p className="aide">Clic droit : lier, renommer, supprimer. Molette : défiler. Ctrl + molette : zoomer. Espace + glisser : déplacer la vue.</p>
    </aside>
  );
}
