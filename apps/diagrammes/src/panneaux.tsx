// La liste de gauche : équipements, zone et formes, dans une seule palette ; et le menu déroulant.
import { memo, useEffect, useRef, useState, type ReactNode } from 'react';

import { Icone } from '../../documents/src/composants/Icone';
import { GENRES, type Genre } from '../../documents/src/schema';
import { BIBLIOTHEQUES, type Gabarit } from './formes';

/** Ouverture d'une liste déroulante, refermée par un clic ailleurs ou Échap. */
export function useDeroulant() {
  const [ouvert, setOuvert] = useState(false);
  const boite = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!ouvert) return;
    const fermer = (e: Event) => !boite.current?.contains(e.target as Node) && setOuvert(false);
    const echap = (e: KeyboardEvent) => e.key === 'Escape' && setOuvert(false);
    window.addEventListener('pointerdown', fermer);
    window.addEventListener('keydown', echap);
    return () => {
      window.removeEventListener('pointerdown', fermer);
      window.removeEventListener('keydown', echap);
    };
  }, [ouvert]);
  return [ouvert, boite, setOuvert] as const;
}

/** Bouton qui déroule une courte liste d'actions. */
export function Menu({ titre, bouton, choix, principal }: { titre: string; bouton: ReactNode; choix: { nom: string; faire: () => void }[]; principal?: boolean }) {
  const [ouvert, boite, setOuvert] = useDeroulant();
  return (
    <div className="menu" ref={boite}>
      <button type="button" className={principal ? 'outil outil--principal' : 'outil'} aria-label={titre} aria-haspopup="menu" aria-expanded={ouvert} onClick={() => setOuvert(!ouvert)}>
        {bouton}
      </button>
      {ouvert && (
        <div className="menu__liste" role="menu">
          {choix.map((c) => (
            <button key={c.nom} type="button" role="menuitem" onClick={() => { setOuvert(false); c.faire(); }}>{c.nom}</button>
          ))}
        </div>
      )}
    </div>
  );
}

/** Le contour d'une forme, à la taille et au trait des icônes d'équipement. */
const Vignette = memo(function Vignette({ g }: { g: Gabarit }) {
  if (g.type === 'texte') return <svg className="vignette" viewBox="0 0 24 24" aria-hidden="true"><path d="M5 6h14M12 6v13" /></svg>;
  if (g.symbole) return <svg className="vignette" viewBox="0 0 24 24" aria-hidden="true" dangerouslySetInnerHTML={{ __html: g.symbole }} />;
  const c = Math.max(g.l, g.h);
  const m = c / 12;
  return <svg className="vignette" viewBox={`${(g.l - c) / 2 - m} ${(g.h - c) / 2 - m} ${c + 2 * m} ${c + 2 * m}`} aria-hidden="true" dangerouslySetInnerHTML={{ __html: g.trace(g.l, g.h) }} />;
});

const simple = (t: string) => t.normalize('NFD').replace(/[\u0300-\u036f]/g, '').toLowerCase();

export function Palette({ equipement, zone, forme }: { equipement: (g: Genre) => void; zone: () => void; forme: (type: string) => void }) {
  const [fermees, setFermees] = useState<Set<string>>(() => new Set(['Organisation', 'Plan']));
  const [cherche, setCherche] = useState('');
  const ligne = (cle: string, nom: string, icone: ReactNode, faire: () => void, type?: string) => ({
    nom,
    rendu: (
      <button key={cle} type="button" draggable={!!type} onDragStart={(e) => type && e.dataTransfer.setData(type, cle)} onClick={faire}>
        {icone}
        {nom}
      </button>
    ),
  });
  const groupes = [
    {
      nom: 'Équipements',
      lignes: [
        ...GENRES.map((g) => ligne(g.id, g.libelle, <Icone nom={g.icone} taille={16} />, () => equipement(g.id), 'text/genre')),
        ligne('zone', 'Zone', <span className="palette__zone" aria-hidden="true" />, zone),
      ],
    },
    // les équipements des anciens fichiers sont ceux du schéma ; le cadre y est la zone
    ...BIBLIOTHEQUES.filter((b) => b.nom !== 'Réseau').map((b) => ({
      nom: b.nom,
      lignes: b.formes.filter((g) => g.type !== 'zone').map((g) => ligne(g.type, g.nom, <Vignette g={g} />, () => forme(g.type), 'text/forme')),
    })),
  ]
    .map((b) => ({ ...b, lignes: b.lignes.filter((x) => simple(x.nom).includes(simple(cherche.trim()))) }))
    .filter((b) => b.lignes.length);
  return (
    <aside className="palette" aria-label="Éléments à ajouter">
      <input type="search" className="palette__cherche" placeholder="Rechercher" aria-label="Rechercher un élément" value={cherche} onChange={(e) => setCherche(e.target.value)} />
      {!groupes.length && <p className="aide">Aucun élément de ce nom.</p>}
      {groupes.map((b) => {
        const ouvert = !!cherche.trim() || !fermees.has(b.nom);
        return (
          <section key={b.nom}>
            <button type="button" className="palette__titre" aria-expanded={ouvert} onClick={() => setFermees((s) => (s.has(b.nom) ? new Set([...s].filter((n) => n !== b.nom)) : new Set([...s, b.nom])))}>
              {b.nom}
            </button>
            {ouvert && <div className="palette__liste">{b.lignes.map((x) => x.rendu)}</div>}
          </section>
        );
      })}
    </aside>
  );
}
