// ALE-1 : messages en bas à droite, un seul composant pour le Hub et l'audit (qui l'importe
// depuis son cadre). Trois au plus, le plus récent en bas ; un message identique remplace celui qui
// est affiché ; chacun s'en va seul (4,5 s ; 6,5 s pour une alerte ; 8 s pour une erreur ou s'il
// propose une action), mais jamais tant qu'il est survolé ou focalisé. La pile est une région
// vivante montée en permanence (annonces fiables). Styles : src/theme/messages.css (chargée par les deux interfaces).
import {
  createContext,
  use,
  useCallback,
  useEffect,
  useRef,
  useState,
  type ReactNode,
} from "react";
import { Icone, type NomIcone } from "./Icone";

/** `error` : nom d'origine de l'audit, même rendu que `erreur`. */
export type GenreMessage = "succes" | "info" | "alerte" | "erreur" | "error";

/** Action proposée dans un message (« Afficher dans l'Explorateur »…). */
export interface ActionMessage {
  label: string;
  run: () => void;
}

export interface Message {
  id: number;
  message: string;
  kind: GenreMessage;
  action?: ActionMessage;
  /** temps d'affichage (ms), en pause tant que le message est survolé ou focalisé */
  duree?: number;
  /** il joue son animation de disparition avant d'être retiré */
  sortie?: boolean;
}

const RENDU: Record<GenreMessage, { classe: string; icone: NomIcone }> = {
  succes: { classe: "succes", icone: "succes" },
  info: { classe: "info", icone: "info" },
  alerte: { classe: "alerte", icone: "alerte" },
  erreur: { classe: "erreur", icone: "erreur" },
  error: { classe: "erreur", icone: "erreur" },
};

/** Durée de l'animation de disparition ; nulle si l'utilisateur réduit les animations. */
const dureeSortie = () => {
  try {
    return window.matchMedia("(prefers-reduced-motion: reduce)").matches
      ? 0
      : 200;
  } catch {
    return 200;
  }
};

export function useMessages() {
  const [messages, setMessages] = useState<Message[]>([]);
  const suivant = useRef(0);
  const fermer = useCallback(
    (id: number) =>
      setMessages((cur) =>
        cur.map((t) => (t.id === id && !t.sortie ? { ...t, sortie: true } : t)),
      ),
    [],
  );
  const notify = useCallback(
    (msg: string, kind: GenreMessage = "succes", action?: ActionMessage) => {
      const id = ++suivant.current;
      const duree =
        kind === "error" || kind === "erreur" || action
          ? 8000
          : kind === "alerte"
            ? 6500
            : 4500;
      setMessages((cur) => {
        const next = [
          { id, message: msg, kind, action, duree },
          ...cur.filter((t) => t.message !== msg || t.kind !== kind),
        ];
        // au-delà de trois messages visibles, les plus anciens s'en vont (avec leur animation)
        const enTrop = new Set(
          next
            .filter((t) => !t.sortie)
            .slice(3)
            .map((t) => t.id),
        );
        return enTrop.size
          ? next.map((t) => (enTrop.has(t.id) ? { ...t, sortie: true } : t))
          : next;
      });
      // la minuterie est tenue par la pile (<UnMessage>) : elle se met en pause au survol et au focus
    },
    [],
  );
  // un message qui s'en va est retiré à la fin de son animation de disparition
  const retraits = useRef(new Set<number>());
  useEffect(() => {
    for (const t of messages) {
      if (!t.sortie || retraits.current.has(t.id)) continue;
      retraits.current.add(t.id);
      setTimeout(() => {
        retraits.current.delete(t.id);
        setMessages((cur) => cur.filter((x) => x.id !== t.id));
      }, dureeSortie());
    }
  }, [messages]);
  return { messages, notify, fermer };
}

/** La pile des messages, en bas à droite ; `children` : avis durable posé sous les messages. */
export function PileMessages({
  messages,
  fermer,
  children,
}: {
  messages: Message[];
  fermer: (id: number) => void;
  children?: ReactNode;
}) {
  // monté en permanence, même vide : une région vivante qui apparaît avec son contenu n'est pas
  // toujours lue ; les erreurs et alertes y sont en role="alert"
  return (
    <div className="uc-messages" aria-live="polite">
      {children}
      {messages.map((t) => (
        <UnMessage key={t.id} t={t} fermer={fermer} />
      ))}
    </div>
  );
}

/** Un message ; il s'en va seul après `duree`, minuterie en pause tant qu'il est survolé ou focalisé. */
function UnMessage({ t, fermer }: { t: Message; fermer: (id: number) => void }) {
  const reste = useRef(t.duree ?? 4500);
  const depart = useRef(0);
  const minuterie = useRef<ReturnType<typeof setTimeout> | null>(null);
  const survole = useRef(false);
  const focalise = useRef(false);
  const arreter = useCallback(() => {
    if (minuterie.current === null) return;
    clearTimeout(minuterie.current);
    minuterie.current = null;
    reste.current -= Date.now() - depart.current;
  }, []);
  const lancer = useCallback(() => {
    if (minuterie.current !== null || survole.current || focalise.current) return;
    depart.current = Date.now();
    // à la reprise, le temps de relire (2 s au moins)
    minuterie.current = setTimeout(() => {
      minuterie.current = null;
      fermer(t.id);
    }, Math.max(reste.current, 2000));
  }, [fermer, t.id]);
  useEffect(() => {
    if (t.sortie) return;
    lancer();
    return arreter;
  }, [t.sortie, lancer, arreter]);
  const reprendre = () => !t.sortie && lancer();
  return (
    <div
      className={`uc-message uc-message--${RENDU[t.kind].classe}${t.sortie ? " uc-message--sortie" : ""}`}
      role={t.kind === "succes" || t.kind === "info" ? undefined : "alert"}
      aria-hidden={t.sortie || undefined}
      onPointerEnter={() => {
        survole.current = true;
        arreter();
      }}
      onPointerLeave={() => {
        survole.current = false;
        reprendre();
      }}
      onFocus={() => {
        focalise.current = true;
        arreter();
      }}
      onBlur={(e) => {
        if (e.currentTarget.contains(e.relatedTarget as Node | null)) return;
        focalise.current = false;
        reprendre();
      }}
    >
      <Icone nom={RENDU[t.kind].icone} />
      <div className="uc-message__contenu">
        <p className="uc-message__texte">{t.message}</p>
        {t.action && (
          <button
            type="button"
            className="uc-btn uc-btn--petit uc-message__action"
            onClick={() => {
              t.action!.run();
              fermer(t.id);
            }}
          >
            {t.action.label}
          </button>
        )}
      </div>
      <button
        type="button"
        className="uc-btn uc-btn--discret uc-btn--petit uc-btn--icone"
        aria-label="Fermer le message"
        data-bulle="Fermer le message"
        onClick={() => fermer(t.id)}
      >
        <Icone nom="fermer" />
      </button>
    </div>
  );
}

/** Dans le Hub : `notifier` depuis n'importe quelle page (contexte monté une fois dans App.tsx). */
const ContexteMessages = createContext<
  ((msg: string, kind?: GenreMessage, action?: ActionMessage) => void) | null
>(null);

export function FournisseurMessages({ children }: { children: ReactNode }) {
  const { messages, notify, fermer } = useMessages();
  return (
    <ContexteMessages value={notify}>
      {children}
      <PileMessages messages={messages} fermer={fermer} />
    </ContexteMessages>
  );
}

/** `notifier("Suivi ajouté.")` ; sans fournisseur (essais), ne fait rien. */
export const useNotifier = () => use(ContexteMessages) ?? (() => {});
