import { Component, type ErrorInfo, type ReactNode } from 'react';
import { Icon } from './ui';

interface Props {
  children: ReactNode;
  /** l'erreur est oubliée quand cette valeur change (autre page, autre étape, annulation) */
  cle?: string | number;
  /** message posé au-dessus de l'écran (fenêtres modales) plutôt qu'à la place de la partie fautive */
  flottante?: boolean;
}

interface Etat {
  erreur: Error | null;
}

/**
 * Filet de sécurité : une erreur dans une partie de l'écran n'efface plus toute l'application.
 * La partie fautive est remplacée par un message ; la barre du haut, Ctrl+S et la fermeture par
 * la croix restent disponibles, l'audit en mémoire n'est pas touché.
 */
export class Garde extends Component<Props, Etat> {
  state: Etat = { erreur: null };

  static getDerivedStateFromError(erreur: unknown): Etat {
    return { erreur: erreur instanceof Error ? erreur : new Error(String(erreur)) };
  }

  componentDidCatch(erreur: unknown, info: ErrorInfo): void {
    console.error("Partie de l'écran non affichée :", erreur, info.componentStack ?? '');
  }

  componentDidUpdate(avant: Props): void {
    if (this.state.erreur && avant.cle !== this.props.cle) this.setState({ erreur: null });
  }

  render(): ReactNode {
    const { erreur } = this.state;
    if (!erreur) return this.props.children;
    return (
      <div className={`garde uc-alerte uc-alerte--erreur${this.props.flottante ? ' garde--flottante' : ''}`} role="alert">
        <Icon name="error" />
        <div className="uc-alerte__contenu">
          <p className="uc-alerte__texte">
            Cette partie de l'écran n'a pas pu s'afficher : {erreur.message || 'erreur inconnue'}. Vos modifications sont conservées : enregistrez (Ctrl+S) puis revenez à l'accueil.
          </p>
          <button type="button" className="uc-btn uc-btn--secondaire uc-btn--petit garde__action" onClick={() => this.setState({ erreur: null })}>
            <Icon name="refresh" /> Réessayer
          </button>
        </div>
      </div>
    );
  }
}
