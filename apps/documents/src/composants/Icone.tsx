// ICO-1 : seul fichier qui touche à la bibliothèque d'icônes. Tracés Tabler outline, en SVG,
// sous un nom français ; une action = une icône partout (ICO-4). Icône manquante : l'ajouter ici.
import {
  IconArrowLeft,
  IconArrowRight,
  IconCalendar,
  IconAppWindow,
  IconAlertTriangleFilled,
  IconAlertCircle,
  IconArrowBackUp,
  IconCircleCheck,
  IconInfoCircle,
  IconBriefcase,
  IconNotes,
  IconPlus,
  IconListCheck,
  IconCircleOff,
  IconTrash,
  IconWorld,
  IconBuilding,
  IconChevronDown,
  IconChevronRight,
  IconClipboardCheck,
  IconCopy,
  IconCopyPlus,
  IconZoomIn,
  IconZoomOut,
  IconArrowsMaximize,
  IconDeviceDesktop,
  IconPrinter,
  IconPhone,
  IconDeviceCctv,
  IconBatteryCharging,
  IconCloud,
  IconArrowsRightLeft,
  IconExternalLink,
  IconFile,
  IconHome,
  IconHomeCheck,
  IconLayoutDashboard,
  IconSlash,
  IconLayoutGrid,
  IconList,
  IconMinus,
  IconPencil,
  IconPhoto,
  IconRefresh,
  IconSearch,
  IconSettings,
  IconSitemap,
  IconSquare,
  IconTicket,
  IconUsers,
  IconX,
  IconDatabase,
  IconDevices,
  IconLink,
  IconNetwork,
  IconRouter,
  IconServer,
  IconWall,
  IconWifi,
  IconCube,
  IconPaperclip,
} from '@tabler/icons-react';

const ICONES = {
  accueil: IconHome,
  // NAV-1 : la page affichée devient l'accueil de l'onglet
  'accueil-fixer': IconHomeCheck,
  tableau: IconLayoutDashboard,
  clients: IconBuilding,
  tickets: IconTicket,
  contacts: IconUsers,
  modifier: IconPencil,
  externe: IconExternalLink,
  recherche: IconSearch,
  image: IconPhoto,
  fichier: IconFile,
  audit: IconClipboardCheck,
  schema: IconSitemap,
  reglages: IconSettings,
  actualiser: IconRefresh,
  'sans-objet': IconCircleOff,
  taches: IconListCheck,
  chevron: IconChevronRight,
  'chevron-bas': IconChevronDown,
  'barre-oblique': IconSlash,
  'vue-cartes': IconLayoutGrid,
  'vue-lignes': IconList,
  reduire: IconMinus,
  agrandir: IconSquare,
  restaurer: IconCopy,
  fermer: IconX,
  // schéma réseau : un genre d'équipement = une icône
  box: IconRouter,
  parefeu: IconWall,
  switch: IconNetwork,
  serveur: IconServer,
  nas: IconDatabase,
  wifi: IconWifi,
  equipement: IconDevices,
  'machine-virtuelle': IconCube,
  internet: IconCloud,
  routeur: IconArrowsRightLeft,
  poste: IconDeviceDesktop,
  imprimante: IconPrinter,
  telephone: IconPhone,
  camera: IconDeviceCctv,
  onduleur: IconBatteryCharging,
  lien: IconLink,
  alerte: IconAlertTriangleFilled,
  succes: IconCircleCheck,
  info: IconInfoCircle,
  erreur: IconAlertCircle,
  retablir: IconArrowBackUp,
  systeme: IconAppWindow,
  projet: IconBriefcase,
  notes: IconNotes,
  web: IconWorld,
  precedent: IconArrowLeft,
  suivant: IconArrowRight,
  calendrier: IconCalendar,
  ajouter: IconPlus,
  supprimer: IconTrash,
  dupliquer: IconCopyPlus,
  // schéma réseau : zoom du plan (ICO-4 : une action, une icône)
  'zoom-plus': IconZoomIn,
  'zoom-moins': IconZoomOut,
  ajuster: IconArrowsMaximize,
  // TIC-2 : ticket en retard (échéance dépassée), ticket en attente
  // PRJ-2 : pièces jointes d'un projet
  'piece-jointe': IconPaperclip,
};

export type NomIcone = keyof typeof ICONES;

/**
 * ICO-3 : 16 par défaut ; 14 séparateur du fil d'Ariane ; 20 dans la barre ; 24 repère d'une
 * carte ; 36 état vide. Trait 1.8, 1.5 à partir de 24 et pour les boutons de fenêtre (`fin`).
 */
export function Icone({ nom, taille = 16, fin = false }: { nom: NomIcone; taille?: 14 | 16 | 20 | 24 | 36; fin?: boolean }) {
  const Dessin = ICONES[nom];
  return <Dessin size={taille} stroke={fin || taille >= 24 ? 1.5 : 1.8} aria-hidden="true" />;
}

/** Anneau d'avancement (PRJ-1) : un cercle qui se remplit de 0 à 100 %, peint de la couleur courante. */
export function Anneau({ pourcent, taille = 22 }: { pourcent: number; taille?: number }) {
  return (
    <svg viewBox="0 0 24 24" width={taille} height={taille} aria-hidden="true">
      <circle className="uc-anneau__fond" cx="12" cy="12" r="9" pathLength="100" />
      <circle className="uc-anneau__avance" cx="12" cy="12" r="9" pathLength="100" strokeDasharray={`${pourcent} 100`} transform="rotate(-90 12 12)" />
    </svg>
  );
}
