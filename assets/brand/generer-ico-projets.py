"""app-projets.ico : l'icône du module Gestion de projets, dans le dessin d'Oxyde (même plaque anthracite arrondie, même blanc, même
point central) avec un dossier : l'onglet en gris clair, le corps en contour blanc, comme les deux moitiés de l'anneau du logo.
Source de VÉRITÉ de plugins/rust-projets/app.ico (test de charte `module_icons_are_their_own`).
Usage : python generer-ico-projets.py   puis copier app-projets.ico vers plugins/rust-projets/app.ico."""
import os, sys, importlib.util
sys.dont_write_bytecode = True
import numpy as np
from PIL import Image

ici = os.path.dirname(os.path.abspath(__file__))
_sp = importlib.util.spec_from_file_location('capture', os.path.join(ici, 'generer-ico-capture.py'))
_c = importlib.util.module_from_spec(_sp); _sp.loader.exec_module(_c)


def dossier(n, ss=4):
    """Le dossier (RGBA n x n, fond transparent)."""
    petit = n <= 32
    N = n * ss
    y, x = np.mgrid[0:N, 0:N].astype(np.float64)
    x = (x + 0.5) / N * 2 - 1
    y = (y + 0.5) / N * 2 - 1

    def boite(x0, y0, x1, y1, r):
        cx, cy, hx, hy = (x0 + x1) / 2, (y0 + y1) / 2, (x1 - x0) / 2, (y1 - y0) / 2
        qx, qy = np.abs(x - cx) - (hx - r), np.abs(y - cy) - (hy - r)
        return np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - r

    t = 0.24 if petit else 0.17
    corps = boite(-0.94, -0.46, 0.94, 0.80, 0.16)
    contour = (corps <= 0) & (corps >= -t)
    onglet = (boite(-0.94, -0.80, -0.04, -0.20, 0.14) <= 0) & (corps > 0)
    out = np.zeros((N, N, 4))
    out[onglet, :3], out[onglet, 3] = _c.GRIS[:3], 1
    out[contour, :3], out[contour, 3] = _c.BLANC[:3], 1
    point = np.hypot(x, y - 0.17) <= (0.20 if petit else 0.16)
    out[point, :3], out[point, 3] = _c.POINT[:3], 1
    a = out[..., 3:4]
    pm = np.concatenate([out[..., :3] * a, a], axis=2).reshape(n, ss, n, ss, 4).mean((1, 3))
    A = pm[..., 3:4]
    rgb = np.where(A > 1e-6, pm[..., :3] / np.maximum(A, 1e-6), 0)
    return Image.fromarray((np.clip(np.concatenate([rgb, A], axis=2), 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')


if __name__ == '__main__':
    _c.viseur = dossier  # même plaque et même format d'icône, autre symbole
    ico = _c.construire()
    open(os.path.join(ici, 'app-projets.ico'), 'wb').write(ico)
    _c.plaque(256, 0.66).save(os.path.join(os.environ.get('TEMP', '.'), 'projets-256.png'))
    _c.plaque(32, 0.72).resize((128, 128), Image.NEAREST).save(os.path.join(os.environ.get('TEMP', '.'), 'projets-32.png'))
    print(len(ico))
