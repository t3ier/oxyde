import { defineConfig } from 'vite';
import react from '@vitejs/plugin-react';

export default defineConfig({
  base: './',
  plugins: [react()],
  // le dessin du schéma vient de l'application voisine : un seul React et une seule bibliothèque d'icônes
  resolve: { dedupe: ['react', 'react-dom', '@tabler/icons-react'] },
  server: { port: 5176, strictPort: true },
  build: { outDir: 'dist', emptyOutDir: true, chunkSizeWarningLimit: 2000 },
});
