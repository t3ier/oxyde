// en tout premier : pose window.api (hôte Tauri)
import './hote';
import { createRoot } from 'react-dom/client';
import App from './App';
import { barreDeFenetre } from './fenetre';
import '../theme/tokens.css';
import '../theme/partages.css';
import './composants.css';
import '../theme/messages.css';
import './styles.css';
// en dernier : la charte d'Oxyde l'emporte
import '../theme/oxyde.css';

// le thème suit celui de Windows
const sombre = window.matchMedia('(prefers-color-scheme: dark)');
const poser = () => void (document.documentElement.dataset.ucTheme = sombre.matches ? 'sombre' : 'clair');
poser();
sombre.addEventListener('change', poser);
barreDeFenetre();

createRoot(document.getElementById('root')!, {
  onUncaughtError: (erreur, info) => console.error("Erreur d'affichage non rattrapée :", erreur, info.componentStack ?? ''),
  onCaughtError: () => {},
}).render(<App />);

// un fichier déposé hors d'une zone prévue ne doit pas être ouvert à la place de l'application
for (const type of ['dragover', 'drop'] as const) window.addEventListener(type, (e) => e.dataTransfer?.types.includes('Files') && e.preventDefault());
