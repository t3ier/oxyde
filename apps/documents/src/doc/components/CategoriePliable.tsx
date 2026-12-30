import { useId, type JSX, type ReactNode } from 'react';
import { Icon } from './ui';

/**
 * Catégorie pliable commune (charte PLI-1) : ligne pleine largeur = bouton `aria-expanded`,
 * chevron, titre, compteur juste après le titre ; corps masqué quand la catégorie est pliée.
 * Composant contrôlé : l'état ouvert / fermé appartient à l'écran qui l'utilise.
 */
export function CategoriePliable({
  titre,
  compteur,
  ouverte,
  onBasculer,
  actions,
  id,
  className = '',
  children,
}: {
  titre: ReactNode;
  compteur?: ReactNode;
  ouverte: boolean;
  onBasculer: () => void;
  actions?: ReactNode;
  id?: string;
  className?: string;
  children: ReactNode;
}): JSX.Element {
  const auto = useId();
  const corps = id ?? `categorie-${auto.replace(/:/g, '')}`;
  return (
    <div className={`categorie cat-pliable${ouverte ? ' cat-pliable--ouverte' : ''} ${className}`.trim()}>
      <h4 className="categorie__titre cat-pliable__titre">
        <button type="button" className="cat-pliable__bascule" aria-expanded={ouverte} aria-controls={corps} onClick={onBasculer}>
          <Icon name={ouverte ? 'chevron-down' : 'chevron-right'} />
          <span>{titre}</span>
          {compteur !== undefined && compteur !== null && compteur !== false && <span className="uc-onglet__compteur uc-num">{compteur}</span>}
        </button>
        {actions}
      </h4>
      <div id={corps} hidden={!ouverte}>
        {children}
      </div>
    </div>
  );
}
