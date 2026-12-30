"""Les icônes d'Oxyde et de ses applications : un carré arrondi du même bleu pour toutes et un symbole blanc net propre à chacune, lisible
à 16 px comme à 256. Source de VÉRITÉ des app.ico (tests de charte `*_icon_is_its_own`) : ce script écrit les .ico de
assets/brand et les copie à leur place. Usage : python generer-ico.py"""
import os, runpy, shutil
from PIL import Image, ImageDraw

BLEU = (59, 85, 230, 255)  # le bleu principal de la charte, pour toutes les applications
BLANC = (255, 255, 255, 255)
TAILLES = [16, 20, 24, 32, 40, 48, 64, 128, 256]
K = 1024  # dessiné en grand puis réduit
ICI = os.path.dirname(os.path.abspath(__file__))
RACINE = os.path.dirname(os.path.dirname(ICI))


def trait(d, points, largeur, couleur):
    """Une ligne brisée à bouts ronds."""
    d.line(points, fill=couleur, width=largeur, joint='curve')
    for x, y in (points[0], points[-1]):
        d.ellipse([x - largeur / 2, y - largeur / 2, x + largeur / 2, y + largeur / 2], fill=couleur)


def oxyde(im, petit):
    """Le logo lui-même (generer-logo.py), en blanc sur la plaque, centré sur son encre (les deux moitiés sont décalées)."""
    logo = runpy.run_path(os.path.join(ICI, 'generer-logo.py'))['symbole']
    cote = 760 if petit else 680
    # sous 32 px le logo a sa géométrie simplifiée, choisie d'après la taille demandée
    sym = logo(32 if petit else cote, 8 if petit else 3, 'blanc').resize((cote, cote), Image.LANCZOS)
    g, h, dr, bas = sym.getchannel('A').point(lambda a: 255 if a > 127 else 0).getbbox()
    im.alpha_composite(sym, ((K - g - dr) // 2, (K - h - bas) // 2))


def capture(d, petit, _plaque):
    """Les quatre coins d'une zone et son point."""
    a, b, l, e = (192, 832, 220, 112) if petit else (232, 792, 180, 80)
    for x, y, sx, sy in ((a, a, 1, 1), (b, a, -1, 1), (a, b, 1, -1), (b, b, -1, -1)):
        trait(d, [(x, y + sy * l), (x, y), (x + sx * l, y)], e, BLANC)
    r = 104 if petit else 96
    d.ellipse([512 - r, 512 - r, 512 + r, 512 + r], fill=BLANC)


def photos(d, petit, _plaque):
    """Deux sommets et le soleil."""
    g, dr, bas = (112, 912, 804) if petit else (172, 852, 768)
    d.polygon([(g, bas), (412, 368), (560, 572), (662, 456), (dr, bas)], fill=BLANC)
    r = 104 if petit else 84
    d.ellipse([704 - r, 300 - r, 704 + r, 300 + r], fill=BLANC)


def projets(d, petit, plaque):
    """Un dossier et une coche."""
    g, dr, haut, bas = (120, 904, 208, 832) if petit else (184, 840, 248, 784)
    d.rounded_rectangle([g, haut, g + (dr - g) * 0.46, haut + 260], radius=56, fill=(190, 200, 255, 255))  # l'onglet
    d.rounded_rectangle([g, haut + 120, dr, bas], radius=64, fill=BLANC)
    cx, cy = (g + dr) / 2, (haut + 120 + bas) / 2
    trait(d, [(cx - 172, cy + 4), (cx - 48, cy + 124), (cx + 180, cy - 112)], 92 if petit else 68, plaque)


def documents(d, petit, plaque):
    """Une page au coin replié et ses lignes."""
    g, h, dr, bas, pli = (240, 168, 784, 856, 176) if petit else (268, 196, 756, 828, 156)
    d.polygon([(g, h), (dr - pli, h), (dr, h + pli), (dr, bas), (g, bas)], fill=BLANC)
    d.polygon([(dr - pli, h), (dr, h + pli), (dr - pli, h + pli)], fill=(190, 200, 255, 255))
    e = 92 if petit else 56
    for y, fin in ((0.48, 1.0), (0.64, 1.0), (0.80, 0.6)):
        yy = h + (bas - h) * y
        trait(d, [(g + 100, yy), (g + 100 + (dr - g - 200) * fin, yy)], e, plaque)


def diagrammes(d, petit, plaque):
    """Une boîte reliée à deux autres."""
    boites = [(372, 196, 652, 396), (176, 628, 456, 828), (568, 628, 848, 828)] if not petit else [(344, 160, 680, 408), (128, 616, 464, 864), (560, 616, 896, 864)]
    e = 84 if petit else 48
    haut, bas_g, bas_d = boites
    y = (haut[3] + bas_g[1]) / 2
    xg, xd, xh = (bas_g[0] + bas_g[2]) / 2, (bas_d[0] + bas_d[2]) / 2, (haut[0] + haut[2]) / 2
    trait(d, [(xh, haut[3]), (xh, y)], e, BLANC)
    trait(d, [(xg, bas_g[1]), (xg, y), (xd, y), (xd, bas_d[1])], e, BLANC)
    for b in boites:
        d.rectangle(b, fill=BLANC)


def icone(symbole, plaque, n):
    im = Image.new('RGBA', (K, K), (0, 0, 0, 0))
    d = ImageDraw.Draw(im)
    petit = n <= 24
    marge = 0 if petit else 32
    d.rounded_rectangle([marge, marge, K - marge - 1, K - marge - 1], radius=224, fill=plaque)
    if symbole is oxyde:
        oxyde(im, petit)
    else:
        symbole(d, petit, plaque)
    return im.resize((n, n), Image.LANCZOS)


ICONES = [
    ('app.ico', oxyde, BLEU, ['app.ico', 'plugins/debloat/app.ico', 'plugins/cleanup/app.ico']),
    ('app-capture.ico', capture, BLEU, ['plugins/rust-capture/app.ico']),
    ('app-photos.ico', photos, BLEU, ['plugins/rust-photos/app.ico']),
    ('app-projets.ico', projets, BLEU, ['plugins/rust-projets/app.ico']),
    ('app-documents.ico', documents, BLEU, ['apps/documents/src-tauri/icons/icon.ico']),
    ('app-diagrammes.ico', diagrammes, BLEU, ['apps/diagrammes/src-tauri/icons/icon.ico']),
]

if __name__ == '__main__':
    planche = Image.new('RGBA', (840, 220 * len(ICONES)), (245, 246, 248, 255))
    for ligne, (nom, symbole, plaque, copies) in enumerate(ICONES):
        images = [icone(symbole, plaque, n) for n in TAILLES]
        fichier = os.path.join(ICI, nom)
        images[-1].save(fichier, format='ICO', sizes=[(n, n) for n in TAILLES], append_images=images[:-1])
        for c in copies:
            shutil.copyfile(fichier, os.path.join(RACINE, c))
        # planche de contrôle : grande taille, puis les petites agrandies sans lissage
        y = 220 * ligne + 14
        planche.alpha_composite(images[-1].resize((192, 192), Image.LANCZOS), (16, y))
        for i, n in enumerate((48, 32, 16)):
            planche.alpha_composite(icone(symbole, plaque, n).resize((192, 192), Image.NEAREST), (228 + 204 * i, y))
    planche.save(os.path.join(os.environ.get('TEMP', '.'), 'icones-planche.png'))
