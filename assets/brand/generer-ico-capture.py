"""app-capture.ico : l'icône du module Capture d'écran, dans le dessin d'Oxyde (même plaque anthracite arrondie, même blanc, même
point central) avec un viseur : quatre équerres de cadrage autour du point d'oxyde. Les deux équerres haut-gauche / bas-droite sont
blanches, les deux autres en gris clair, comme les deux moitiés de l'anneau du logo.
Source de VÉRITÉ de plugins/rust-capture/app.ico : ne jamais y recopier app.ico d'Oxyde (le test de charte `capture_icon_is_its_own`
le vérifie). Pour la changer : modifier ce fichier, puis  python generer-ico-capture.py  et copier assets/brand/app-capture.ico
vers plugins/rust-capture/app.ico.
Usage : python generer-ico-capture.py [chemin.ico ...]   sans argument : écrit assets/brand/app-capture.ico seul."""
import struct, io, sys, os
sys.dont_write_bytecode = True
import importlib.util
import numpy as np
from PIL import Image
_sp = importlib.util.spec_from_file_location('logo', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'generer-logo.py'))
_m = importlib.util.module_from_spec(_sp); _sp.loader.exec_module(_m)
hexa, lerp = _m.hexa, _m.lerp

TAILLES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
BLANC, GRIS, POINT = hexa('#FFFFFF'), hexa('#CBCFD5'), hexa('#FFFFFF')


def viseur(n, ss=4):
    """Le viseur (RGBA n x n, fond transparent) : quatre équerres et le point central."""
    petit = n <= 32
    N = n * ss
    y, x = np.mgrid[0:N, 0:N].astype(np.float64)
    x = (x + 0.5) / N * 2 - 1
    y = (y + 0.5) / N * 2 - 1
    half = 0.94 if petit else 0.92          # demi-côté du cadre
    thick = 0.30 if petit else 0.22         # épaisseur des équerres
    cut = 0.40 if petit else 0.30           # |x| ou |y| sous cette valeur : le milieu du côté est évacué
    ax, ay = np.abs(x), np.abs(y)
    cheb = np.maximum(ax, ay)
    # coin extérieur arrondi (rayon 0.14) pour rester dans la plaque arrondie
    rad = 0.14
    qx, qy = ax - (half - rad), ay - (half - rad)
    sdf = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - rad
    ring = (sdf <= 0) & (cheb >= half - thick)
    arms = ring & ((ax >= half - thick) | (ay >= half - thick)) & ((ax >= half - thick) & (ay >= cut) | (ay >= half - thick) & (ax >= cut))
    out = np.zeros((N, N, 4))
    diag = (x * y) < 0                       # haut-droit et bas-gauche (y vers le bas : x*y<0)
    col = np.where(diag[..., None], GRIS, BLANC)
    out[arms, :3] = col[arms]
    out[arms, 3] = 1
    dot = np.hypot(x, y) <= (0.19 if petit else 0.16)
    out[dot, :3] = POINT
    out[dot, 3] = 1
    a = out[..., 3:4]
    pm = np.concatenate([out[..., :3] * a, a], axis=2).reshape(n, ss, n, ss, 4).mean((1, 3))
    A = pm[..., 3:4]
    rgb = np.where(A > 1e-6, pm[..., :3] / np.maximum(A, 1e-6), 0)
    return Image.fromarray((np.clip(np.concatenate([rgb, A], axis=2), 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')


def plaque(n, marge):
    """La plaque d'Oxyde (generer-logo.plaque) avec le viseur à la place de l'anneau."""
    ss = 8 if n <= 64 else 2
    N = n * ss
    y, x = np.mgrid[0:N, 0:N].astype(np.float64)
    x = (x + 0.5) / N * 2 - 1
    y = (y + 0.5) / N * 2 - 1
    s, k = 0.96, 0.40
    qx = np.abs(x) - (s - k * s)
    qy = np.abs(y) - (s - k * s)
    dist = np.hypot(np.maximum(qx, 0), np.maximum(qy, 0)) + np.minimum(np.maximum(qx, qy), 0) - k * s
    cov = np.clip(0.5 - dist * N / 2, 0, 1)
    base = lerp(hexa('#343941'), hexa('#23262C'), (y + 1) / 2)
    img = np.concatenate([base, cov[..., None]], axis=2)
    a = img[..., 3:4]
    q = np.concatenate([img[..., :3] * a, a], 2).reshape(n, ss, n, ss, 4).mean((1, 3))
    A = q[..., 3:4]
    fond = Image.fromarray((np.clip(np.concatenate([q[..., :3] / np.maximum(A, 1e-6), A], 2), 0, 1) * 255 + 0.5).astype(np.uint8), 'RGBA')
    m = round(n * marge)
    sym = viseur(m, 4)
    fond.alpha_composite(sym, ((n - m) // 2, (n - m) // 2))  # le viseur est symétrique : sa boîte est centrée
    return fond


def construire():
    ents = []
    for n in TAILLES:
        im = plaque(n, 0.80 if n <= 24 else 0.72 if n <= 48 else 0.66)
        if n == 256:
            b = io.BytesIO(); im.save(b, 'PNG'); data = b.getvalue()
        else:
            px = im.load(); rows = []; mask = []; stride = ((n + 31) // 32) * 4
            for yy in range(n - 1, -1, -1):
                mk = bytearray(stride)
                for xx in range(n):
                    r, g, b_, a = px[xx, yy]
                    rows.append(bytes((b_, g, r, a)))
                    if a < 128:
                        mk[xx // 8] |= 0x80 >> (xx % 8)
                mask.append(bytes(mk))
            data = struct.pack('<IiiHHIIiiII', 40, n, n * 2, 1, 32, 0, 0, 0, 0, 0, 0) + b''.join(rows) + b''.join(mask)
        ents.append((n, data))
    out = struct.pack('<HHH', 0, 1, len(ents)); off = 6 + 16 * len(ents); body = b''
    for n, d in ents:
        out += struct.pack('<BBBBHHII', n % 256, n % 256, 0, 0, 1, 32, len(d), off + len(body)); body += d
    return out + body


if __name__ == '__main__':
    ico = construire()
    ici = os.path.dirname(os.path.abspath(__file__))
    for p in (sys.argv[1:] or [os.path.join(ici, 'app-capture.ico')]):
        open(p, 'wb').write(ico)
        print(p, len(ico))
    plaque(256, 0.66).save(os.path.join(os.environ.get('TEMP', '.'), 'capture-256.png'))
