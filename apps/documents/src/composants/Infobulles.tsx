// INF-1 : infobulles maison. Jamais d'attribut `title` : l'élément porte `data-bulle="texte"`
// (et `aria-label` s'il n'a pas de texte visible). Elle paraît au survol et au focus clavier. À monter une seule fois, dans la coquille.
import { useEffect, useLayoutEffect, useRef, useState } from 'react';

/** INF-1, décision D2 : la bulle paraît dès le survol, sans délai ni fondu. */
const DELAI = 0;
const ECART = 8;
/** Décalage de la bulle sous la pointe de la souris (la bulle suit la souris, pas le centre de l'élément). */
const SOUS_LA_SOURIS = 20;

/** Texte lu à l'écran, sans les badges posés sur une icône (nombre de la cloche). */
const texteVisible = (el: Element): string =>
  [...el.childNodes]
    .map((n) => (n instanceof Element ? (n.matches('[aria-hidden="true"], .uc-badge-cloche') ? '' : texteVisible(n)) : (n.textContent ?? '')))
    .join(' ')
    .replace(/\s+/g, ' ')
    .trim();

/** INF-1 : une infobulle **seulement sur un symbole** (élément sans texte visible, ex. bouton d'icône). Un élément qui a du texte n'en a pas (ni texte coupé, ni date). */
export function inutile(el: Element, _texte: string): boolean {
  return texteVisible(el) !== '';
}

/** Pose la bulle sous la souris (au-dessus si la place manque), ou sous la cible au clavier, dans la fenêtre. */
function placer(el: HTMLElement, cible: DOMRect, souris: { x: number; y: number } | null) {
  const [x, haut, bas] = souris ? [souris.x - el.offsetWidth / 2, souris.y - ECART, souris.y + SOUS_LA_SOURIS] : [cible.left + cible.width / 2 - el.offsetWidth / 2, cible.top - ECART, cible.bottom + ECART];
  el.style.left = `${Math.max(ECART, Math.min(x, window.innerWidth - el.offsetWidth - ECART))}px`;
  el.style.top = `${bas + el.offsetHeight + ECART > window.innerHeight ? haut - el.offsetHeight : bas}px`;
}

/**
 * `surCible(el, texte)` : appelé pour tout élément à bulle survolé ou atteint au clavier, avant de décider
 * d'afficher (l'audit y pose le nom accessible d'un bouton d'icône : `garderLeNom`).
 */
export function Infobulles({ surCible }: { surCible?: (el: Element, texte: string) => void } = {}) {
  const rappel = useRef(surCible);
  rappel.current = surCible;
  const boite = useRef<HTMLDivElement>(null);
  const [bulle, setBulle] = useState<{ texte: string; cible: DOMRect; souris: { x: number; y: number } | null } | null>(null);
  useEffect(() => {
    let minuterie: ReturnType<typeof setTimeout> | undefined;
    let courant: Element | null = null;
    // dernière position de la souris : la bulle s'y pose
    let souris: { x: number; y: number } | null = null;
    const bouge = (e: MouseEvent) => {
      souris = { x: e.clientX, y: e.clientY };
      // la bulle suit la souris
      if (boite.current?.dataset.souris) placer(boite.current, boite.current.getBoundingClientRect(), souris);
    };
    const masquer = () => {
      clearTimeout(minuterie);
      courant = null;
      setBulle(null);
    };
    const montrerPour = (el: Element | null, alaSouris: boolean) => {
      if (el === courant) return;
      masquer();
      const texte = el?.getAttribute('data-bulle');
      if (!el || !texte) return;
      rappel.current?.(el, texte);
      courant = el;
      minuterie = setTimeout(() => el.isConnected && !inutile(el, texte) && setBulle({ texte, cible: el.getBoundingClientRect(), souris: alaSouris ? souris : null }), DELAI);
    };
    const survol = (e: MouseEvent) => {
      bouge(e);
      montrerPour(e.target instanceof Element ? e.target.closest('[data-bulle]') : null, true);
    };
    // au clavier aussi (Tab) : un bouton d'icône seule montre son nom ; pas sur un focus donné par un clic
    const focus = (e: FocusEvent) => {
      // un champ de saisie garde le focus visible même après un clic : pas de bulle posée sur ce qu'on tape
      if (e.target instanceof Element && e.target.matches(':focus-visible') && !e.target.matches('input, textarea, select, [contenteditable]')) montrerPour(e.target.closest('[data-bulle]'), false);
    };
    document.addEventListener('mouseover', survol);
    document.addEventListener('mousemove', bouge, { passive: true });
    document.addEventListener('focusin', focus);
    document.addEventListener('focusout', masquer);
    document.addEventListener('mousedown', masquer, true);
    document.addEventListener('wheel', masquer, true);
    document.addEventListener('keydown', masquer, true);
    document.documentElement.addEventListener('mouseleave', masquer);
    window.addEventListener('blur', masquer);
    return () => {
      clearTimeout(minuterie);
      document.removeEventListener('mouseover', survol);
      document.removeEventListener('mousemove', bouge);
      document.removeEventListener('focusin', focus);
      document.removeEventListener('focusout', masquer);
      document.removeEventListener('mousedown', masquer, true);
      document.removeEventListener('wheel', masquer, true);
      document.removeEventListener('keydown', masquer, true);
      document.documentElement.removeEventListener('mouseleave', masquer);
      window.removeEventListener('blur', masquer);
    };
  }, []);

  // Une fois dessinée, la bulle est placée sous la cible (au-dessus si la place manque) et
  // bornée aux bords de la fenêtre. Position posée par le DOM : pas de style en ligne (CSP).
  useLayoutEffect(() => {
    const el = boite.current;
    if (!el || !bulle) return;
    // au premier plan du navigateur (top layer), au-dessus d'une fenêtre <dialog> ouverte
    // (la cloche) : un z-index ne passe jamais devant une fenêtre modale
    if (!el.matches(':popover-open')) el.showPopover?.();
    placer(el, bulle.cible, bulle.souris);
  }, [bulle]);

  return bulle ? (
    <div ref={boite} className="uc-bulle" role="tooltip" popover="manual" data-souris={bulle.souris ? '1' : undefined}>
      {bulle.texte}
    </div>
  ) : null;
}
