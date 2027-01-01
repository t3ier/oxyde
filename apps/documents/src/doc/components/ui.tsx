import { cloneElement, isValidElement, useEffect, useId, useLayoutEffect, useRef, useState, type ReactElement, type ReactNode } from 'react';

import { TRACES } from './traces';

// Icônes : Tabler Icons outline uniquement, en SVG (charte du Hub, ICO-1).
const TABLER: Record<string, string> = {
  plus: 'plus',
  up: 'chevron-up',
  down: 'chevron-down',
  left: 'chevron-left',
  right: 'chevron-right',
  trash: 'trash',
  close: 'x',
  eye: 'eye',
  eyeOff: 'eye-off',
  save: 'device-floppy',
  pdf: 'file-type-pdf',
  settings: 'settings',
  home: 'home',
  book: 'template',
  grip: 'grip-vertical',
  folder: 'folder-open',
  file: 'file-text',
  newFile: 'file-plus',
  copy: 'copy',
  link: 'link',
  panel: 'layout-sidebar-right',
  check: 'check',
  image: 'photo-plus',
  warning: 'alert-triangle',
  info: 'info-circle',
  error: 'alert-circle',
  success: 'circle-check',
};

export function Icon({ name, size, className = '' }: { name: string; size?: number; className?: string }) {
  const nom = TABLER[name] ?? name;
  const Trace = TRACES[nom];
  // taille : celle du texte autour (1em) ; les règles `.ti { font-size }` valent toujours
  return Trace ? <Trace className={`ti ti-${nom} ${className}`} size={size ?? '1em'} stroke={1.8} aria-hidden="true" /> : null;
}

/** Marque d'un `aria-label` posé par les infobulles (`surCible` de `<Infobulles>`) (et non par le code de l'écran) : il suit la bulle. */
const NOM_DE_BULLE = 'data-bulle-nom';

/**
 * Un élément sans texte (bouton à icône) qui n'a que sa bulle reçoit ce texte comme nom accessible
 * (`aria-label`, ICO-5), sauf s'il est déjà nommé (aria-label, aria-labelledby, libellé de champ) ou
 * porte un texte visible. Exporté pour les essais.
 */
export function garderLeNom(el: Element, texte: string) {
  const nommeParNous = el.hasAttribute(NOM_DE_BULLE);
  if (!nommeParNous) {
    if (el.hasAttribute('aria-label') || el.hasAttribute('aria-labelledby')) return;
    if ((el.textContent ?? '').trim()) return;
    if ('labels' in el && (el as HTMLInputElement).labels?.length) return;
  }
  el.setAttribute('aria-label', texte);
  el.setAttribute(NOM_DE_BULLE, '');
}

const ICONE_ALERTE = { erreur: 'error', alerte: 'warning', info: 'info', succes: 'success' } as const;

/**
 * Encadré d'alerte de la charte (`uc-alerte--…`) : icône du genre, titre facultatif, un paragraphe
 * par texte. Une erreur est annoncée tout de suite (`alert`), le reste poliment (`status`).
 */
export function Alerte({ genre, titre, textes, className }: { genre: keyof typeof ICONE_ALERTE; titre?: ReactNode; textes?: ReactNode | ReactNode[]; className?: string }) {
  return (
    <div className={`uc-alerte uc-alerte--${genre}${className ? ` ${className}` : ''}`} role={genre === 'erreur' ? 'alert' : 'status'}>
      <Icon name={ICONE_ALERTE[genre]} />
      <div className="uc-alerte__contenu">
        {titre && <p className="uc-alerte__titre">{titre}</p>}
        {[textes]
          .flat()
          .filter((t) => t != null && t !== '')
          .map((t, i) => (
            <p key={i} className="uc-alerte__texte">
              {t}
            </p>
          ))}
      </div>
    </div>
  );
}

/** Piste de progression (6px, FOR-5) : la largeur de la barre, calculée, est posée par le DOM (COD-2). */
export function PisteProgression({ pct }: { pct: number }) {
  return (
    <div className="uc-progression__piste">
      <div className="uc-progression__avance" ref={(el) => void el?.style.setProperty('width', `${pct}%`)} />
    </div>
  );
}

/** Bouton d'icône seule : sa bulle (`data-bulle`) est aussi son nom accessible (ICO-5). */
export function IconButton({ icon, bulle, onClick, disabled, danger }: { icon: string; bulle: string; onClick?: (e: React.MouseEvent) => void; disabled?: boolean; danger?: boolean }) {
  return (
    <button type="button" className={`uc-btn uc-btn--discret uc-btn--icone uc-btn--petit${danger ? ' btn-icone-danger' : ''}`} data-bulle={bulle} aria-label={bulle} onClick={onClick} disabled={disabled}>
      <Icon name={icon} />
    </button>
  );
}

// ---------------------------------------------------------------------------
// Focus des fenêtres (FEN-7) : posé dans la fenêtre à l'ouverture, gardé dedans (Tab / Maj+Tab font le
// tour de la fenêtre ouverte), rendu à l'élément d'origine à la fermeture. Seule la fenêtre du dessus
// (dernière ouverte) répond à Tab.
// ---------------------------------------------------------------------------
const FOCALISABLES = 'a[href], button:not([disabled]), input:not([disabled]):not([type="hidden"]), select:not([disabled]), textarea:not([disabled]), summary, [contenteditable="true"], [tabindex]:not([tabindex="-1"])';
const CHAMPS = 'input:not([disabled]):not([type="hidden"]):not([type="checkbox"]):not([type="radio"]), select:not([disabled]), textarea:not([disabled]), [contenteditable="true"]';
const pileFenetres: HTMLDialogElement[] = [];

const visible = (el: HTMLElement) => el.getClientRects().length > 0 && getComputedStyle(el).visibility !== 'hidden';

/** Éléments atteignables au clavier dans la fenêtre, dans l'ordre du document. Exporté pour les essais. */
export function focalisables(boite: HTMLElement): HTMLElement[] {
  return Array.from(boite.querySelectorAll<HTMLElement>(FOCALISABLES)).filter(visible);
}

/** Premier arrêt de Tab suivant (ou précédent), en bouclant dans la fenêtre. Exporté pour les essais. */
export function suivantDansLaFenetre(boite: HTMLElement, actuel: Element | null, arriere: boolean): HTMLElement | null {
  const liste = focalisables(boite);
  if (!liste.length) return null;
  const i = actuel ? liste.indexOf(actuel as HTMLElement) : -1;
  if (i < 0) return arriere ? liste[liste.length - 1] : liste[0];
  if (arriere) return i === 0 ? liste[liste.length - 1] : null;
  return i === liste.length - 1 ? liste[0] : null;
}

/** Focus initial : un élément déjà focalisé par le code dans la fenêtre (hors de son en-tête, où le
 *  navigateur pose le focus à l'ouverture) ; sinon l'élément marqué `data-focus-initial`, le premier champ du
 *  corps, puis le choix retenu ; sinon la fenêtre elle-même (pas de contour sur un bouton au hasard). */
function focusInitial(boite: HTMLElement) {
  const actif = document.activeElement;
  if (actif && actif !== boite && boite.contains(actif) && !actif.closest('.uc-fenetre__tete')) return;
  const corps = boite.querySelector<HTMLElement>('.uc-fenetre__corps') ?? boite;
  const marque = Array.from(boite.querySelectorAll<HTMLElement>('[data-focus-initial]')).find(visible);
  const champ = Array.from(corps.querySelectorAll<HTMLElement>(CHAMPS)).find(visible);
  const choix = Array.from(corps.querySelectorAll<HTMLElement>('[aria-checked="true"], [aria-pressed="true"], .selected')).find((el) => visible(el) && el.matches(FOCALISABLES));
  (marque ?? champ ?? choix ?? boite).focus({ preventScroll: true });
}

function usePiegeFocus(boite: React.RefObject<HTMLDialogElement | null>, actif: boolean, origine: React.MutableRefObject<Element | null>) {
  useEffect(() => {
    const el = boite.current;
    if (!actif || !el) return;
    pileFenetres.push(el);
    if (el.open) focusInitial(el);
    // le moteur garde le focus dans une fenêtre modale, mais l'audit est dans un cadre : sans cette boucle,
    // Tab après le dernier bouton sortirait vers la page du Hub
    const touche = (e: KeyboardEvent) => {
      if (e.key !== 'Tab' || e.defaultPrevented || !el.open || pileFenetres[pileFenetres.length - 1] !== el) return;
      const cible = suivantDansLaFenetre(el, el.contains(document.activeElement) ? document.activeElement : null, e.shiftKey);
      if (cible) {
        e.preventDefault();
        cible.focus();
      } else if (!focalisables(el).length) {
        e.preventDefault();
      }
    };
    document.addEventListener('keydown', touche, true);
    return () => {
      document.removeEventListener('keydown', touche, true);
      const i = pileFenetres.lastIndexOf(el);
      if (i >= 0) pileFenetres.splice(i, 1);
      const retour = origine.current;
      // le code de l'écran a déjà placé le focus ailleurs (élément ajouté…) : on le laisse
      const actuel = document.activeElement;
      if (actuel && actuel !== document.body && !el.contains(actuel)) return;
      // l'élément d'origine peut avoir disparu (ligne supprimée, menu refermé) : rien à rendre
      if (retour instanceof HTMLElement && retour.isConnected && retour !== document.body) retour.focus({ preventScroll: true });
    };
  }, [actif]);
}

/** Appui de souris sur le voile : hors de la boîte (un clic dans sa marge intérieure a aussi le <dialog> pour cible). */
function surLeVoile(e: React.MouseEvent<HTMLDialogElement>) {
  const boite = e.currentTarget.getBoundingClientRect();
  return e.target === e.currentTarget && (e.clientX < boite.left || e.clientX > boite.right || e.clientY < boite.top || e.clientY > boite.bottom);
}

/**
 * Échap sur une liste déroulante : il referme sa liste, jamais la fenêtre. Le moteur referme la liste ouverte
 * avant que la touche n'arrive à la page (`:open` est déjà faux) : on se fie donc au focus, posé sur la liste.
 */
function listeOuverte(fenetre: HTMLElement) {
  const actif = fenetre.ownerDocument.activeElement;
  return !!actif && fenetre.contains(actif) && (actif.tagName === 'SELECT' || !!actif.closest('select'));
}

/** Taille de la fenêtre (RES-4) : `large` et `xl` = ample ; `plein` = presque toute la fenêtre. */
const TAILLE = { normal: 'uc-fenetre', large: 'uc-fenetre uc-fenetre--ample', xl: 'uc-fenetre uc-fenetre--ample', plein: 'uc-fenetre uc-fenetre--large' } as const;

/**
 * Fenêtre modale (FEN-1), au dessin de `<Fenetre>` du Hub : un `<dialog>` ouvert par `showModal()` (voile,
 * reste de la page inerte), fermé par la croix, Échap ou un appui sur le voile. Dans un parent masqué, la fenêtre est refermée pour ne pas laisser le reste de l’audit inerte.
 */
export function Modal({ titre, onClose, children, size = 'normal', footer, dirty = false }: { titre: string; onClose: () => void; children: ReactNode; size?: keyof typeof TAILLE; footer?: ReactNode; /** saisie en cours : Échap, le voile et la croix demandent d'abord s'il faut l'abandonner */ dirty?: boolean }) {
  // élément focalisé avant l'ouverture, lu au premier rendu (avant tout autoFocus des enfants)
  const origine = useRef<Element | null>(null);
  const lue = useRef(false);
  if (!lue.current) {
    lue.current = true;
    origine.current = document.activeElement;
  }
  const boite = useRef<HTMLDialogElement>(null);
  const idTitre = useId();
  // à chaque rendu : ouverte, sauf dans un parent masqué
  useLayoutEffect(() => {
    const d = boite.current;
    if (!d) return;
    const masquee = !!d.parentElement?.closest('[hidden]');
    if (masquee && d.open) d.close();
    else if (!masquee && !d.open) {
      d.showModal();
      focusInitial(d);
    }
  });
  usePiegeFocus(boite, true, origine);
  // dernière valeur lue par les gestes de fermeture
  const etat = useRef({ onClose, dirty, demande: false });
  etat.current.onClose = onClose;
  etat.current.dirty = dirty;
  const fermer = async () => {
    const e = etat.current;
    if (e.demande) return;
    if (e.dirty) {
      e.demande = true;
      const ok = await confirmer({ title: 'Abandonner les modifications ?', message: 'Les modifications saisies dans cette fenêtre seront perdues.', confirmLabel: 'Abandonner', cancelLabel: 'Continuer la saisie', danger: true });
      e.demande = false;
      if (!ok) return;
    }
    e.onClose();
  };
  return (
    <dialog
      ref={boite}
      tabIndex={-1}
      className={TAILLE[size]}
      aria-labelledby={idTitre}
      // Échap : la fenêtre reste ouverte tant que l'audit n'a pas décidé (saisie à abandonner ?) ; un élément
      // qui a déjà traité la touche (menu, éditeur) l'a marquée
      onKeyDown={(e) => {
        if (e.key !== 'Escape' || e.defaultPrevented) return;
        // touche marquée : le moteur ne demande pas en plus la fermeture de la fenêtre (événement cancel)
        e.preventDefault();
        // sur une liste déroulante, Échap referme sa liste (le moteur), jamais la fenêtre
        if (!listeOuverte(e.currentTarget)) void fermer();
      }}
      onCancel={(e) => {
        e.preventDefault();
        if (!listeOuverte(e.currentTarget)) void fermer();
      }}
      // fermée par le moteur malgré tout (demande de fermeture qu'il n'accepte pas d'annuler) : la fenêtre
      // reste ouverte tant que l'audit n'a pas décidé
      onClose={(e) => {
        const d = e.currentTarget;
        if (d.isConnected && !d.parentElement?.closest('[hidden]')) {
          const surUneListe = listeOuverte(d);
          const actif = d.ownerDocument.activeElement;
          d.showModal();
          if (actif instanceof HTMLElement && d.contains(actif)) actif.focus({ preventScroll: true });
          if (!surUneListe) void fermer();
        }
      }}
      onMouseDown={(e) => surLeVoile(e) && void fermer()}
    >
      <div className="uc-fenetre__tete">
        <h2 id={idTitre} className="uc-fenetre__titre">
          {titre}
        </h2>
        <button type="button" className="uc-btn uc-btn--discret uc-btn--petit uc-btn--icone" data-bulle="Fermer (Échap)" aria-label="Fermer" onClick={() => void fermer()}>
          <Icon name="close" />
        </button>
      </div>
      <div className="uc-fenetre__corps">{children}</div>
      {footer && <div className="uc-fenetre__pied">{footer}</div>}
    </dialog>
  );
}

/** Libellé de champ ; un champ obligatoire porte une petite étoile rouge (les autres ne portent aucune mention). */
export function Libelle({ children, obligatoire }: { children: ReactNode; obligatoire?: boolean }) {
  return (
    <span className="uc-champ__libelle">
      {children}
      {obligatoire && (
        <span className="uc-champ__requis" aria-hidden="true">
          *
        </span>
      )}
    </span>
  );
}

export function Field({ label, children, hint, obligatoire }: { label: string; children: ReactNode; hint?: string; /** champ requis : étoile rouge, et `required` / `aria-required` posés sur la saisie */ obligatoire?: boolean }) {
  const saisie = obligatoire && isValidElement(children) ? cloneElement(children as ReactElement<Record<string, unknown>>, { required: true, 'aria-required': true }) : children;
  return (
    <label className="uc-champ">
      <Libelle obligatoire={obligatoire}>{label}</Libelle>
      {saisie}
      {hint && <span className="uc-champ__aide">{hint}</span>}
    </label>
  );
}

// ---------------------------------------------------------------------------
// Boîtes de confirmation au style de l'application (remplacent celles de Windows)
// ---------------------------------------------------------------------------
interface ConfirmOptions {
  title: string;
  message?: string;
  confirmLabel?: string;
  cancelLabel?: string;
  /** action destructrice : bouton rouge, focus sur « Annuler » (Entrée ne détruit rien par mégarde) */
  danger?: boolean;
  /** icône du bouton de confirmation ; par défaut, la corbeille pour une action danger « Supprimer… » ou « Retirer… » */
  icon?: string;
}

interface PromptOptions {
  title: string;
  label: string;
  placeholder?: string;
  initial?: string;
  confirmLabel?: string;
}

type Pending = ConfirmOptions & { resolve: (ok: boolean, value: string) => void; input?: { label: string; placeholder?: string; initial?: string } };
let present: ((p: Pending) => void) | null = null;

/** Demande une confirmation ; renvoie true si l'utilisateur valide. */
export function confirmer(options: ConfirmOptions): Promise<boolean> {
  return new Promise((resolve) => {
    if (!present) resolve(false);
    else present({ ...options, resolve: (ok) => resolve(ok) });
  });
}

/** Demande un texte court ; renvoie null si l'utilisateur annule. */
export function demander(options: PromptOptions): Promise<string | null> {
  return new Promise((resolve) => {
    if (!present) resolve(null);
    else
      present({
        title: options.title,
        confirmLabel: options.confirmLabel ?? 'Valider',
        input: { label: options.label, placeholder: options.placeholder, initial: options.initial },
        resolve: (ok, value) => resolve(ok && value.trim() ? value.trim() : null),
      });
  });
}

export function DialogHost() {
  const [pending, setPending] = useState<Pending | null>(null);
  const [value, setValue] = useState('');
  // élément focalisé au moment de la demande : il retrouve le focus à la fermeture (FEN-7)
  const origine = useRef<Element | null>(null);
  const boite = useRef<HTMLDialogElement>(null);
  const idTitre = useId();
  // fenêtre de confirmation : au-dessus de toute autre fenêtre ouverte (dernière ouverte par showModal)
  useLayoutEffect(() => {
    const d = boite.current;
    if (pending && d && !d.open) {
      d.showModal();
      focusInitial(d);
    }
  }, [pending]);
  usePiegeFocus(boite, !!pending, origine);
  useEffect(() => {
    setValue(pending?.input?.initial ?? '');
  }, [pending]);
  const enCours = useRef(pending);
  enCours.current = pending;
  useEffect(() => {
    present = (p) => {
      // une question remplacée est tenue pour refusée : celui qui l'a posée n'attend pas sans fin
      enCours.current?.resolve(false, '');
      enCours.current = p;
      origine.current = document.activeElement;
      setPending(p);
    };
    return () => {
      present = null;
    };
  }, []);

  useEffect(() => {
    if (!pending) return;
    const h = (e: KeyboardEvent) => {
      if (e.key === 'Escape') {
        e.preventDefault(); // ne ferme pas la fenêtre située dessous
        e.stopPropagation();
        pending.resolve(false, '');
        setPending(null);
      }
    };
    window.addEventListener('keydown', h, true);
    return () => window.removeEventListener('keydown', h, true);
  }, [pending]);

  if (!pending) return null;
  const answer = (ok: boolean) => {
    pending.resolve(ok, value);
    setPending(null);
  };
  const confirmLabel = pending.confirmLabel ?? 'Confirmer';
  const icone = pending.icon ?? (pending.danger && /^(Supprimer|Retirer)\b/.test(confirmLabel) ? 'trash' : null);
  // action destructrice : le focus va sur « Annuler »
  const focusAnnuler = !pending.input && !!pending.danger;
  return (
    <dialog ref={boite} tabIndex={-1} className="uc-fenetre" role="alertdialog" aria-labelledby={idTitre} onCancel={(e) => (e.preventDefault(), answer(false))} onMouseDown={(e) => surLeVoile(e) && answer(false)}>
      <div className="uc-fenetre__tete">
        <h2 id={idTitre} className="uc-fenetre__titre">
          {pending.title}
        </h2>
        <button type="button" className="uc-btn uc-btn--discret uc-btn--petit uc-btn--icone" data-bulle="Fermer (Échap)" aria-label="Fermer" onClick={() => answer(false)}>
          <Icon name="close" />
        </button>
      </div>
      {(pending.message || pending.input) && (
        <div className="uc-fenetre__corps">
          {pending.message && <p className="dialogue-texte">{pending.message}</p>}
          {pending.input && (
            <label className="uc-champ">
              <Libelle obligatoire>{pending.input.label}</Libelle>
              <input required aria-required="true" value={value} placeholder={pending.input.placeholder} onChange={(e) => setValue(e.target.value)} onKeyDown={(e) => e.key === 'Enter' && value.trim() && answer(true)} />
            </label>
          )}
        </div>
      )}
      <div className="uc-fenetre__pied">
        <button type="button" data-focus-initial={focusAnnuler || undefined} className="uc-btn uc-btn--secondaire" onClick={() => answer(false)}>
          {pending.cancelLabel ?? 'Annuler'}
        </button>
        <button type="button" data-focus-initial={(!pending.input && !focusAnnuler) || undefined} disabled={!!pending.input && !value.trim()} className={`uc-btn ${pending.danger ? 'uc-btn--danger' : 'uc-btn--primaire'}`} onClick={() => answer(true)}>
          {icone && <Icon name={icone} />}
          {confirmLabel}
        </button>
      </div>
    </dialog>
  );
}
