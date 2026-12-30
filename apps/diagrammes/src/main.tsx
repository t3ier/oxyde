import { createRoot } from 'react-dom/client';

import App from './App';
import { barreDeFenetre } from './hote';
import '../../documents/src/theme/tokens.css';
import '../../documents/src/theme/oxyde.css';
import './styles.css';

const sombre = window.matchMedia('(prefers-color-scheme: dark)');
const appliquer = () => (document.documentElement.dataset.ucTheme = sombre.matches ? 'sombre' : 'clair');
sombre.addEventListener('change', appliquer);
appliquer();
barreDeFenetre();
createRoot(document.getElementById('root')!).render(<App />);

// un fichier déposé hors d'une zone prévue ne doit pas être ouvert à la place de l'application
for (const type of ['dragover', 'drop'] as const) window.addEventListener(type, (e) => e.dataTransfer?.types.includes('Files') && e.preventDefault());
