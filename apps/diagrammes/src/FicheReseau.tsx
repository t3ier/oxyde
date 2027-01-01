// La fiche d'un élément du schéma réseau : équipement, liaison ou zone ; et, sans rien de choisi, les
// VLAN de la page.
import { Icone } from '../../documents/src/composants/Icone';
import {
  BADGES,
  COULEURS_VLAN,
  GENRES,
  GENRES_ZONE,
  NUANCIER,
  TYPES_LIEN,
  ajouterVlan,
  basculerVlan,
  changerGenre,
  changerHote,
  changerVlan,
  changerZone,
  declarerVlan,
  nomAffiche,
  numeroVlanLibre,
  retirerVlan,
  serveurs,
  hoteDe,
  type Genre,
  type GenreZone,
  type Lien,
  type Noeud,
  type Schema,
  type TypeLien,
} from '../../documents/src/schema';
import type { Page } from './modele';
import { useDeroulant } from './panneaux';

export interface EditeurReseau {
  page: Page;
  selection: Set<string>;
  /** Change le schéma de la page ; une suite de même `etape` ne s'annule qu'une fois. */
  modifier: (s: Schema, etape?: string) => void;
  lierDepuis: (id: string) => void;
  ajuster: (zone: string) => void;
  dupliquer: () => void;
  supprimer: () => void;
}

export function Champ({ nom, valeur, ecrire, exemple, id }: { nom: string; valeur: string; ecrire: (v: string) => void; exemple?: string; id?: string }) {
  return (
    <label className="champ">
      {nom}
      <input id={id} type="text" autoComplete="off" spellCheck={false} placeholder={exemple} value={valeur} onChange={(e) => ecrire(e.target.value)} />
    </label>
  );
}

export function Choix<T extends string>({ nom, valeur, liste, ecrire }: { nom: string; valeur: T; liste: { id: T; libelle: string }[]; ecrire: (v: T) => void }) {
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

/** La pastille d'un VLAN : elle ouvre la palette des couleurs proposées. */
function Nuancier({ nom, valeur, choisir }: { nom: string; valeur: number; choisir: (couleur: number) => void }) {
  const [ouvert, boite, setOuvert] = useDeroulant();
  return (
    <div className="nuancier" ref={boite}>
      <button type="button" className={`nuance nuance--${valeur}`} aria-label={`${nom} : ${COULEURS_VLAN[valeur - 1]}`} aria-haspopup="true" aria-expanded={ouvert} onClick={() => setOuvert(!ouvert)} />
      {ouvert && (
        <div className="nuancier__liste couleurs" role="group" aria-label={nom}>
          {NUANCIER.map((n) => (
            <button key={n} type="button" aria-label={COULEURS_VLAN[n - 1]} aria-pressed={n === valeur} onClick={() => { setOuvert(false); choisir(n); }}>
              <svg viewBox="0 0 18 18"><rect width="18" height="18" fill={`var(--uc-schema-vlan-${n})`} /></svg>
            </button>
          ))}
        </div>
      )}
    </div>
  );
}

export function FicheReseau(p: EditeurReseau) {
  const s = p.page.schema;
  const choisis = [...p.selection];
  const seul = choisis.length === 1 ? choisis[0] : null;
  const noeud = s.noeuds.find((n) => n.id === seul);
  const lien = s.liens.find((l) => l.id === seul);
  const zone = s.zones.find((z) => z.id === seul);
  const changer = <T extends { id: string }>(liste: T[], id: string, champs: Partial<T>) => liste.map((x) => (x.id === id ? { ...x, ...champs } : x));
  const boutons = (
    <>
      <button type="button" className="btn" onClick={p.dupliquer}>Dupliquer</button>
      <button type="button" className="btn" onClick={p.supprimer}>Supprimer</button>
    </>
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
            <button type="button" className="btn" onClick={() => p.lierDepuis(noeud.id)}>Lier</button>
            {boutons}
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
          <Champ id="fiche-nom" nom="Étiquette" valeur={lien.etiquette} ecrire={(etiquette) => ecrire({ etiquette }, 'etiquette')} exemple="1 Gbit/s" />
          {vlans(lien.vlans, (v) => ecrire({ vlans: v }), (numero) => {
            const suite = declarerVlan(s, numero, '');
            p.modifier({ ...suite, liens: changer(suite.liens, lien.id, { vlans: basculerVlan(lien.vlans, numero) }) });
          })}
          <div className="boutons">
            <button type="button" className="btn" onClick={p.supprimer}>Supprimer</button>
          </div>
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
            <button type="button" className="btn" onClick={() => p.ajuster(zone.id)}>Ajuster au contenu</button>
            {boutons}
          </div>
        </div>
      </aside>
    );
  }

  return (
    <aside className="reglages" aria-label="Fiche">
      {(s.noeuds.length > 0 || s.vlans.length > 0) && <div className="fiche">
        <h2>VLAN</h2>
        {s.vlans.map((v) => (
          <div key={v.id} className="vlan">
            <Nuancier nom={`Couleur du VLAN ${v.numero}`} valeur={v.couleur} choisir={(couleur) => p.modifier(changerVlan(s, v.id, { couleur }))} />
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
            <button type="button" className="btn" aria-label={`Supprimer le VLAN ${v.numero}`} onClick={() => p.modifier(retirerVlan(s, v.id))}>×</button>
          </div>
        ))}
        <div className="boutons">
          <button type="button" className="btn" onClick={() => p.modifier(ajouterVlan(s))}>Ajouter un VLAN</button>
        </div>
      </div>}
      <p className="aide">Pour relier deux éléments, tirez un point bleu de l'un jusqu'à l'autre.</p>
      <p className="aide">Double-clic : écrire ou renommer. Clic droit : lier, dupliquer, supprimer. Molette : défiler. Ctrl + molette : zoomer. Espace + glisser : déplacer la vue.</p>
    </aside>
  );
}
