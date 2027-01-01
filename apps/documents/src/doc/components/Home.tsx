import { useEffect, useRef, useState } from 'react';
import { urlMedia } from '../hote';
import { alpha, currentMonthLabel } from '../model';
import type { BrandMode, Config } from '../types';
import { confirmer, Field, Icon, Modal } from './ui';
import '../home-lot16.css';

/**
 * « Annuler » du pied d'une fenêtre : la même fermeture que la croix, Échap et le voile (FEN-5) ;
 * une saisie en cours demande d'abord s'il faut l'abandonner (même question que `Modal`).
 */
async function fermerAvecDemande(dirty: boolean, onClose: () => void) {
  if (dirty && !(await confirmer({ title: 'Abandonner les modifications ?', message: 'Les modifications saisies dans cette fenêtre seront perdues.', confirmLabel: 'Abandonner', cancelLabel: 'Continuer la saisie', danger: true }))) return;
  onClose();
}

/** Écran sans document ouvert : en créer un, en ouvrir un, ou changer de modèle. */
export function Accueil({ onNouveau, onOuvrir, onReglages, onErreur }: { onNouveau: () => void; onOuvrir: () => void; onReglages: () => void; onErreur: (message: string) => void }) {
  return (
    <div className="uc-vide accueil">
      <span className="uc-vide__titre">DocForge</span>
      <div className="accueil__actions">
        <button type="button" className="uc-btn uc-btn--primaire" onClick={onNouveau}>
          <Icon name="plus" /> Nouveau document
        </button>
        <button type="button" className="uc-btn uc-btn--secondaire" onClick={onOuvrir}>
          <Icon name="folder" /> Ouvrir…
        </button>
      </div>
      <div className="accueil__actions">
        <button type="button" className="uc-btn uc-btn--discret uc-btn--petit" onClick={onReglages}>
          <Icon name="settings" /> Réglages
        </button>
        <button type="button" className="uc-btn uc-btn--discret uc-btn--petit" onClick={() => window.api.importerModele().catch((e) => onErreur(e instanceof Error ? e.message : String(e)))}>
          <Icon name="book" /> Importer un modèle…
        </button>
      </div>
    </div>
  );
}

// ---------------------------------------------------------------------------
/** Choix de la marque du rapport en cliquant sur un logo. */
export function BrandPicker({ mode, filialeId, companies, onChange }: { mode: BrandMode; filialeId: string | null; companies: Config['companies']; onChange: (mode: BrandMode, filialeId: string | null) => void }) {
  const tiles = alpha<{ key: string; label: string; logo: string; mode: BrandMode; filiale: string | null }>(
    [
      { key: 'groupe', label: 'Groupe', logo: 'logo-groupe.png', mode: 'groupe', filiale: null },
      // « toutes les filiales » : montré seulement pour un audit qui l'utilise encore.
      ...(mode === 'all' ? [{ key: 'all', label: 'Toutes les filiales', logo: 'logos-groupe.png', mode: 'all' as BrandMode, filiale: null }] : []),
      ...companies.map((c) => ({ key: c.id, label: c.name, logo: c.logo, mode: 'one' as BrandMode, filiale: c.id })),
    ],
    (t) => t.label,
  );
  return (
    <div className="marques marques--ligne" role="radiogroup" aria-label="Rédacteur">
      {tiles.map((t) => {
        const selected = mode === t.mode && (t.mode !== 'one' || filialeId === t.filiale);
        return (
          <button key={t.key} type="button" role="radio" aria-checked={selected} className={`marque${selected ? ' selected' : ''}`} onClick={() => onChange(t.mode, t.filiale)}>
            <img src={urlMedia(`charte/${encodeURIComponent(t.logo)}`)} alt="" />
            <span>{t.label}</span>
          </button>
        );
      })}
    </div>
  );
}

interface NewAuditInput {
  clientName: string;
  clientAddress: string;
  date: string;
  brandMode: BrandMode;
  filialeId: string | null;
}

/** Questions du nouvel audit, dans l'ordre. */
type EtapeDepart = 'client' | 'societe';
const ETAPES: EtapeDepart[] = ['client', 'societe'];
const QUESTIONS: Record<EtapeDepart, string> = { client: 'Pour quel client ?', societe: 'Quelle société rédige le rapport ?' };

// Derniers choix du nouvel audit (marque, filiale), retenus sur ce poste seulement (config.json inchangé)
const MEMO_NOUVEL_AUDIT = 'oxyde-documents.nouvel-audit';
interface ChoixRetenus {
  brandMode?: BrandMode;
  filialeId?: string | null;
}
function lireChoix(): ChoixRetenus {
  try {
    const v = JSON.parse(localStorage.getItem(MEMO_NOUVEL_AUDIT) ?? '{}');
    return v && typeof v === 'object' ? v : {};
  } catch {
    return {};
  }
}
function retenirChoix(c: ChoixRetenus) {
  try {
    localStorage.setItem(MEMO_NOUVEL_AUDIT, JSON.stringify(c));
  } catch {
    /* stockage indisponible : rien n'est retenu */
  }
}

/** Démarrage d'un audit : le client, puis la société rédactrice. */
export function NewAuditDialog({ config, onCancel, onCreate }: { config: Config; onCancel: () => void; onCreate: (input: NewAuditInput) => void }) {
  const companies = alpha(config.companies, (c) => c.name);
  // derniers choix de ce poste, s'ils sont encore valables (une filiale retirée des réglages est ignorée)
  const [retenus] = useState(() => {
    const r = lireChoix();
    // « Toutes les filiales » n'est plus proposé : un choix déjà fait retombe sur la première filiale
    const marque: BrandMode | null = r.brandMode === 'groupe' || (r.brandMode === 'one' && companies.some((c) => c.id === r.filialeId)) ? r.brandMode : null;
    return { brandMode: marque, filialeId: marque === 'one' ? (r.filialeId as string) : null };
  });
  const [step, setStep] = useState(0);
  const [clientName, setClientName] = useState('');
  const [clientAddress, setClientAddress] = useState('');
  const [brandMode, setBrandMode] = useState<BrandMode>(retenus.brandMode ?? (companies.length ? 'one' : 'groupe'));
  const [filialeId, setFilialeId] = useState<string>(retenus.filialeId ?? companies[0]?.id ?? '');
  // un modèle sans société n'a qu'un rédacteur possible : rien à demander
  const etapes = companies.length ? ETAPES : ETAPES.slice(0, 1);
  const etape = etapes[Math.min(step, etapes.length - 1)];
  const derniere = step >= etapes.length - 1;
  const valid = clientName.trim().length > 0;
  const submit = () => {
    if (!valid) return;
    retenirChoix({ brandMode, filialeId: brandMode === 'one' ? filialeId : null });
    onCreate({ clientName, clientAddress, date: currentMonthLabel(), brandMode, filialeId: brandMode === 'one' ? filialeId : null });
  };
  const next = () => (!derniere ? valid && setStep(step + 1) : submit());

  // à chaque question, le focus va au choix retenu (ou au premier champ) : Entrée passe à la suivante
  const corps = useRef<HTMLDivElement>(null);
  useEffect(() => {
    if (!corps.current) return;
    if (etape === 'client') corps.current.querySelector<HTMLElement>('input')?.focus({ preventScroll: true });
    else (corps.current.querySelector<HTMLElement>('[aria-checked="true"]') ?? corps.current).focus({ preventScroll: true });
  }, [etape]);
  /** Entrée = Suivant, à chaque question (sauf dans l'adresse, où elle passe à la ligne). */
  const entree = (e: React.KeyboardEvent) => {
    if (e.key !== 'Enter' || e.shiftKey || e.ctrlKey || e.altKey || e.nativeEvent.isComposing) return;
    const cible = e.target as HTMLElement;
    if (cible.tagName === 'TEXTAREA') return;
    e.preventDefault();
    // un choix qui a le focus est d'abord retenu (comme par un clic), puis la question suivante s'affiche
    cible.closest<HTMLElement>('[role="radio"]')?.click();
    next();
  };

  const saisie = !!(clientName.trim() || clientAddress.trim());

  return (
    <Modal
      titre="Nouveau document"
      onClose={onCancel}
      dirty={saisie}
      size="large"
      footer={
        <>
          {etapes.length > 1 && (
            <span className="uc-discret uc-num pied-gauche">
              Question {step + 1} / {etapes.length}
            </span>
          )}
          {step === 0 ? (
            <button type="button" className="uc-btn uc-btn--secondaire" onClick={() => void fermerAvecDemande(saisie, onCancel)}>
              Annuler
            </button>
          ) : (
            <button type="button" className="uc-btn uc-btn--secondaire" onClick={() => setStep(step - 1)}>
              <Icon name="arrow-left" /> Précédent
            </button>
          )}
          <button type="button" className="uc-btn uc-btn--primaire" disabled={!valid} onClick={() => next()}>
            {!derniere ? 'Suivant' : "Créer le document"} {!derniere && <Icon name="arrow-right" />}
          </button>
        </>
      }
    >
      <div className="depart" ref={corps} tabIndex={-1} onKeyDown={entree}>
        {etapes.length > 1 && (
          <ol className="depart__etapes" aria-hidden="true">
            {etapes.map((e, i) => (
              <li key={e} className={i === step ? 'active' : i < step ? 'faite' : undefined} />
            ))}
          </ol>
        )}
        <h3 className="depart__question">{QUESTIONS[etape]}</h3>
        {etape === 'client' && (
          <div className="uc-formulaire">
            <Field label="Nom du client" obligatoire>
              <input autoFocus value={clientName} onChange={(e) => setClientName(e.target.value)} />
            </Field>
            <Field label="Adresse">
              <textarea rows={2} value={clientAddress} onChange={(e) => setClientAddress(e.target.value)} />
            </Field>
          </div>
        )}
        {etape === 'societe' && (
          <BrandPicker
            mode={brandMode}
            filialeId={filialeId}
            companies={companies}
            onChange={(m, f) => {
              setBrandMode(m);
              if (f) setFilialeId(f);
            }}
          />
        )}
      </div>
    </Modal>
  );
}

// ---------------------------------------------------------------------------
/**
 * Réglages du poste (PRI-2 : pas de chemin affiché, le bouton du pied ouvre le dossier). `dataDir` n'est plus lu.
 */
export function SettingsModal({ config, onSave, onClose }: { config: Config; dataDir?: string; onSave: (c: Config) => void; onClose: () => void }) {
  const [initial] = useState<Config>(() => structuredClone(config));
  const [draft, setDraft] = useState<Config>(initial);
  const set = (fn: (c: Config) => void) =>
    setDraft((cur) => {
      const next = structuredClone(cur);
      fn(next);
      return next;
    });
  // brouillon différent des réglages en place : Échap, le voile, la croix et « Annuler » demandent confirmation
  const modifie = draft !== initial && JSON.stringify(draft) !== JSON.stringify(config);

  return (
    <Modal
      titre="Réglages"
      onClose={onClose}
      dirty={modifie}
      size="large"
      footer={
        <>
          <button type="button" className="uc-btn uc-btn--secondaire pied-gauche" onClick={() => void window.api.openDataDir()}>
            <Icon name="folder" /> Ouvrir le dossier des données
          </button>
          <button type="button" className="uc-btn uc-btn--secondaire" onClick={() => void fermerAvecDemande(modifie, onClose)}>
            Annuler
          </button>
          <button
            type="button"
            className="uc-btn uc-btn--primaire"
            onClick={() => {
              onSave(draft);
              onClose();
            }}
          >
            Enregistrer
          </button>
        </>
      }
    >
      {/* pas de réglage d'enregistrement : l'audit s'enregistre dès qu'on le modifie */}
      <h3 className="uc-titre-section">Groupe</h3>
      <div className="societe societe--groupe">
        <div className="uc-formulaire uc-formulaire--2col">
          <Field label="Nom du groupe">
            <input value={draft.group.name} onChange={(e) => set((c) => void (c.group.name = e.target.value))} />
          </Field>
          {/* nom et adresse facultatifs, sans étoile (CHP-9) : l'adresse du groupe est vide par défaut et ne doit pas bloquer les réglages */}
          <Field label="Adresse">
            <textarea rows={2} value={draft.group.address} onChange={(e) => set((c) => void (c.group.address = e.target.value))} />
          </Field>
        </div>
      </div>

      {draft.companies.length > 0 && <h3 className="uc-titre-section">Filiales</h3>}
      <div className="societes">
        {draft.companies.map((co, i) => (
          <div className="societe" key={co.id}>
            <div className="societe__titre">
              <Icon name="building" />
              {co.name || `Filiale ${i + 1}`}
            </div>
            <div className="uc-formulaire uc-formulaire--2col">
              <Field label="Nom">
                <input value={co.name} onChange={(e) => set((c) => void (c.companies[i].name = e.target.value))} />
              </Field>
              <Field label="Adresse">
                <textarea rows={2} value={co.address} onChange={(e) => set((c) => void (c.companies[i].address = e.target.value))} />
              </Field>
            </div>
          </div>
        ))}
      </div>
    </Modal>
  );
}
