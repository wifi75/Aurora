import { describe, expect, it } from 'vitest';
import { neighbors } from 'topojson-client';
import type { GeometryCollection, Topology } from 'topojson-specification';
import countries50 from 'world-atlas/countries-50m.json';
import countries10 from 'world-atlas/countries-10m.json';
import countries110 from 'world-atlas/countries-110m.json';
import { feature } from 'topojson-client';
import type { MultiPolygon } from 'geojson';
import { MAP_STYLES, mapStyle } from './mapStyles';
import { DARK_PALETTE, LIGHT_PALETTE, antimeridianSafe, type LabelCandidate, colorGraph, contrastRatio, estimateTextWidth, lineWidths, luminance, mercX, mercY, prepareWorld, selectLabels } from './politicalMap';

const noClash = (adj: readonly (readonly number[])[], colors: readonly number[]) => adj.every((ns, i) => ns.every((j) => colors[i] !== colors[j]));

describe('colorazione dei paesi', () => {
  it('su una topologia finta due vicini non hanno lo stesso colore', () => {
    // una ruota: un centro collegato a 5 paesi in cerchio (serve un quarto colore)
    const adj = [[1, 2, 3, 4, 5], [0, 2, 5], [0, 1, 3], [0, 2, 4], [0, 3, 5], [0, 4, 1]];
    const c = colorGraph(adj, 8);
    expect(noClash(adj, c)).toBe(true);
    expect(c).toEqual(colorGraph(adj, 8));
    expect(Math.max(...c)).toBeLessThan(8);
  });

  it('tiene i colori gia\' decisi quando non urtano un vicino', () => {
    const adj = [[1], [0, 2], [1]];
    expect(colorGraph(adj, 8, [5, undefined, 5])).toEqual([5, 0, 5]);
    const fixed = colorGraph(adj, 8, [3, 3, undefined]);
    expect(noClash(adj, fixed)).toBe(true);
  });

  it('sui dati veri a 1:50 milioni nessun vicino ha lo stesso colore', () => {
    const topo = countries50 as unknown as Topology;
    const obj = topo.objects.countries as GeometryCollection;
    const adj = neighbors(obj.geometries as never) as number[][];
    const c = colorGraph(adj, 8);
    expect(noClash(adj, c)).toBe(true);
    const world = prepareWorld(topo, 8);
    expect(world.countries.length).toBeGreaterThan(200);
    expect(world.coast.length).toBeGreaterThan(100);
    expect(world.borders.length).toBeGreaterThan(100);
    const italy = world.countries.find((x) => x.name === 'Italy');
    expect(italy).toBeDefined();
    // il nome dell'Italia cade in Italia (circa 12° E, 43° N)
    expect(Math.abs(italy!.labelX - mercX(12.5))).toBeLessThan(0.01);
    expect(Math.abs(italy!.labelY - mercY(42.8))).toBeLessThan(0.015);
  });
});

describe('antimeridiano', () => {
  const world = prepareWorld(countries50 as unknown as Topology, 8);
  const maxStep = (pts: Float64Array) => {
    let m = 0;
    for (let k = 2; k < pts.length; k += 2) {
      // il lato di chiusura dell'Antartide corre lungo il bordo della proiezione (y = 1), fuori dal mondo visibile
      if (pts[k + 1]! >= 1 - 1e-9 && pts[k - 1]! >= 1 - 1e-9) continue;
      m = Math.max(m, Math.abs(pts[k]! - pts[k - 2]!));
    }
    return m;
  };

  it('nessun anello dei paesi ha un lato che attraversa mezzo mondo (fasce orizzontali)', () => {
    for (const c of world.countries) for (const r of c.rings) expect(maxStep(r), c.name).toBeLessThan(0.5);
  });

  it('nessuna costa o confine ha un lato che attraversa mezzo mondo', () => {
    for (const l of [...world.coast, ...world.borders]) expect(maxStep(l.points)).toBeLessThan(0.5);
  });

  it('Russia, Figi e Antartide restano larghe al massimo un mondo e sono disegnate anche dall\'altro lato', () => {
    for (const name of ['Russia', 'Fiji', 'Antarctica']) {
      const c = world.countries.find((x) => x.name === name)!;
      expect(c.bbox[0], name).toBeGreaterThanOrEqual(-1);
      expect(c.bbox[2], name).toBeLessThanOrEqual(2);
      // la Cukotka (circa 175° W, 66° N) c'e' come copia dentro il mondo
      if (name === 'Russia') {
        const x = mercX(-175);
        const y = mercY(66);
        expect(c.rings.some((r) => { const b = [Infinity, -Infinity, Infinity, -Infinity]; for (let k = 0; k < r.length; k += 2) { b[0] = Math.min(b[0]!, r[k]!); b[1] = Math.max(b[1]!, r[k]!); b[2] = Math.min(b[2]!, r[k + 1]!); b[3] = Math.max(b[3]!, r[k + 1]!); } return b[0]! <= x && b[1]! >= x && b[2]! <= y && b[3]! >= y; })).toBe(true);
      }
    }
  });
});

describe('riquadri degli anelli preparati (niente blocchi rettangolari)', () => {
  it.each([['50m', countries50], ['10m', countries10]])('%s: ogni anello e\' largo al massimo un mondo e chiude sul polo solo l\'Antartide', (_n, data) => {
    const world = prepareWorld(data as unknown as Topology, 8);
    for (const c of world.countries) {
      for (const r of c.rings) {
        let x0 = Infinity, x1 = -Infinity, y0 = Infinity, y1 = -Infinity;
        for (let k = 0; k < r.length; k += 2) {
          x0 = Math.min(x0, r[k]!); x1 = Math.max(x1, r[k]!);
          y0 = Math.min(y0, r[k + 1]!); y1 = Math.max(y1, r[k + 1]!);
        }
        expect(x1 - x0, c.name).toBeLessThanOrEqual(1 + 1e-9);
        // nessuna copia srotolata cade del tutto fuori dalle tre copie del mondo
        expect(x0, c.name).toBeGreaterThanOrEqual(-1 - 1e-9);
        expect(x1, c.name).toBeLessThanOrEqual(2 + 1e-9);
        // solo l'Antartide arriva al bordo della proiezione (y = 0 nord, y = 1 sud)
        if (c.name !== 'Antarctica') {
          expect(y0, c.name).toBeGreaterThan(0.01);
          expect(y1, c.name).toBeLessThan(0.99);
        }
      }
    }
  });
});

describe('antimeridiano per L.geoJSON (tutti i file dei paesi)', () => {
  it.each([['110m', countries110], ['50m', countries50], ['10m', countries10]])('%s: nessun lato salta piu\' di 180° in longitudine', (_n, data) => {
    const topo = data as unknown as Topology;
    const fc = antimeridianSafe(feature(topo, topo.objects.countries as GeometryCollection) as unknown as { features: { geometry: MultiPolygon | null }[] });
    for (const f of fc.features) {
      if (!f.geometry) continue;
      for (const poly of f.geometry.coordinates) for (const r of poly) for (let k = 1; k < r.length; k++) {
        // lato di chiusura dell'Antartide lungo il polo sud, fuori dalla proiezione
        if (r[k]![1]! <= -89.9 && r[k - 1]![1]! <= -89.9) continue;
        expect(Math.abs(r[k]![0]! - r[k - 1]![0]!)).toBeLessThanOrEqual(180);
      }
    }
  });
});

describe('proiezione', () => {
  it('come Leaflet: 180° W in alto a sinistra, equatore a meta\'', () => {
    expect(mercX(-180)).toBe(0);
    expect(mercX(180)).toBe(1);
    expect(mercY(0)).toBeCloseTo(0.5, 10);
    expect(mercY(90)).toBeCloseTo(0, 6);
    expect(mercY(-90)).toBeCloseTo(1, 6);
  });
});

describe('etichette', () => {
  // una griglia di paesi finti a pixel per zoom 1, che raddoppiano a ogni livello
  const grid = (zoom: number): LabelCandidate[] => {
    const k = 2 ** zoom;
    const out: LabelCandidate[] = [];
    for (let i = 0; i < 12; i++)
      for (let j = 0; j < 8; j++) {
        const w = (1 + 0.3 * ((i * 7 + j * 3) % 20)) * k;
        // i centri sono vicini (12 px a zoom 1): a zoom bassi i nomi si toccherebbero e la scelta deve scartarne
        out.push({ name: `Country${i}-${j}`, x: i * 12 * k, y: j * 3 * k, w, h: w * 0.6 });
      }
    return out;
  };

  it('nessun nome sotto lo zoom 3', () => {
    expect(selectLabels(grid(2), 2, estimateTextWidth)).toEqual([]);
  });

  it('nessuna sovrapposizione e piu\' nomi con lo zoom', () => {
    let last = -1;
    for (const z of [4, 5, 6]) {
      const labels = selectLabels(grid(z), z, estimateTextWidth);
      for (let a = 0; a < labels.length; a++)
        for (let b = a + 1; b < labels.length; b++) {
          const p = labels[a]!.box;
          const q = labels[b]!.box;
          expect(p.x0 < q.x1 && p.x1 > q.x0 && p.y0 < q.y1 && p.y1 > q.y0).toBe(false);
        }
      expect(labels.length).toBeGreaterThan(last);
      last = labels.length;
    }
  });

  it('fra due paesi sovrapposti vince il piu\' grande', () => {
    const c: LabelCandidate[] = [
      { name: 'Small', x: 100, y: 100, w: 200, h: 80 },
      { name: 'Big', x: 105, y: 100, w: 400, h: 200 },
    ];
    expect(selectLabels(c, 4, estimateTextWidth).map((l) => l.name)).toEqual(['Big']);
  });
});

describe('tavolozze', () => {
  it('testo leggibile su ogni colore (contrasto almeno 4,5:1) in entrambe le varianti', () => {
    for (const pal of [LIGHT_PALETTE, DARK_PALETTE]) {
      expect(pal.lands.length).toBe(8);
      for (const bg of [...pal.lands, pal.ocean]) expect(contrastRatio(pal.text, bg)).toBeGreaterThanOrEqual(4.5);
    }
  });

  it('contrasto calcolato come WCAG', () => {
    expect(luminance('#ffffff')).toBeCloseTo(1, 6);
    expect(contrastRatio('#000000', '#ffffff')).toBeCloseTo(21, 6);
    expect(contrastRatio('#777777', '#777777')).toBe(1);
  });

  it('variante chiara chiara e scura scura; colori tutti diversi', () => {
    for (const c of LIGHT_PALETTE.lands) expect(luminance(c)).toBeGreaterThan(0.5);
    for (const c of DARK_PALETTE.lands) expect(luminance(c)).toBeLessThan(0.1);
    expect(new Set(LIGHT_PALETTE.lands).size).toBe(8);
    expect(new Set(DARK_PALETTE.lands).size).toBe(8);
  });

  it('linee piu\' spesse con lo zoom', () => {
    expect(lineWidths(6).border).toBeGreaterThan(lineWidths(2).border);
    expect(lineWidths(4).coast).toBeGreaterThan(lineWidths(4).border);
  });
});

describe('stili della mappa', () => {
  it('carta politica chiara e scura presenti, predefiniti invariati', () => {
    expect(mapStyle('political').kind).toBe('political');
    expect(mapStyle('political').dark).toBeFalsy();
    expect(mapStyle('political-dark').kind).toBe('political');
    expect(mapStyle('political-dark').dark).toBe(true);
    expect(mapStyle('political').attribution).toContain('Natural Earth');
    expect(mapStyle(undefined).id).toBe('bluemarble');
    // niente rete: gli stili politici non hanno indirizzi
    for (const s of MAP_STYLES.filter((x) => x.kind === 'political')) expect(JSON.stringify(s)).not.toMatch(/https?:/);
    expect(MAP_STYLES.filter((s) => s.kind !== 'political').every((s) => s.url.startsWith('https://'))).toBe(true);
  });
});
