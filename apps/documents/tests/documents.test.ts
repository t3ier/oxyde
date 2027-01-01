import { afterEach, describe, expect, it, vi } from 'vitest';

import { ecrireJusquAJour } from '../src/doc/edition';
import { nomPdfPropose } from '../src/doc/emplacement';
import { enregistrerImages, isSupportedImage, prepareImage } from '../src/doc/images';

const PNG = new Uint8Array([0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a, 1, 2, 3]);
const JPEG = new Uint8Array([0xff, 0xd8, 0xff, 0xe0, 1, 2, 3, 4, 5]);

describe('import d’images', () => {
  afterEach(() => vi.unstubAllGlobals());

  it('accepte le PNG et le SVG exportés par Blueprint, le SVG sans y toucher', async () => {
    const svg = '<svg xmlns="http://www.w3.org/2000/svg" width="10" height="10"/>';
    const fichier = new File([svg], 'Schéma été.svg', { type: 'image/svg+xml' });
    expect(isSupportedImage(fichier)).toBe(true);
    const { ext, data } = await prepareImage(fichier);
    expect([ext, new TextDecoder().decode(data)]).toEqual(['svg', svg]);
  });

  it('garde un vrai PNG tel quel et redessine un JPEG nommé « .png »', async () => {
    const dessin = vi.fn();
    vi.stubGlobal('createImageBitmap', async () => ({ width: 10, height: 10, close() {} }));
    vi.stubGlobal('document', { createElement: () => ({ getContext: () => ({ drawImage: dessin }), toBlob: (cb: (b: Blob) => void) => cb(new Blob([PNG])) }) });
    expect(new Uint8Array((await prepareImage(new File([PNG], 'a.png'))).data)).toEqual(PNG);
    expect(dessin).not.toHaveBeenCalled();
    const { ext, data } = await prepareImage(new File([JPEG], 'b.png'));
    expect(dessin).toHaveBeenCalledOnce();
    expect([ext, new Uint8Array(data)]).toEqual(['png', PNG]);
  });

  it('dit en français quel fichier est illisible, et garde les autres', async () => {
    vi.stubGlobal('createImageBitmap', async () => Promise.reject(new DOMException('The source image could not be decoded.')));
    const svg = new File(['<svg/>'], 'ok.svg');
    const r = await enregistrerImages([new File([JPEG], 'photo.jpg'), svg], async (ext) => `images/1.${ext}`);
    expect(r).toEqual({ fichiers: ['images/1.svg'], erreurs: ['photo.jpg : image illisible ou abîmée.'] });
  });
});

describe('enregistrement avant de fermer', () => {
  it('écrit de nouveau ce qui a changé pendant l’écriture', async () => {
    let [revision, ecrite, fois] = [1, 0, 0];
    const ecrire = async () => {
      const rev = revision;
      if (++fois === 1) revision++; // frappe pendant l'écriture
      ecrite = rev;
      return true;
    };
    expect(await ecrireJusquAJour(() => ecrite === revision, ecrire)).toBe(true);
    expect([fois, ecrite]).toEqual([2, 2]);
  });

  it('s’arrête à une écriture refusée et n’écrit rien quand tout est à jour', async () => {
    const refus = vi.fn(async () => false);
    expect(await ecrireJusquAJour(() => false, refus)).toBe(false);
    expect(refus).toHaveBeenCalledOnce();
    expect(await ecrireJusquAJour(() => true, refus)).toBe(true);
    expect(refus).toHaveBeenCalledOnce();
  });
});

it('le PDF proposé porte le nom du fichier, ancien ou nouveau', () => {
  expect(nomPdfPropose('C:\\Été\\Réseau v1.2.oxydoc', {})).toBe('Réseau v1.2');
  expect(nomPdfPropose('C:/a/Ancien.AUDIT', {})).toBe('Ancien');
});
