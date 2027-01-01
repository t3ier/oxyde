import { readFileSync } from 'node:fs';

import { describe, expect, it } from 'vitest';

import { COULEURS_VLAN, NUANCIER, cadreZone, relire as relireSchema, vide as schemaVide } from '../../documents/src/schema';
import { documentSvg, emprise } from '../src/dessin';
import { avecFond } from '../src/Fiche';
import { nouvelleForme } from '../src/formes';
import { ajouterZone, ajuster, aligner, annuler, attache, coller, copier, deplacer, historique, lier, noter, pageVide, placeLibre, places, relire, retablir, supprimer, trace, type Lien, type Page } from '../src/modele';
import { echapper, mesureSimple } from '../src/rendu';
import { redimensionner } from '../src/Toile';

const f = (id: string, x: number, y: number) => ({ ...nouvelleForme('rectangle', id, x, y), l: 100, h: 40 });
const lien: Lien = { id: 'l', a: { forme: 'a', cote: 'auto' }, b: { forme: 'b', cote: 'auto' }, texte: '', trait: '#000000', epaisseur: 1, tirets: false, debut: 'aucune', fin: 'fleche', route: 'angle' };
const page: Page = { id: 'p', nom: 'P', formes: [f('a', 0, 0), f('b', 300, 200)], liens: [lien], schema: schemaVide() };
/** Une page mêlée : zone « z » (serveur « s » avec sa VM « v », forme « a »), équipement « x » dehors, et un trait de « a » à « x ». */
const schema = relireSchema({ format: 2, noeuds: [{ id: 's', genre: 'serveur', nom: 'SRV', ip: '10.0.0.1', x: 40, y: 200, zone: 'z', vlans: [10] }, { id: 'v', genre: 'vm', nom: 'AD', hote: 's' }, { id: 'x', genre: 'autre', nom: 'Boîtier', x: 800, y: 0 }], liens: [{ id: 'sx', a: 's', b: 'x', portA: '1', portB: '2', type: 'fibre' }], zones: [{ id: 'z', nom: 'LAN', x: 0, y: 0, l: 400, h: 400 }], vlans: [{ id: 'v10', numero: 10, nom: 'Serveurs', couleur: 2 }] });
const mele: Page = { id: 'm', nom: 'M', formes: [f('a', 40, 80)], liens: [{ ...lien, b: { forme: 'x', cote: 'auto' } }], schema };
const vue = { x: 0, y: 0, l: 1200, h: 800 };
const teinte = (j: string) => `[${j}]`;

describe('diagramme', () => {
  it('trace une liaison à angles droits entre les côtés qui se regardent', () => {
    const t = trace(lien, new Map(page.formes.map((x) => [x.id, x])))!;
    expect(t[0]).toEqual({ x: 50, y: 40 });
    expect(t[t.length - 1]).toEqual({ x: 350, y: 200 });
    for (let i = 1; i < t.length; i++) expect(t[i].x === t[i - 1].x || t[i].y === t[i - 1].y).toBe(true);
  });
  it('supprime les liaisons avec leur forme', () => expect(supprimer(page, new Set(['a'])).liens).toEqual([]));
  it('copie les liaisons entre les formes copiées, avec de nouveaux identifiants', () => {
    const r = coller(page, copier(page, new Set(['a', 'b'])));
    expect(r.page.formes).toHaveLength(4);
    expect(r.page.liens[1].a).toEqual({ forme: r.page.formes[2].id, cote: 'auto' });
    expect(new Set(r.page.formes.map((x) => x.id)).size).toBe(4);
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
    expect(documentSvg(p, mesureSimple, teinte).svg).toContain(echapper('<a&"b">'));
  });
});

describe('page mêlée', () => {
  it('se garde à travers l’enregistrement', () => {
    const d = { format: 1 as const, pages: [mele] };
    expect(relire(JSON.stringify(d))).toEqual(d);
  });
  it('relit les fichiers d’avant : page libre sans schéma, page réseau sans forme', () => {
    const libre = { id: '1', nom: 'Libre', formes: [{ ...f('a', 0, 0), encre: '#1b1e25', trait: '#8595e8', fond: '#f6f8ff' }], liens: [{ ...lien, b: { x: 9, y: 9 }, trait: '#3a3f4b' }] };
    const reseau = { id: '2', nom: 'Réseau', formes: [], liens: [], schema };
    const [a, b] = relire(JSON.stringify({ format: 1, pages: [libre, reseau] })).pages;
    expect(a.schema).toEqual(schemaVide());
    expect(a.formes[0]).toMatchObject({ encre: 'texte', trait: '#8595e8', fond: '#f6f8ff' });
    expect(a.liens[0].trait).toBe('schema-lien');
    expect(b.schema).toEqual(schema);
  });
  it('relie deux équipements par une liaison du schéma, une forme par un trait libre', () => {
    const vide = { ...mele, liens: [], schema: { ...schema, liens: [] } };
    const reseau = lier(vide, { forme: 's', cote: 'bas' }, { forme: 'x', cote: 'auto' });
    expect(reseau.page.schema.liens).toHaveLength(1);
    expect(reseau.page.liens).toHaveLength(0);
    expect(lier(reseau.page, { forme: 'x', cote: 'auto' }, { forme: 's', cote: 'auto' }).id).toBeNull();
    expect(lier(vide, { forme: 'a', cote: 'bas' }, { forme: 'x', cote: 'auto' }).page.liens).toHaveLength(1);
  });
  it('une zone emmène ses équipements et les formes posées dedans, d’un même écart', () => {
    const p = deplacer(mele, new Set(['z']), 80, 16);
    expect(p.formes[0]).toMatchObject({ x: 120, y: 96 });
    expect(p.schema.zones[0]).toMatchObject({ x: 80, y: 16 });
    expect(p.schema.noeuds.map((n) => n.x)).toEqual([120, schema.noeuds[1].x + 80, 800]);
    expect(p.schema.noeuds[0].zone).toBe('z');
  });
  it('un équipement lâché dans une zone en fait partie, et en sort', () => {
    expect(deplacer(mele, new Set(['x']), -640, 80).schema.noeuds[2].zone).toBe('z');
    expect(deplacer(mele, new Set(['s']), 1200, 0).schema.noeuds[0].zone).toBeUndefined();
  });
  it('supprimer un équipement retire ses traits libres ; un serveur emmène ses VM', () => {
    expect(supprimer(mele, new Set(['x'])).liens).toEqual([]);
    const p = supprimer(mele, new Set(['s']));
    expect(p.schema.noeuds.map((n) => n.id)).toEqual(['x']);
    expect(p.liens).toHaveLength(1);
  });
  it('copier une zone copie son contenu, rangé dans la copie, et déclare ses VLAN ailleurs', () => {
    const r = coller(pageVide('Autre'), copier(mele, new Set(['z'])));
    expect(r.page.formes).toHaveLength(1);
    expect(r.page.schema.noeuds).toHaveLength(2);
    expect(r.page.schema.noeuds[0].zone).toBe(r.page.schema.zones[0].id);
    expect(r.page.schema.noeuds[1].hote).toBe(r.page.schema.noeuds[0].id);
    expect(r.page.schema.vlans.map((v) => v.numero)).toEqual([10]);
    expect(r.page.liens).toEqual([]);
  });
  it('copier un équipement et une forme reliés copie leur trait', () => {
    const r = coller(mele, copier(mele, new Set(['a', 'x'])));
    const copie = r.page.liens[1];
    expect([copie.a, copie.b].every((b) => attache(b) && places(r.page).has(b.forme) && !['a', 'x'].includes(b.forme))).toBe(true);
  });
  it('aligne formes et équipements ensemble', () => {
    const p = aligner(mele, new Set(['a', 'x']), 'haut');
    expect([p.formes[0].y, p.schema.noeuds[2].y]).toEqual([0, 0]);
  });
  it('une zone ajoutée entoure la sélection mêlée ; « Ajuster » garde les formes', () => {
    const r = ajouterZone({ ...mele, schema: { ...schema, zones: [], noeuds: schema.noeuds.map(({ zone: _, ...n }) => n) } }, new Set(['a', 's']), vue);
    const z = r.page.schema.zones[0];
    const c = cadreZone(r.page.schema, z);
    expect(r.page.schema.noeuds[0].zone).toBe(z.id);
    expect(c.y).toBeLessThanOrEqual(80 - 28);
    const a = ajuster(mele, 'z');
    expect(cadreZone(a.schema, a.schema.zones[0]).y).toBeLessThanOrEqual(80 - 28);
  });
  it('pose un nouvel élément sans rien recouvrir', () => {
    const q = placeLibre(mele, vue, 176, 64);
    const r = { ...q, l: 176, h: 64 };
    for (const o of places(mele).values()) expect(r.x < o.x + o.l && o.x < r.x + r.l && r.y < o.y + o.h && o.y < r.y + r.h).toBe(false);
  });
  it('réunit tout dans un seul dessin, légende sous le contenu', () => {
    const d = documentSvg(mele, mesureSimple, teinte);
    for (const x of ['SRV', 'Boîtier', 'LAN', 'Légende', 'VLAN 10', '[schema-fibre]']) expect(d.svg).toContain(x);
    expect(d.svg).not.toContain('var(');
    expect(emprise({ ...pageVide('x'), formes: [f('a', 0, 0)] })).toMatchObject({ l: 116, h: 56 });
    expect(emprise(pageVide('x'))).toBeNull();
  });
  it('un fond plein éclaircit le texte, un fond pâle le rend', () => {
    expect(avecFond('schema-vlan-1', 'texte').encre).toBe('sur-anthracite');
    expect(avecFond('fond', 'sur-anthracite').encre).toBe('texte');
  });

  it('24 couleurs de VLAN, toutes définies dans les deux thèmes', () => {
    expect(new Set(COULEURS_VLAN).size).toBe(24);
    expect([...NUANCIER].sort((a, b) => a - b)).toEqual(COULEURS_VLAN.map((_, i) => i + 1));
    const jetons = readFileSync(new URL('../../documents/src/theme/tokens.css', import.meta.url), 'utf8');
    COULEURS_VLAN.forEach((_, i) => expect(jetons.split(`--uc-schema-vlan-${i + 1}:`).length, `couleur ${i + 1}`).toBe(3));
  });
});
