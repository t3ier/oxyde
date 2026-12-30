// Panneaux de l'éditeur : la palette des formes (à gauche) et les réglages de la sélection (à droite).
import { memo, useState } from 'react';

import { BIBLIOTHEQUES, nouvelleForme, type Gabarit } from './formes';
import type { Alignement, Forme, Lien } from './modele';
import { mesureSimple, svgForme } from './rendu';

const Vignette = memo(function Vignette({ g }: { g: Gabarit }) {
  const f = { ...nouvelleForme(g.type, 'v', 0, 0), texte: g.type === 'texte' ? 'Abc' : '', corps: 24, epaisseur: 2.5 };
  return <svg viewBox={`-4 -4 ${g.l + 8} ${g.h + 8}`} dangerouslySetInnerHTML={{ __html: svgForme(f, mesureSimple) }} />;
});

export function Palette({ ajouter }: { ajouter: (type: string) => void }) {
  const [fermees, setFermees] = useState<Set<string>>(() => new Set(['Organisation', 'Plan']));
  return (
    <aside className="palette" aria-label="Formes">
      {BIBLIOTHEQUES.map((b) => (
        <section key={b.nom}>
          <button
            type="button"
            className="palette__titre"
            aria-expanded={!fermees.has(b.nom)}
            onClick={() => setFermees((s) => (s.has(b.nom) ? new Set([...s].filter((n) => n !== b.nom)) : new Set([...s, b.nom])))}
          >
            {b.nom}
          </button>
          {!fermees.has(b.nom) && (
            <div className="palette__formes">
              {b.formes.map((g) => (
                <button key={g.type} type="button" draggable onDragStart={(e) => e.dataTransfer.setData('text/forme', g.type)} onClick={() => ajouter(g.type)}>
                  <Vignette g={g} />
                  <span>{g.nom}</span>
                </button>
              ))}
            </div>
          )}
        </section>
      ))}
    </aside>
  );
}

const FONDS = ['', '#ffffff', '#f4f6ff', '#dde3ff', '#d9f2e3', '#fff3b0', '#ffe0cc', '#ffd9d6', '#e3e6ee', '#3b55e6', '#3a3f4b'];
const TRAITS = ['', '#1b1e25', '#3a3f4b', '#8a8f9c', '#3b55e6', '#1a7f4b', '#c2571a', '#c0392b', '#6b3fa0', '#1f7a8c'];
const ENCRES = ['#1b1e25', '#ffffff', '#646973', '#3b55e6', '#1a7f4b', '#c0392b'];

function Couleurs({ nom, liste, valeur, choisir }: { nom: string; liste: string[]; valeur: string; choisir: (c: string) => void }) {
  return (
    <fieldset>
      <legend>{nom}</legend>
      <div className="couleurs">
        {liste.map((c) => (
          <button key={c} type="button" aria-label={`${nom} : ${c || 'aucune'}`} aria-pressed={c === valeur} onClick={() => choisir(c)}>
            <svg viewBox="0 0 18 18">{c ? <rect width="18" height="18" fill={c} /> : <path d="M0 18L18 0" stroke="currentColor" />}</svg>
          </button>
        ))}
      </div>
    </fieldset>
  );
}

const ALIGNEMENTS: [Alignement, string][] = [['gauche', 'Gauche'], ['centre', 'Centre'], ['droite', 'Droite'], ['haut', 'Haut'], ['milieu', 'Milieu'], ['bas', 'Bas'], ['repartir-h', 'Répartir ↔'], ['repartir-v', 'Répartir ↕']];

export interface Actions {
  formes: (patch: Partial<Forme>) => void;
  liens: (patch: Partial<Lien>) => void;
  aligner: (a: Alignement) => void;
  empiler: (devant: boolean) => void;
  grouper: (oui: boolean) => void;
  dupliquer: () => void;
  supprimer: () => void;
}

export function Reglages({ formes, liens, actions }: { formes: Forme[]; liens: Lien[]; actions: Actions }) {
  const f = formes[0];
  const l = liens[0];
  if (!f && !l) {
    return (
      <aside className="reglages">
        <p className="aide">Glissez une forme sur la page, ou cliquez-la dans la liste.</p>
        <p className="aide">Pour relier deux formes, tirez un point bleu de l'une jusqu'à l'autre.</p>
        <p className="aide">Double-clic : écrire. Molette : défiler. Ctrl + molette : zoomer. Espace + glisser : déplacer la vue.</p>
      </aside>
    );
  }
  const trait = f ?? l;
  const poser = (patch: { trait?: string; epaisseur?: number; tirets?: boolean }) => {
    if (f) actions.formes(patch);
    if (l) actions.liens(patch);
  };
  const infos = formes.length + liens.length === 1 ? (f?.infos ?? l?.infos) : undefined;
  return (
    <aside className="reglages" aria-label="Réglages de la sélection">
      {f && <Couleurs nom="Fond" liste={FONDS} valeur={f.fond} choisir={(fond) => actions.formes({ fond })} />}
      <Couleurs nom="Trait" liste={TRAITS} valeur={trait.trait} choisir={(c) => poser({ trait: c })} />
      <label>
        Épaisseur
        <select value={trait.epaisseur} onChange={(e) => poser({ epaisseur: Number(e.target.value) })}>
          {[1, 1.5, 2, 2.5, 3, 4, 6].map((n) => (
            <option key={n} value={n}>{n}</option>
          ))}
        </select>
      </label>
      <label className="case">
        <input type="checkbox" checked={trait.tirets} onChange={(e) => poser({ tirets: e.target.checked })} /> Pointillés
      </label>
      {f && (
        <>
          <Couleurs nom="Texte" liste={ENCRES} valeur={f.encre} choisir={(encre) => actions.formes({ encre })} />
          <label>
            Taille du texte
            <select value={f.corps} onChange={(e) => actions.formes({ corps: Number(e.target.value) })}>
              {[10, 11, 12, 13, 14, 16, 18, 24, 32, 48].map((n) => (
                <option key={n} value={n}>{n}</option>
              ))}
            </select>
          </label>
        </>
      )}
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
      {formes.length > 1 && (
        <fieldset>
          <legend>Aligner</legend>
          <div className="boutons">
            {ALIGNEMENTS.map(([a, nom]) => (
              <button key={a} type="button" className="btn" onClick={() => actions.aligner(a)}>{nom}</button>
            ))}
          </div>
        </fieldset>
      )}
      <div className="boutons">
        {f && <button type="button" className="btn" onClick={() => actions.empiler(true)}>Premier plan</button>}
        {f && <button type="button" className="btn" onClick={() => actions.empiler(false)}>Arrière-plan</button>}
        {formes.length > 1 && <button type="button" className="btn" onClick={() => actions.grouper(true)}>Grouper</button>}
        {formes.some((x) => x.groupe) && <button type="button" className="btn" onClick={() => actions.grouper(false)}>Dégrouper</button>}
        <button type="button" className="btn" onClick={actions.dupliquer}>Dupliquer</button>
        <button type="button" className="btn" onClick={actions.supprimer}>Supprimer</button>
      </div>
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
