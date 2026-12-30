import { describe, expect, it } from 'vitest';

import { relire as relireSchema } from '../../documents/src/schema';
import { nouvelleForme } from '../src/formes';
import { supprimer as supprimerReseau } from '../src/reseau/operations';
import { aligner, annuler, copier, historique, noter, pageReseau, relire, retablir, supprimer, trace, type Lien, type Page } from '../src/modele';
import { echapper, mesureSimple, svgPage } from '../src/rendu';
import { redimensionner } from '../src/Toile';

const f = (id: string, x: number, y: number) => ({ ...nouvelleForme('rectangle', id, x, y), l: 100, h: 40 });
const lien: Lien = { id: 'l', a: { forme: 'a', cote: 'auto' }, b: { forme: 'b', cote: 'auto' }, texte: '', trait: '#000000', epaisseur: 1, tirets: false, debut: 'aucune', fin: 'fleche', route: 'angle' };
const page: Page = { id: 'p', nom: 'P', formes: [f('a', 0, 0), f('b', 300, 200)], liens: [lien] };

describe('diagramme', () => {
  it('trace une liaison à angles droits entre les côtés qui se regardent', () => {
    const t = trace(lien, new Map(page.formes.map((x) => [x.id, x])))!;
    expect(t[0]).toEqual({ x: 50, y: 40 });
    expect(t[t.length - 1]).toEqual({ x: 350, y: 200 });
    for (let i = 1; i < t.length; i++) expect(t[i].x === t[i - 1].x || t[i].y === t[i - 1].y).toBe(true);
  });
  it('supprime les liaisons avec leur forme', () => expect(supprimer(page, new Set(['a'])).liens).toEqual([]));
  it('copie les liaisons entre les formes copiées, avec de nouveaux identifiants', () => {
    const c = copier(page, new Set(['a', 'b']));
    expect(c.liens).toHaveLength(1);
    expect((c.liens[0].a as { forme: string }).forme).toBe(c.formes[0].id);
    expect(c.formes[0].id).not.toBe('a');
  });
  it('aligne à gauche', () => expect(aligner(page, new Set(['a', 'b']), 'gauche').formes.map((x) => x.x)).toEqual([0, 0]));
  it('redimensionne par le coin opposé', () => expect(redimensionner(f('a', 100, 100), 'no', -16, -8)).toMatchObject({ x: 80, y: 92, l: 120, h: 48 }));
  it('annule et rétablit', () => {
    const h = noter(historique(1), 2);
    expect(annuler(h).present).toBe(1);
    expect(retablir(annuler(h)).present).toBe(2);
  });
  it('refuse un fichier étranger', () => expect(() => relire('{"format":2}')).toThrow());
  it('échappe le texte du SVG', () => {
    const p = { ...page, formes: [{ ...f('a', 0, 0), texte: '<a&"b">' }], liens: [] };
    expect(svgPage(p, mesureSimple).svg).toContain(echapper('<a&"b">'));
    expect(echapper('<')).toBe('&lt;');
  });
  it('garde un schéma réseau à travers l’enregistrement', () => {
    const schema = relireSchema({ format: 2, noeuds: [{ id: 's', genre: 'serveur', nom: 'SRV', ip: '10.0.0.1', x: 0, y: 0, vlans: [10] }, { id: 'v', genre: 'vm', nom: 'AD', hote: 's' }, { id: 'x', genre: 'autre', nom: 'Boîtier', x: 300, y: 0 }], liens: [{ id: 'l', a: 's', b: 'x', portA: '1', portB: '2', type: 'fibre' }], zones: [{ id: 'z', nom: 'LAN', x: 0, y: 0, l: 500, h: 200 }], vlans: [{ numero: 10, nom: 'Serveurs' }] });
    const d = { format: 1 as const, pages: [pageReseau('R', schema)] };
    expect(relire(JSON.stringify(d))).toEqual(d);
    expect(supprimerReseau(schema, ['s', 'z']).noeuds.map((n) => n.id)).toEqual(['x']);
  });
});
