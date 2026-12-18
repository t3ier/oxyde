"""Logo Oxyde : un anneau coupé en deux par une fente oblique, les deux moitiés décalées (la « rupture » de l'oxyde).
Strictement monochrome : variante « anthracite » #2B2F36 pour fonds clairs, variante « blanc »
#FFFFFF / #E6E8EB pour fonds sombres ; deux facettes nettes en niveaux de gris (pas de relief 3D lissé, aucune teinte).
Produit : oxyde.png (anthracite, transparent, 1024), oxyde-blanc.png (blanc, transparent, 1024), oxyde-plaque.png (symbole blanc
sur plaque anthracite arrondie, 1024) et, pour generer-ico.py, symbole(n, ss, variante) et plaque(n) (géométrie simplifiée sous 32 px).
Usage : python generer-logo.py   (Pillow + numpy requis ; aucune autre dépendance)"""
import numpy as np
from PIL import Image
import os

def hexa(h):
    return np.array([int(h[i:i + 2], 16) for i in (1, 3, 5)]) / 255


# (moitié haut-gauche, sa facette extérieure claire, moitié bas-droite, sa facette intérieure sombre, point central)
PALETTES = {
    'anthracite': tuple(hexa(c) for c in ('#2B2F36', '#444A54', '#2B2F36', '#1E2126', '#2B2F36')),
    'blanc': tuple(hexa(c) for c in ('#FFFFFF', '#FFFFFF', '#E6E8EB', '#CBCFD5', '#FFFFFF')),
}


def lerp(a, b, t):
    return a + (b - a) * t[..., None]


def symbole(n, ss=4, variante='anthracite'):
    """Symbole RGBA (n x n, fond transparent), rendu en sur-échantillonnage ss."""
    A1, A2, B1, B2, PT = PALETTES[variante]
    N = n * ss
    y, x = np.mgrid[0:N, 0:N].astype(np.float64)
    x = (x + 0.5) / N * 2 - 1
    y = (y + 0.5) / N * 2 - 1  # -1..1, y vers le bas
    petit = n <= 32
    R, r = (0.92, 0.50) if not petit else (0.94, 0.46)  # rayon extérieur / intérieur
    gap = 0.17 if not petit else 0.24                   # largeur de la fente
    shift = 0.09 if not petit else 0.06                 # glissement de chaque moitié le long de la fente
    # fente : bande le long de la direction (1,-1) ; u = distance signée à l'axe de la fente
    d = np.array([1, -1]) / np.sqrt(2)
    nrm = np.array([1, 1]) / np.sqrt(2)
    u = x * nrm[0] + y * nrm[1]
    v = x * d[0] + y * d[1]

    def anneau(cx, cy):
        rr = np.hypot(x - cx, y - cy)
        return (rr <= R) & (rr >= r)

    out = np.zeros((N, N, 4))
    # les deux moitiés glissent le long de la fente (cisaillement) : haut-gauche vers le bas-gauche, bas-droite vers le haut-droit
    for sg in (-1, 1):
        cx, cy = -sg * shift * d[0], -sg * shift * d[1]
        rr = np.hypot(x - cx, y - cy)
        m = (rr <= R) & (rr >= r) & ((u * sg) >= gap / 2)
        vv = (x - cx) * d[0] + (y - cy) * d[1]
        if sg < 0:
            col = np.broadcast_to(A1, (N, N, 3)).copy()
            if not petit:  # facette nette sur la bande extérieure, côté lumière
                col = np.where((rr > R - 0.13)[..., None], A2, col)
        else:
            col = np.broadcast_to(B1, (N, N, 3)).copy()
            if not petit:  # facette nette sur la bande intérieure, côté ombre
                col = np.where((rr < r + 0.13)[..., None], B2, col)
        out[m, :3] = col[m]
        out[m, 3] = 1
    # le point d'oxyde au centre : disque plein (aucun reflet)
    dot = np.hypot(x, y) <= (0.15 if not petit else 0.19)
    out[dot, :3] = PT
    out[dot, 3] = 1
    # sur-échantillonnage : moyenne pondérée par l'alpha (pas de liseré sombre)
    a = out[..., 3:4]
    pm = np.concatenate([out[..., :3] * a, a], axis=2).reshape(n, ss, n, ss, 4).mean((1, 3))
    A = pm[..., 3:4]
    rgb = np.where(A > 1e-6, pm[..., :3] / np.maximum(A, 1e-6), 0)
    res = np.concatenate([rgb, A], axis=2)
    return Image.fromarray((np.clip(res, 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')


def plaque(n=1024, marge=0.68):
    """Symbole blanc sur plaque anthracite arrondie : la seule forme lisible sur fond clair ET sombre (icône Windows, vignettes)."""
    ss = 8 if n <= 64 else 2
    N = n * ss
    y, x = np.mgrid[0:N, 0:N].astype(np.float64)
    x = (x + 0.5) / N * 2 - 1
    y = (y + 0.5) / N * 2 - 1
    s, k = 0.96, 0.40  # demi-côté, rayon d'angle (relatif au demi-côté) : discret
    qx = np.abs(x) - (s - k * s)
    qy = np.abs(y) - (s - k * s)
    dist = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - k * s
    cov = np.clip(0.5 - dist * N / 2, 0, 1)
    g = (y + 1) / 2
    top, bot = hexa('#343941'), hexa('#23262C')  # anthracite, léger dégradé vertical neutre
    base = lerp(top, bot, g)
    img = np.concatenate([base, cov[..., None]], axis=2)
    pm = (img * np.concatenate([np.ones((N, N, 3)), np.ones((N, N, 1))], 2))
    # alpha prémultiplié -> réduction
    a = pm[..., 3:4]
    q = np.concatenate([pm[..., :3] * a, a], 2).reshape(n, ss, n, ss, 4).mean((1, 3))
    A = q[..., 3:4]
    fond = Image.fromarray((np.clip(np.concatenate([q[..., :3] / np.maximum(A, 1e-6), A], 2), 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')
    m = round(n * marge)
    # le symbole n'est pas symétrique (les deux moitiés glissent le long de la fente) : on centre son ENCRE, pas sa boîte, au quart de
    # pixel près (dessin 4x plus grand, collé encre au centre, puis réduit)
    K = 4
    sym = symbole(m * K, 2, 'blanc')
    a = np.asarray(sym)[..., 3] > 127
    ys, xs = np.where(a)
    cx, cy = (xs.min() + xs.max() + 1) / 2, (ys.min() + ys.max() + 1) / 2
    big = Image.new('RGBA', (n * K, n * K), (0, 0, 0, 0))
    big.alpha_composite(sym, (round(n * K / 2 - cx), round(n * K / 2 - cy)))
    pa = np.asarray(big).astype(np.float64) / 255
    pm = np.concatenate([pa[..., :3] * pa[..., 3:4], pa[..., 3:4]], 2).reshape(n, K, n, K, 4).mean((1, 3))
    A2 = pm[..., 3:4]
    rgb2 = np.where(A2 > 1e-6, pm[..., :3] / np.maximum(A2, 1e-6), 0)
    sym = Image.fromarray((np.clip(np.concatenate([rgb2, A2], 2), 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')
    fond.alpha_composite(sym)
    return fond


if __name__ == '__main__':
    ici = os.path.dirname(os.path.abspath(__file__))
    symbole(1024, 3).save(os.path.join(ici, 'oxyde.png'))
    symbole(1024, 3, 'blanc').save(os.path.join(ici, 'oxyde-blanc.png'))
    plaque(1024).save(os.path.join(ici, 'oxyde-plaque.png'))
    print('oxyde.png, oxyde-blanc.png, oxyde-plaque.png')
