"""app.ico : symbole blanc sur plaque anthracite arrondie (seule forme lisible sur barre des tâches claire ET sombre, Explorateur,
barre de titre), 9 tailles (16..256), chaque taille dessinée nativement (generer-logo.plaque).
BMP 32 bits + masque pour 16..128 (compatible partout), PNG pour 256.
Usage : python generer-ico.py [chemin.ico ...]   sans argument : écrit assets/brand/app.ico seul.
Distribuer ensuite : copier app.ico vers la racine et plugins/*/ (une copie par crate, référencée par app.rc), SAUF plugins/rust-capture/
(icône propre : generer-ico-capture.py) ; plugins/rtaskmgr-win32, rust-explorer et rust-photos ont aussi la leur."""
import struct, io, sys, os
sys.dont_write_bytecode = True
import importlib.util  # le fichier a un tiret : chargement par chemin
_sp = importlib.util.spec_from_file_location('logo', os.path.join(os.path.dirname(os.path.abspath(__file__)), 'generer-logo.py'))
_m = importlib.util.module_from_spec(_sp); _sp.loader.exec_module(_m)
plaque = _m.plaque

TAILLES = [16, 20, 24, 32, 40, 48, 64, 128, 256]


def construire():
    ents = []
    for n in TAILLES:
        im = plaque(n, 0.80 if n <= 24 else 0.74 if n <= 48 else 0.68)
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
    for p in (sys.argv[1:] or [os.path.join(ici, 'app.ico')]):
        open(p, 'wb').write(ico)
        print(p, len(ico))
