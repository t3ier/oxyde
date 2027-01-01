// La fiche de ce qui est choisi (à droite) : une forme, une liaison, un élément du schéma réseau ou
// plusieurs à la fois ; sans rien de choisi, le schéma de la page.
import type { Schema } from '../../documents/src/schema';
import { Champ, FicheReseau } from './FicheReseau';
import { gabarit } from './formes';
import { alignables, type Alignement, type Forme, type Lien, type Page } from './modele';

export interface Actions {
  /** Une suite de même `cle` (frappes) ne s'annule qu'une fois. */
  formes: (patch: Partial<Forme>, cle?: string) => void;
  liens: (patch: Partial<Lien>, cle?: string) => void;
  /** Ce que formes et liaisons ont en commun. */
  traits: (patch: Partial<Pick<Forme, 'trait' | 'epaisseur' | 'tirets'>>) => void;
  aligner: (a: Alignement) => void;
  empiler: (devant: boolean) => void;
  grouper: (oui: boolean) => void;
  zone: () => void;
  lier: (id: string) => void;
  dupliquer: () => void;
  supprimer: () => void;
}

/** Couleurs proposées : celles du schéma réseau, qui suivent le thème. */
const VIVES: [string, string][] = [['schema-vlan-1', 'bleu'], ['schema-vlan-2', 'vert'], ['schema-vlan-3', 'violet'], ['schema-vlan-4', 'rouge'], ['schema-vlan-5', 'sarcelle'], ['schema-vlan-6', 'brun'], ['schema-vlan-7', 'rose'], ['schema-vlan-8', 'ardoise']];
const FONDS: [string, string][] = [['', 'aucun'], ['fond', 'ordinaire'], ['fond-3', 'gris'], ['schema-zone-lan-fond', 'bleu pâle'], ['schema-zone-serveurs-fond', 'sarcelle pâle'], ['schema-zone-dmz-fond', 'rouge pâle'], ['schema-zone-invites-fond', 'violet pâle'], ['schema-zone-gestion-fond', 'brun pâle'], ...VIVES];
const TRAITS: [string, string][] = [['', 'aucun'], ['bord', 'ordinaire'], ['schema-lien', 'gris'], ['texte', 'noir'], ...VIVES];
const ENCRES: [string, string][] = [['texte', 'ordinaire'], ['texte-2', 'gris'], ['sur-anthracite', 'clair'], ...VIVES];
const PLEINS = new Set(VIVES.map(([c]) => c));

/** Le fond choisi, avec une encre qui s'y lit tant que l'utilisateur n'en a pas pris une autre. */
export const avecFond = (fond: string, encre: string): Partial<Forme> => {
  if (PLEINS.has(fond)) return { fond, encre: encre === 'texte' || encre === 'texte-2' ? 'sur-anthracite' : encre };
  return { fond, encre: encre === 'sur-anthracite' ? 'texte' : encre };
};

function Couleurs({ nom, liste, valeur, choisir }: { nom: string; liste: [string, string][]; valeur: string; choisir: (c: string) => void }) {
  return (
    <fieldset>
      <legend>{nom}</legend>
      <div className="couleurs">
        {liste.map(([c, libelle]) => (
          <button key={c} type="button" aria-label={`${nom} : ${libelle}`} aria-pressed={c === valeur} onClick={() => choisir(c)}>
            <svg viewBox="0 0 18 18">{c ? <rect width="18" height="18" fill={`var(--uc-${c})`} /> : <path d="M0 18L18 0" stroke="currentColor" />}</svg>
          </button>
        ))}
      </div>
    </fieldset>
  );
}

const ALIGNEMENTS: [Alignement, string][] = [['gauche', 'Gauche'], ['centre', 'Centre'], ['droite', 'Droite'], ['haut', 'Haut'], ['milieu', 'Milieu'], ['bas', 'Bas'], ['repartir-h', 'Répartir ↔'], ['repartir-v', 'Répartir ↕']];
const ordonnees = (n: number, liste: number[]) => [...new Set([...liste, n])].sort((a, b) => a - b);

export function Fiche({ page, selection, montrer, modifierSchema, ajuster, actions }: {
  page: Page;
  selection: Set<string>;
  montrer: (id: string) => void;
  modifierSchema: (s: Schema, etape?: string) => void;
  ajuster: (zone: string) => void;
  actions: Actions;
}) {
  const formes = page.formes.filter((f) => selection.has(f.id));
  const liens = page.liens.filter((l) => selection.has(l.id));
  const plusieurs = selection.size > 1;
  if (!plusieurs && !formes.length && !liens.length) {
    return (
      <FicheReseau
        page={page}
        selection={selection}
        selectionner={(s) => montrer([...s][0])}
        modifier={modifierSchema}
        lierDepuis={actions.lier}
        ajuster={ajuster}
        dupliquer={actions.dupliquer}
        supprimer={actions.supprimer}
      />
    );
  }
  const f = formes[0];
  const l = liens[0];
  const trait = f ?? l;
  const infos = plusieurs ? undefined : trait.infos;
  return (
    <aside className="reglages" aria-label="Fiche">
      <div className="fiche">
        <h2>{plusieurs ? `${selection.size} éléments choisis` : f ? gabarit(f.type).nom : 'Liaison'}</h2>
        {!plusieurs && f && (
          <label className="champ">
            Texte
            <textarea rows={3} spellCheck={false} value={f.texte} onChange={(e) => actions.formes({ texte: e.target.value }, `${f.id}:texte`)} />
          </label>
        )}
        {!plusieurs && l && <Champ nom="Étiquette" valeur={l.texte} ecrire={(texte) => actions.liens({ texte }, `${l.id}:texte`)} />}
        <div className="boutons">
          {!plusieurs && f && <button type="button" className="btn" onClick={() => actions.lier(f.id)}>Lier</button>}
          {plusieurs && <button type="button" className="btn" onClick={actions.zone}>Entourer d'une zone</button>}
          {(plusieurs || f) && <button type="button" className="btn" onClick={actions.dupliquer}>Dupliquer</button>}
          <button type="button" className="btn" onClick={actions.supprimer}>Supprimer</button>
        </div>
      </div>
      {plusieurs && alignables(page, selection).length > 1 && (
        <fieldset>
          <legend>Aligner</legend>
          <div className="boutons">
            {ALIGNEMENTS.map(([a, nom]) => (
              <button key={a} type="button" className="btn" onClick={() => actions.aligner(a)}>{nom}</button>
            ))}
          </div>
        </fieldset>
      )}
      {f && <Couleurs nom="Fond" liste={FONDS} valeur={f.fond} choisir={(fond) => actions.formes(avecFond(fond, f.encre))} />}
      {trait && (
        <>
          <Couleurs nom="Trait" liste={TRAITS} valeur={trait.trait} choisir={(c) => actions.traits({ trait: c })} />
          <div className="fiche">
            <label>
              Épaisseur
              <select value={trait.epaisseur} onChange={(e) => actions.traits({ epaisseur: Number(e.target.value) })}>
                {ordonnees(trait.epaisseur, [1, 1.5, 2, 2.5, 3, 4, 6]).map((n) => (
                  <option key={n} value={n}>{String(n).replace('.', ',')}</option>
                ))}
              </select>
            </label>
            <label className="case">
              <input type="checkbox" checked={trait.tirets} onChange={(e) => actions.traits({ tirets: e.target.checked })} /> Pointillés
            </label>
            {l && (
              <>
                <label>
                  Tracé
                  <select value={l.route} onChange={(e) => actions.liens({ route: e.target.value as Lien['route'] })}>
                    <option value="angle">À angles droits</option>
                    <option value="droit">Droit</option>
                  </select>
                </label>
                <label className="case">
                  <input type="checkbox" checked={l.debut === 'fleche'} onChange={(e) => actions.liens({ debut: e.target.checked ? 'fleche' : 'aucune' })} /> Flèche au départ
                </label>
                <label className="case">
                  <input type="checkbox" checked={l.fin === 'fleche'} onChange={(e) => actions.liens({ fin: e.target.checked ? 'fleche' : 'aucune' })} /> Flèche à l'arrivée
                </label>
              </>
            )}
          </div>
        </>
      )}
      {f && (
        <>
          <Couleurs nom="Couleur du texte" liste={ENCRES} valeur={f.encre} choisir={(encre) => actions.formes({ encre })} />
          <div className="fiche">
            <label>
              Taille du texte
              <select value={f.corps} onChange={(e) => actions.formes({ corps: Number(e.target.value) })}>
                {ordonnees(f.corps, [10, 11, 12, 13, 14, 16, 18, 24, 32, 48]).map((n) => (
                  <option key={n} value={n}>{n}</option>
                ))}
              </select>
            </label>
            <div className="boutons">
              <button type="button" className="btn" onClick={() => actions.empiler(true)}>Premier plan</button>
              <button type="button" className="btn" onClick={() => actions.empiler(false)}>Arrière-plan</button>
              {formes.length > 1 && <button type="button" className="btn" onClick={() => actions.grouper(true)}>Grouper</button>}
              {formes.some((x) => x.groupe) && <button type="button" className="btn" onClick={() => actions.grouper(false)}>Dégrouper</button>}
            </div>
          </div>
        </>
      )}
      {infos && Object.keys(infos).length > 0 && (
        <dl>
          {Object.entries(infos).map(([k, v]) => (
            <div key={k}>
              <dt>{k}</dt>
              <dd>{v}</dd>
            </div>
          ))}
        </dl>
      )}
    </aside>
  );
}
