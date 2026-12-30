import { useCallback, useEffect, useLayoutEffect, useRef, useState } from 'react';
import { createPortal } from 'react-dom';
import { Icon } from './ui';

/**
 * Menu contextuel commun (clic droit) : actions des lignes et des colonnes de tableau, et toute autre
 * action au clic droit (charte MEN-*, TAB-3). Un seul menu ouvert à la fois dans l'application.
 * Pas de navigation aux flèches (décision de l'utilisateur) ; ouvert sans la souris, le focus va à
 * la première entrée (Tab, Entrée, Échap).
 */
export interface ActionMenu {
  /** verbe à l'infinitif + objet, sans point : « Insérer une ligne au-dessus » */
  label: string;
  /** nom passé à <Icon> (ex. 'up', 'down', 'left', 'right', 'plus', 'trash', 'arrow-bar-up'…) */
  icon?: string;
  /** le menu se ferme AVANT l'appel */
  run: () => void;
  /** entrée grisée non cliquable (ex. « Monter la ligne » sur la 1re ligne) */
  disabled?: boolean;
  /** texte rouge (classe 'danger') */
  danger?: boolean;
  /** filet de séparation AVANT cette entrée */
  separe?: boolean;
}
/** Les valeurs fausses sont ignorées : `cond && {...}`. */
export type EntreesMenu = (ActionMenu | false | null | undefined)[];

/**
 * Entrées du menu d'une ligne de tableau, les mêmes dans tous les tableaux (TAB-3, MEN-7) : mêmes libellés,
 * mêmes icônes, mêmes filets. `r` : index de la ligne, `n` : nombre de lignes. Chaque action = une étape Ctrl+Z.
 */
export function entreesLigne(r: number, n: number, actions: { inserer: (i: number) => void; deplacer: (de: number, vers: number) => void; supprimer: () => void }): ActionMenu[] {
  return [
    { label: 'Insérer une ligne au-dessus', icon: 'row-insert-top', run: () => actions.inserer(r) },
    { label: 'Insérer une ligne en dessous', icon: 'row-insert-bottom', run: () => actions.inserer(r + 1) },
    { label: 'Monter la ligne', icon: 'up', disabled: r === 0, separe: true, run: () => actions.deplacer(r, r - 1) },
    { label: 'Descendre la ligne', icon: 'down', disabled: r >= n - 1, run: () => actions.deplacer(r, r + 1) },
    { label: 'Supprimer la ligne', icon: 'trash', danger: true, separe: true, run: actions.supprimer },
  ];
}

/** Champs de saisie : le clic droit y garde le menu du moteur (couper, copier, coller, correcteur). */
const SAISIE = 'input, textarea, [contenteditable=""], [contenteditable="true"]';
const MARGE = 8;

const champDe = (cible: EventTarget | null): Element | null => (cible instanceof Element ? cible.closest(SAISIE) : null);
const estFocalise = (champ: Element, actif: Element | null) => !!actif && (champ === actif || champ.contains(actif));
/** Texte sélectionné dans le champ (le menu du moteur sert alors à couper ou copier). */
const aUneSelection = (champ: Element) => {
  if (champ instanceof HTMLInputElement || champ instanceof HTMLTextAreaElement) {
    try {
      return champ.selectionStart !== champ.selectionEnd;
    } catch {
      return false; // champ sans sélection de texte (nombre, case…)
    }
  }
  return !(window.getSelection()?.isCollapsed ?? true);
};

/** Élément qui avait le focus au moment du dernier appui du bouton droit (avant tout changement de focus). */
let actifAuClicDroit: Element | null = null;
/** Champ non focalisé dont l'appui droit a été retenu (pas d'entrée en saisie) : voir `rendreFocus`. */
let champRetenu: Element | null = null;
/** Fermeture du menu ouvert, où qu'il soit : un seul menu à la fois. */
let fermerOuvert: (() => void) | null = null;
let installe = false;

function installer() {
  if (installe || typeof window === 'undefined') return;
  installe = true;
  window.addEventListener(
    'mousedown',
    (e) => {
      if (e.button !== 2) return;
      actifAuClicDroit = document.activeElement;
      const champ = champDe(e.target);
      champRetenu = null;
      // clic droit sur un champ qui n'est pas en cours de saisie : il n'y entre pas (le menu de la ligne s'ouvre)
      if (champ && !estFocalise(champ, actifAuClicDroit)) {
        e.preventDefault();
        champRetenu = champ;
      }
    },
    true,
  );
  // Champ retenu sans menu maison (aucun `ouvrir` ne l'a pris) : il reçoit le focus comme avant, pour que
  // couper / copier / coller du menu du moteur s'y appliquent. Écouteur de fin de parcours (après React).
  window.addEventListener('contextmenu', (e) => {
    const champ = champRetenu;
    champRetenu = null;
    if (!champ || e.defaultPrevented || !champ.isConnected) return;
    if (champ instanceof HTMLElement) champ.focus({ preventScroll: true });
  });
}

interface Etat {
  x: number;
  y: number;
  entrees: ActionMenu[];
  /** ouvert sans la souris (touche Menu du clavier : événement `contextmenu` du moteur) : le focus va à la
   * première entrée et revient à `retour` à la fermeture par Échap */
  retour: HTMLElement | null;
}

interface OptionsMenu {
  /** menus des lignes de tableau : ouvert aussi dans un champ en cours de saisie, sauf sur du texte
   * sélectionné (le menu du moteur sert alors à couper ou copier) */
  enSaisie?: boolean;
}

export function useMenuContextuel(): {
  ouvrir: (e: React.MouseEvent, entrees: EntreesMenu, options?: OptionsMenu) => void;
  fermer: () => void;
  menu: React.ReactNode;
} {
  installer();
  const [etat, setEtat] = useState<Etat | null>(null);
  const boite = useRef<HTMLDivElement>(null);

  // stable : le même d'un rendu à l'autre (sert aussi d'identité du menu ouvert)
  const fermer = useCallback(function fermerCeMenu() {
    setEtat(null);
    if (fermerOuvert === fermerCeMenu) fermerOuvert = null;
  }, []);

  const ouvrir = useCallback(
    (e: React.MouseEvent, entrees: EntreesMenu, options: OptionsMenu = {}) => {
      const champ = champDe(e.target);
      // champ en cours de saisie : menu du moteur (couper, copier, coller), sauf menu de ligne hors sélection
      if (champ && (estFocalise(champ, document.activeElement) || (champ !== champRetenu && estFocalise(champ, actifAuClicDroit))) && !(options.enSaisie && !aUneSelection(champ))) return;
      e.preventDefault();
      e.stopPropagation();
      const utiles = entrees.filter((x): x is ActionMenu => !!x);
      if (fermerOuvert && fermerOuvert !== fermer) fermerOuvert();
      if (!utiles.length) {
        fermer();
        return;
      }
      fermerOuvert = fermer;
      // sans la souris (bouton autre que le droit) : sous l'élément qui a le focus
      const cible = e.target instanceof HTMLElement ? e.target : null;
      if (e.button !== 2 && cible) {
        const r = cible.getBoundingClientRect();
        setEtat({ x: r.left, y: r.bottom, entrees: utiles, retour: cible });
      } else setEtat({ x: e.clientX, y: e.clientY, entrees: utiles, retour: null });
    },
    [fermer],
  );

  // le menu tient entier dans la fenêtre : ouvert vers la gauche ou le haut s'il déborderait
  useLayoutEffect(() => {
    const el = boite.current;
    if (!etat || !el) return;
    const { width, height } = el.getBoundingClientRect();
    const l = etat.x + width + MARGE > window.innerWidth ? etat.x - width : etat.x;
    const t = etat.y + height + MARGE > window.innerHeight ? etat.y - height : etat.y;
    el.style.left = `${Math.max(MARGE, Math.min(l, window.innerWidth - width - MARGE))}px`;
    el.style.top = `${Math.max(MARGE, Math.min(t, window.innerHeight - height - MARGE))}px`;
    if (etat.retour) el.querySelector<HTMLButtonElement>('button:not(:disabled)')?.focus({ preventScroll: true });
  }, [etat]);

  useEffect(() => {
    if (!etat) return;
    const dehors = (e: Event) => {
      if (!(e.target instanceof Node && boite.current?.contains(e.target))) fermer();
    };
    const touche = (e: KeyboardEvent) => {
      if (e.key !== 'Escape') return;
      // Échap ferme le menu seul, pas la fenêtre qui est dessous
      e.preventDefault();
      e.stopPropagation();
      e.stopImmediatePropagation();
      fermer();
      if (etat.retour?.isConnected) etat.retour.focus({ preventScroll: true });
    };
    window.addEventListener('mousedown', dehors, true);
    window.addEventListener('keydown', touche, true);
    window.addEventListener('scroll', dehors, true);
    window.addEventListener('wheel', dehors, true);
    window.addEventListener('resize', fermer);
    window.addEventListener('blur', fermer);
    return () => {
      window.removeEventListener('mousedown', dehors, true);
      window.removeEventListener('keydown', touche, true);
      window.removeEventListener('scroll', dehors, true);
      window.removeEventListener('wheel', dehors, true);
      window.removeEventListener('resize', fermer);
      window.removeEventListener('blur', fermer);
    };
  }, [etat, fermer]);

  // composant retiré pendant que son menu est ouvert : il n'est plus « le menu ouvert »
  useEffect(
    () => () => {
      if (fermerOuvert === fermer) fermerOuvert = null;
    },
    [fermer],
  );

  const menu =
    etat &&
    createPortal(
      // pas de rôle ARIA de menu : il exigerait la navigation aux flèches, refusée (A.47) ; de simples boutons
      <div ref={boite} className="menu menu--flottant menu-contexte" onContextMenu={(e) => e.preventDefault()}>
        {etat.entrees.map((it, i) => (
          <MenuLigne key={i} action={it} premier={i === 0} fermer={fermer} />
        ))}
      </div>,
      // dans la fenêtre ouverte s'il y en a une (le reste de la page est alors inerte, sous la fenêtre)
      [...document.querySelectorAll('dialog[open]')].pop() ?? document.querySelector('.uc-racine') ?? document.body,
    );

  return { ouvrir, fermer, menu };
}

function MenuLigne({ action, premier, fermer }: { action: ActionMenu; premier: boolean; fermer: () => void }) {
  return (
    <>
      {action.separe && !premier && <div className="menu-sep" role="separator" />}
      <button
        type="button"
        disabled={action.disabled}
        className={action.danger ? 'danger' : undefined}
        onClick={() => {
          fermer();
          action.run();
        }}
      >
        {action.icon && <Icon name={action.icon} />} {action.label}
      </button>
    </>
  );
}
