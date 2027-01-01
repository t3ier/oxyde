// Préparation des images avant insertion : orientation EXIF appliquée et taille limitée
// pour garder des fichiers .audit et des PDF raisonnables.

const MAX_SIDE = 2200;

export const IMAGE_ACCEPT = '.png,.jpg,.jpeg,.svg,.gif,.heic,.heif';

/** Liste des formats acceptés, dite à l'utilisateur quand un fichier est écarté. */
export const FORMATS_ACCEPTES = 'Formats acceptés : PNG, JPG, SVG, GIF, HEIC.';

export function isSupportedImage(file: File): boolean {
  return /\.(png|jpe?g|svg|gif|heic|heif)$/i.test(file.name) || /^image\/(png|jpeg|svg\+xml|gif|heic|heif)$/.test(file.type);
}

function extOf(file: File): string {
  const m = file.name.match(/\.([a-z0-9]+)$/i);
  if (m) return m[1].toLowerCase();
  if (file.type === 'image/png') return 'png';
  if (file.type === 'image/jpeg') return 'jpg';
  if (file.type === 'image/svg+xml') return 'svg';
  if (file.type === 'image/gif') return 'gif';
  if (file.type === 'image/heic' || file.type === 'image/heif') return 'heic';
  return '';
}

const SIGNATURE_PNG = [0x89, 0x50, 0x4e, 0x47, 0x0d, 0x0a, 0x1a, 0x0a];

/** Le contenu est bien celui d'un PNG, quel que soit le nom du fichier. */
export async function estUnPng(file: Blob): Promise<boolean> {
  const debut = new Uint8Array(await file.slice(0, 8).arrayBuffer());
  return SIGNATURE_PNG.every((octet, i) => debut[i] === octet);
}

export async function prepareImage(file: File): Promise<{ ext: string; data: ArrayBuffer }> {
  const ext = extOf(file);
  if (ext === 'svg' || ext === 'gif') return { ext, data: await file.arrayBuffer() };
  // WebView2 ne lit pas le HEIC ; l'hôte le convertit en JPEG (WIC de Windows : orientation,
  // même taille maximale, voir ua-donnees/src/heic.rs) et ne garde que le JPEG
  if (ext === 'heic' || ext === 'heif') return { ext, data: await file.arrayBuffer() };
  const isPng = ext === 'png';
  const bitmap = await createImageBitmap(file, { imageOrientation: 'from-image' }).catch(() => {
    throw new Error('image illisible ou abîmée.');
  });
  const scale = Math.min(1, MAX_SIDE / Math.max(bitmap.width, bitmap.height));
  // Une capture PNG de taille raisonnable est conservée telle quelle (pas de perte).
  // Un JPEG ou un WebP nommé « .png » passe par le dessin : Typst le refuserait, et tout le document avec.
  if (isPng && scale === 1 && file.size < 2_500_000 && (await estUnPng(file))) {
    bitmap.close();
    return { ext: 'png', data: await file.arrayBuffer() };
  }
  const canvas = document.createElement('canvas');
  canvas.width = Math.round(bitmap.width * scale);
  canvas.height = Math.round(bitmap.height * scale);
  const ctx = canvas.getContext('2d')!;
  ctx.imageSmoothingQuality = 'high';
  if (!isPng) {
    // fond blanc d'une photo enregistrée en JPEG (donnée de l'image, pas une couleur de l'écran)
    ctx.fillStyle = 'white';
    ctx.fillRect(0, 0, canvas.width, canvas.height);
  }
  ctx.drawImage(bitmap, 0, 0, canvas.width, canvas.height);
  bitmap.close();
  const blob = await new Promise<Blob | null>((resolve) => canvas.toBlob(resolve, isPng ? 'image/png' : 'image/jpeg', 0.88));
  if (!blob) throw new Error(`Impossible de lire l'image ${file.name}`);
  return { ext: isPng ? 'png' : 'jpg', data: await blob.arrayBuffer() };
}

/**
 * Prépare et enregistre chaque fichier d'une sélection, un par un : un fichier refusé (photo HEIC
 * illisible, par exemple) ne retient pas les suivants. Rend les chemins enregistrés, dans l'ordre,
 * et un message par fichier refusé (« nom : raison »).
 */
export async function enregistrerImages(
  files: File[],
  enregistrer: (ext: string, data: ArrayBuffer) => Promise<string>,
  preparer: (file: File) => Promise<{ ext: string; data: ArrayBuffer }> = prepareImage,
): Promise<{ fichiers: string[]; erreurs: string[] }> {
  const fichiers: string[] = [];
  const erreurs: string[] = [];
  for (const f of files) {
    try {
      const { ext, data } = await preparer(f);
      fichiers.push(await enregistrer(ext, data));
    } catch (e) {
      erreurs.push(`${f.name} : ${e instanceof Error ? e.message : String(e)}`);
    }
  }
  return { fichiers, erreurs };
}
