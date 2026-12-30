// Modèle de données d'un audit (contenu du fichier .audit)

/** Document texte riche (JSON TipTap/ProseMirror). */
export type RichDoc = { type: 'doc'; content?: any[] };

export type Priority = 'critique' | 'moyenne' | 'faible';
export type RecoCategory = 'securite' | 'technique';
export type BrandMode = 'groupe' | 'all' | 'one';
export type CalloutKind = 'warning' | 'info' | 'measures' | 'positive';
/** 0 = non renseigné, 1 = faible, 2 = moyen, 3 = fort */
export type Level = 0 | 1 | 2 | 3;
export type FollowStatus = 'todo' | 'doing' | 'done' | 'dropped';
export type CheckState = 'todo' | 'ok' | 'ko' | 'na';

export interface CheckItem {
  id: string;
  domain: string;
  label: string;
  state: CheckState;
  note: string;
}

/** Page « Suivi du document » : diffusion et historique des versions. */
export interface DocControl {
  enabled: boolean;
  diffusion: string[][]; // Société, Service, Support
  history: string[][]; // Acteur, Version, Date, Objet des modifications
  noPasswordNote: boolean;
  /** empreinte du contenu au dernier export PDF : sert à proposer une nouvelle version */
  exportedHash?: string;
}

/** Page de synthèse placée en tête du rapport. */
interface Summary {
  enabled: boolean;
  strengths: RichDoc;
  weaknesses: RichDoc;
}

interface ImageItem {
  id: string;
  file: string; // chemin relatif "images/xxxx.jpg" dans l'archive
  caption: string;
}

export type Block =
  | { id: string; type: 'text'; doc: RichDoc }
  | { id: string; type: 'callout'; kind: CalloutKind; doc: RichDoc }
  | { id: string; type: 'images'; columns: number; width: number; items: ImageItem[] }
  | { id: string; type: 'table'; preset: string; headers: string[]; rows: string[][]; caption: string; stateCol: number | null; /** graphiques automatiques sous le tableau des postes (activés par défaut) */ autoCharts?: boolean; /** graphique « État des postes » sous le tableau des postes : false = masqué (absent = imprimé) */ stateChart?: boolean }
  | { id: string; type: 'chart'; source: 'table' | 'recos' | 'domaines'; tableId: string | null; column: number; chartType: 'donut' | 'bars'; caption: string; width: number }
  /** texte rédigé à partir de cases à cocher (voir fonction.ts) */
  | { id: string; type: 'fonction'; values: Record<string, { checked: boolean; fields: Record<string, string>; /** exemplaires supplémentaires de la case (voir fonction.ts) */ autres?: Record<string, string>[] }>; /** fiches (par défaut) ou texte continu */ display?: 'fiches' | 'texte' }
  /** constats à cocher, reliés aux préconisations et aux points de contrôle */
  | { id: string; type: 'constats'; values: Record<string, { checked: boolean; fields: Record<string, string> }>; /** rubrique affichée (toutes si vide) */ group: string | null }
  | { id: string; type: 'pagebreak' };

export interface Chapter {
  id: string;
  title: string;
  enabled: boolean;
  kind: 'normal' | 'recos';
  blocks: Block[];
  children: Chapter[];
  /** chapitre ajouté à la main (supprimable, renommable) ; absent : d'après le titre (voir isCustomChapter) */
  custom?: boolean;
}

export interface Reco {
  id: string;
  category: RecoCategory;
  title: string;
  theme: string;
  chapterId: string | null;
  priority: Priority;
  body: RichDoc;
  measures: RichDoc;
  // Plan d'action (facultatif)
  effort?: Level;
  // Matrice de risque (facultatif)
  /** préconisation reprise de l'audit précédent, et où elle en est */
  previous?: boolean;
  follow?: FollowStatus;
  /** domaine de contrôle qui a ajouté cette préconisation : elle est retirée quand ce domaine n'a plus de point non conforme */
  autoDomain?: string;
  /** commence sur une nouvelle page (défaut : oui, sauf pour la première) ; `false` : à la suite de la précédente */
  pageBreak?: boolean;
}

export interface RecoTemplate {
  id: string;
  category: RecoCategory;
  title: string;
  theme: string;
  priority: Priority;
  body: RichDoc;
  measures: RichDoc;
  /** domaine des points de contrôle relié : la préconisation s'ajoute dès qu'un de ses points est non conforme */
  domain?: string;
  // format simplifié accepté dans le fichier de bibliothèque
  bodyText?: string;
  measuresText?: string;
}

interface AuditMeta {
  title: string;
  clientName: string;
  clientAddress: string;
  date: string;
  brandMode: BrandMode;
  filialeId: string | null;
  authorCompany: string;
  authorAddress: string;
  /** la page des sauvegardes a été remise dans l'ordre plan, texte, constats (fait une seule fois par audit) */
  ordreSauvegardes?: boolean;
  /** le chapitre du niveau de conformité a été placé après « Fonctionnement » (fait une seule fois par audit, gabarit 22) */
  ordreConformite?: boolean;
  /** date de l'audit précédent quand celui-ci en est la reprise */
  previousDate?: string;
  /** logo du client affiché sur la couverture (facultatif) */
  clientLogo?: string | null;
}

export interface Audit {
  format: 1;
  id: string;
  createdAt: string;
  meta: AuditMeta;
  options: { toc: boolean; chapterBreak: boolean; backCover: boolean };
  chapters: Chapter[];
  recos: Reco[];
  docControl: DocControl;
  summary: Summary;
  checklist: CheckItem[];
  previous?: PreviousSnapshot;
}

interface Company {
  id: string;
  name: string;
  address: string;
  logo: string;
}

export interface Config {
  theme?: 'clair' | 'sombre';
  autosaveSeconds: number;
  group: { name: string; address: string };
  companies: Company[];
}

export interface Recent {
  path: string;
  client: string;
  title: string;
  openedAt: string;
  exists: boolean;
  modifiedAt: string | null;
}

export interface Session {
  sessionId: string;
  path: string;
}

export interface PreviewResult {
  /** une entrée par page ; `svg` n'est fourni que pour les pages que l'application ne possède pas déjà */
  pages: { tid: string; w: number; h: number; svg?: string }[];
  marks: { id: string; page: number; y: number; /** niveau du titre (gabarit récent) */ level?: number }[];
  count: number;
}

/** État de l'audit précédent, conservé à la reprise pour mesurer l'évolution. */
export interface PreviousSnapshot {
  date: string;
  postes: { name: string; os: string; state: string }[];
  checks: { domain: string; label: string; state: CheckState }[];
}

export interface RenderPayload {
  data: unknown;
  charts: { name: string; svg: string }[];
}

/**
 * Genre d'un message en bas de l'écran (`notify`), nommé comme son rendu (NOT-3) :
 * `succes` vert, `info` bleu, `alerte` ambre (à vérifier), `error` rouge.
 */
export type GenreMessage = 'succes' | 'info' | 'alerte' | 'error';

/** Action proposée dans un message (bouton « Afficher dans l'Explorateur »…). */
export interface ActionMessage {
  label: string;
  run: () => void;
}

export interface Api {
  /** `libraryUpdate` : bibliothèque du poste remplacée par celle de l'exe à ce lancement (version livrée, copie de l'ancienne), sinon null. */
  init(): Promise<{ config: Config; recents: Recent[]; dataDir: string; auditsDir: string; library: RecoTemplate[]; fonctionnement: unknown; constats: unknown; startupFile: string | null; version: string; libraryUpdate: { version: number; backup: string } | null }>;
  saveConfig(cfg: Config): Promise<Config>;
  saveLibrary(list: RecoTemplate[]): Promise<boolean>;
  /** Écrit la bibliothèque dans un fichier choisi ; renvoie son chemin (null si annulé). */
  exportLibrary(): Promise<string | null>;
  /** Fait choisir un fichier exporté et renvoie son contenu, sans rien remplacer. */
  pickLibrary(): Promise<{ file: string; list: RecoTemplate[] } | null>;
  /** Remplace toute la bibliothèque (l'ancienne est gardée dans preconisations.avant-import.json). */
  replaceLibrary(list: RecoTemplate[]): Promise<boolean>;
  /** Boîte « Enregistrer sous » puis création de la session et du fichier ; null = annulé, rien n'est créé. */
  newAudit(audit: Audit): Promise<Session | null>;
  openAudit(file?: string | null): Promise<(Session & { audit: Audit }) | null>;
  saveAudit(sessionId: string, audit: Audit): Promise<{ path: string; savedAt: string }>;
  saveAuditAs(sessionId: string, audit: Audit): Promise<{ path: string; savedAt: string } | null>;
  saveImage(sessionId: string, ext: string, data: ArrayBuffer): Promise<string>;
  /**
   * Aperçu. `known` : empreintes des pages déjà dessinées (leur SVG n'est pas renvoyé). `wanted` : indices
   * des pages (à partir de 0) dont le SVG est demandé ; les autres reviennent sans `svg`, avec un `tid`
   * provisoire tant qu'elles n'ont pas été demandées (absent : toutes les pages).
   */
  renderPreview(sessionId: string, payload: RenderPayload, known: string[], wanted?: number[]): Promise<PreviewResult>;
  exportPdf(sessionId: string, payload: RenderPayload, name: string): Promise<string | null>;
  /** Les schémas réseau du client ouvert (dernière version de chacun), à insérer en image. */
  clientSchemas?(): Promise<{ cle: string; nom: string; schema: unknown }[]>;
  /** Ferme la session d'un document (son dossier temporaire). */
  closeAudit(sessionId: string): Promise<void>;
  /** Fait choisir un dossier de modèle et le prend à la place de l'actuel ; l'application redémarre. */
  importerModele(): Promise<void>;
  openDataDir(): Promise<void>;
  showFile(file: string): Promise<void>;
  onRequestClose(cb: () => void): () => void;
  closeNow(): void;
  /** Une question est posée avant de quitter : suspend la fermeture forcée. */
  closeHold(): void;
  setWindowMode(mode: 'home' | 'editor'): Promise<void>;
  onOpenFile(cb: (file: string) => void): () => void;
}

declare global {
  interface Window {
    api: Api;
  }
}
