/**
 * Carta politica disegnata dal programma, con i confini di Natural Earth (dominio pubblico, pacchetto `world-atlas`).
 *
 * Perche' cosi' e non con tessere di un servizio esterno: le tessere hanno condizioni d'uso, limiti di traffico o chiavi, e
 * Aurora deve funzionare anche senza internet. Qui ci sono solo le funzioni pure (niente Leaflet, niente DOM), provate dai test:
 * - tavolozze chiara e scura, con il calcolo del contrasto (formula WCAG 2.x);
 * - colorazione dei paesi: due vicini non hanno mai lo stesso colore (colorazione «greedy» di un grafo, ordine deterministico);
 * - preparazione delle geometrie: proiezione di Mercatore normalizzata (0..1) come quella di Leaflet, linee di costa e confini;
 * - scelta delle etichette: solo i paesi abbastanza grandi per il loro nome, nessuna sovrapposizione, di piu' con lo zoom.
 * Il disegno su canvas sta in `politicalLayer.ts`.
 */
import { feature, mesh, neighbors } from 'topojson-client';
import type { GeometryCollection, Topology } from 'topojson-specification';
import type { MultiLineString, MultiPolygon, Polygon, Position } from 'geojson';

// ---------------------------------------------------------------- tavolozze

/** I colori di una variante della carta. */
export interface PoliticalPalette {
  /** Riempimento dei paesi: 8 colori, abbastanza per non avere mai due vicini uguali. */
  lands: readonly string[];
  ocean: string;
  /** Confini fra paesi. */
  border: string;
  /** Linea di costa (un po' piu' marcata dei confini). */
  coast: string;
  /** Nomi dei paesi. */
  text: string;
  /** Alone attorno ai nomi, per leggerli anche sopra un confine. */
  halo: string;
}

/** Variante chiara (di giorno): pastelli tenui, mare azzurro delicato, testo quasi nero. */
export const LIGHT_PALETTE: PoliticalPalette = {
  lands: ['#f6dba5', '#cfe6b8', '#f5c9c6', '#ddd0ec', '#fdf0b0', '#f9d3b0', '#d8e0a8', '#e9c9dc'],
  ocean: '#bcdcf0',
  border: '#7a7f88',
  coast: '#4b7fa6',
  text: '#1f2933',
  halo: 'rgba(255,255,255,0.85)',
};

/** Variante scura (di notte): colori spenti e morbidi, mare blu notte, testo quasi bianco. */
export const DARK_PALETTE: PoliticalPalette = {
  lands: ['#4b4130', '#2f4a3a', '#4f3540', '#3c3a58', '#4a4a2c', '#523b2e', '#2e4650', '#47344f'],
  ocean: '#0e1c2b',
  border: '#8794a3',
  coast: '#5d8fb8',
  text: '#eef2f6',
  halo: 'rgba(0,0,0,0.7)',
};

export function politicalPalette(dark: boolean): PoliticalPalette {
  return dark ? DARK_PALETTE : LIGHT_PALETTE;
}

/** Luminanza relativa di un colore `#rrggbb` (WCAG 2.x: componenti linearizzate, pesi 0.2126/0.7152/0.0722). */
export function luminance(hex: string): number {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return 0;
  const n = parseInt(m[1]!, 16);
  const lin = (c: number) => {
    const s = c / 255;
    return s <= 0.03928 ? s / 12.92 : ((s + 0.055) / 1.055) ** 2.4;
  };
  return 0.2126 * lin((n >> 16) & 255) + 0.7152 * lin((n >> 8) & 255) + 0.0722 * lin(n & 255);
}

/** Rapporto di contrasto fra due colori, da 1 a 21: (L1 + 0.05) / (L2 + 0.05) con L1 la piu' chiara. Leggibile da 4.5 in su. */
export function contrastRatio(a: string, b: string): number {
  const la = luminance(a);
  const lb = luminance(b);
  return (Math.max(la, lb) + 0.05) / (Math.min(la, lb) + 0.05);
}

// ---------------------------------------------------------------- colorazione

/**
 * Colorazione «greedy» del grafo dei vicini: si visitano i paesi dal piu' collegato al meno (Welsh-Powell; a parita' l'indice,
 * cosi' il risultato e' sempre lo stesso) e a ciascuno si da' il primo colore che nessun vicino gia' colorato ha.
 * Una carta piana si colora sempre con pochi colori: con 8 non si resta mai senza. `preset` (facoltativo) sono colori gia' decisi
 * (es. quelli della carta a 1:50 milioni quando arriva quella a 1:10 milioni): si tengono se non urtano un vicino, cosi' allo
 * scambio dei dati i paesi non cambiano colore.
 */
export function colorGraph(adjacency: readonly (readonly number[])[], colors: number, preset?: readonly (number | undefined)[]): number[] {
  const n = adjacency.length;
  const out = new Array<number>(n).fill(-1);
  const order = [...Array(n).keys()].sort((a, b) => adjacency[b]!.length - adjacency[a]!.length || a - b);
  const free = (i: number, c: number) => adjacency[i]!.every((j) => out[j] !== c);
  if (preset) {
    for (const i of order) {
      const c = preset[i];
      if (c !== undefined && c >= 0 && c < colors && free(i, c)) out[i] = c;
    }
  }
  for (const i of order) {
    if (out[i]! >= 0) continue;
    let pick = -1;
    for (let c = 0; c < colors && pick < 0; c++) if (free(i, c)) pick = c;
    // non succede con 8 colori su una carta vera; per sicurezza il colore meno usato dai vicini
    if (pick < 0) {
      const used = new Array<number>(colors).fill(0);
      for (const j of adjacency[i]!) if (out[j]! >= 0) used[out[j]!]!++;
      pick = used.indexOf(Math.min(...used));
    }
    out[i] = pick;
  }
  return out;
}

// ---------------------------------------------------------------- geometrie

/** Limite di latitudine della proiezione di Mercatore di Leaflet (EPSG:3857). */
export const MAX_LAT = 85.0511287798;

/** Longitudine in 0..1 (0 = 180° ovest), come la x di Leaflet divisa per 256·2^zoom. */
export function mercX(lon: number): number {
  return (lon + 180) / 360;
}

/** Latitudine in 0..1 (0 = 85° nord): y = 1/2 − ln(tan(π/4 + φ/2)) / 2π, con φ limitata a ±85,05°. */
export function mercY(lat: number): number {
  const phi = (Math.max(-MAX_LAT, Math.min(MAX_LAT, lat)) * Math.PI) / 180;
  return 0.5 - Math.log(Math.tan(Math.PI / 4 + phi / 2)) / (2 * Math.PI);
}

/** Un paese pronto da disegnare: anelli in coordinate normalizzate (x0,y0,x1,y1,...), riquadro e dati per l'etichetta. */
export interface PreparedCountry {
  name: string;
  /** Indice del colore nella tavolozza. */
  color: number;
  rings: Float64Array[];
  /** Riquadro di tutto il paese: [x0, y0, x1, y1]. */
  bbox: [number, number, number, number];
  /** Punto dell'etichetta: baricentro del poligono piu' grande (cosi' gli Stati Uniti hanno il nome sugli Stati contigui, non fra i due). */
  labelX: number;
  labelY: number;
  /** Riquadro del poligono piu' grande: decide se il nome ci sta. */
  labelW: number;
  labelH: number;
}

/** Una linea (costa o confine) in coordinate normalizzate, con il suo riquadro per scartarla se e' fuori vista. */
export interface PreparedLine {
  points: Float64Array;
  bbox: [number, number, number, number];
}

export interface PreparedWorld {
  countries: PreparedCountry[];
  coast: PreparedLine[];
  borders: PreparedLine[];
}

function bboxOf(points: Float64Array, into?: [number, number, number, number]): [number, number, number, number] {
  const b = into ?? [Infinity, Infinity, -Infinity, -Infinity];
  for (let k = 0; k < points.length; k += 2) {
    const x = points[k]!;
    const y = points[k + 1]!;
    if (x < b[0]) b[0] = x;
    if (y < b[1]) b[1] = y;
    if (x > b[2]) b[2] = x;
    if (y > b[3]) b[3] = y;
  }
  return b;
}

function project(ring: readonly Position[]): Float64Array {
  const out = new Float64Array(ring.length * 2);
  ring.forEach((p, k) => {
    out[2 * k] = mercX(p[0]!);
    out[2 * k + 1] = mercY(p[1]!);
  });
  return out;
}

/**
 * Anello di un paese senza salti all'antimeridiano. Nei dati Russia, Figi e Antartide hanno anelli che passano da +180° a −180°:
 * proiettati cosi' com'erano, quel lato attraversava tutto il planisfero e il riempimento diventava una fascia orizzontale da un
 * bordo all'altro. Qui le longitudini si «srotolano» (ogni salto oltre 180° si compensa con ±360°), cosi' l'anello resta contiguo e
 * puo' uscire di poco da 0..1; chi lo usa ne aggiunge la copia spostata di un mondo (vedi `prepareWorld`). Un anello che gira
 * attorno al polo (l'Antartide) non torna al punto di partenza: si chiude passando per il bordo della proiezione dal lato del polo.
 */
export function unwrapRing(ring: readonly Position[]): Position[] {
  const out: Position[] = [];
  let shift = 0;
  let sumLat = 0;
  for (let k = 0; k < ring.length; k++) {
    const p = ring[k]!;
    if (k > 0) {
      const d = p[0]! - ring[k - 1]![0]!;
      if (d > 180) shift -= 360;
      else if (d < -180) shift += 360;
    }
    out.push([p[0]! + shift, p[1]!]);
    sumLat += p[1]!;
  }
  if (shift !== 0 && out.length) {
    const pole = sumLat < 0 ? -90 : 90;
    out.push([out[out.length - 1]![0]!, pole], [out[0]![0]!, pole], [out[0]![0]!, out[0]![1]!]);
  }
  return out;
}

/**
 * Paesi pronti per `L.geoJSON` senza salti all'antimeridiano: ogni anello srotolato con `unwrapRing` e, se esce da ±180°, ripetuto
 * spostato di 360° dall'altro lato (Leaflet disegna le longitudini oltre ±180° alla loro posizione, senza tagliarle).
 */
export function antimeridianSafe<T extends { features: { geometry: unknown }[] }>(fc: T): T {
  const fixPoly = (poly: Position[][]): Position[][][] => {
    const rings = poly.map(unwrapRing);
    let lo = Infinity;
    let hi = -Infinity;
    for (const r of rings) for (const p of r) {
      lo = Math.min(lo, p[0]!);
      hi = Math.max(hi, p[0]!);
    }
    const out = [rings];
    if (lo < -180) out.push(rings.map((r) => r.map((p) => [p[0]! + 360, p[1]!])));
    if (hi > 180) out.push(rings.map((r) => r.map((p) => [p[0]! - 360, p[1]!])));
    return out;
  };
  const features = fc.features.map((f) => {
    const g = f.geometry as Polygon | MultiPolygon | null;
    if (!g || (g.type !== 'Polygon' && g.type !== 'MultiPolygon')) return f;
    const polys = g.type === 'Polygon' ? [g.coordinates] : g.coordinates;
    return { ...f, geometry: { type: 'MultiPolygon', coordinates: polys.flatMap(fixPoly) } as MultiPolygon };
  });
  return { ...fc, features };
}

/** Area con segno e baricentro di un anello piano (formula del laccio di scarpa). */
function ringCentroid(r: Float64Array): { area: number; x: number; y: number } {
  let a = 0;
  let cx = 0;
  let cy = 0;
  for (let k = 0, n = r.length; k < n; k += 2) {
    const x0 = r[k]!;
    const y0 = r[k + 1]!;
    const x1 = r[(k + 2) % n]!;
    const y1 = r[(k + 3) % n]!;
    const f = x0 * y1 - x1 * y0;
    a += f;
    cx += (x0 + x1) * f;
    cy += (y0 + y1) * f;
  }
  a /= 2;
  if (Math.abs(a) < 1e-15) {
    const b = bboxOf(r);
    return { area: 0, x: (b[0] + b[2]) / 2, y: (b[1] + b[3]) / 2 };
  }
  return { area: Math.abs(a), x: cx / (6 * a), y: cy / (6 * a) };
}

/**
 * Le linee della carta si spezzano dove i dati tagliano il mondo e non c'e' una vera costa: lungo l'antimeridiano (Russia, Figi,
 * Antartide sono divise a ±180°) e lungo il bordo sud della proiezione (l'Antartide arriva a −90°, che Mercatore porta a −85°).
 */
function splitLine(line: readonly Position[]): Position[][] {
  const out: Position[][] = [];
  let cur: Position[] = [];
  // anche ogni lato che salta piu' di mezzo mondo in longitudine (dopo la quantizzazione l'antimeridiano non e' sempre a 180° esatti)
  const fake = (a: Position, b: Position) =>
    (Math.abs(a[0]!) >= 179.999 && Math.abs(b[0]!) >= 179.999) || Math.abs(b[0]! - a[0]!) > 180 || (a[1]! <= -84.9 && b[1]! <= -84.9);
  for (let k = 0; k < line.length; k++) {
    const p = line[k]!;
    if (k > 0 && fake(line[k - 1]!, p)) {
      if (cur.length > 1) out.push(cur);
      cur = [];
    }
    cur.push(p);
  }
  if (cur.length > 1) out.push(cur);
  return out;
}

function prepareLines(ml: MultiLineString): PreparedLine[] {
  const out: PreparedLine[] = [];
  for (const line of ml.coordinates) {
    for (const part of splitLine(line)) {
      const points = project(part);
      out.push({ points, bbox: bboxOf(points) });
    }
  }
  return out;
}

/** I nomi dei paesi nell'ordine della topologia (per passare i colori da una risoluzione all'altra). */
export function countryNames(topology: Topology): string[] {
  const obj = topology.objects.countries as GeometryCollection<{ name?: string }>;
  return obj.geometries.map((g) => (g.properties as { name?: string } | undefined)?.name ?? '');
}

/**
 * Prepara una topologia di `world-atlas` (oggetto `countries`): colori senza vicini uguali, anelli proiettati, coste e confini.
 * `presetByName` sono i colori gia' assegnati (dalla risoluzione piu' bassa), da tenere quando si puo'.
 */
export function prepareWorld(topology: Topology, colors: number, presetByName?: ReadonlyMap<string, number>): PreparedWorld {
  const obj = topology.objects.countries as GeometryCollection<{ name?: string }>;
  const names = countryNames(topology);
  const adjacency = neighbors(obj.geometries as never) as number[][];
  const color = colorGraph(adjacency, colors, presetByName ? names.map((n) => presetByName.get(n)) : undefined);
  const countries: PreparedCountry[] = [];
  obj.geometries.forEach((g, i) => {
    const f = feature(topology, g as never) as unknown as { geometry: Polygon | MultiPolygon | null };
    const geom = f.geometry;
    if (!geom) return;
    const polys = geom.type === 'Polygon' ? [geom.coordinates] : geom.type === 'MultiPolygon' ? geom.coordinates : [];
    const rings: Float64Array[] = [];
    const bbox: [number, number, number, number] = [Infinity, Infinity, -Infinity, -Infinity];
    let best = { area: -1, x: 0, y: 0, w: 0, h: 0 };
    for (const poly of polys) {
      poly.forEach((ring, k) => {
        const r = project(unwrapRing(ring));
        rings.push(r);
        // la parte che esce da un lato del mondo si disegna anche dall'altro (stessa forma spostata di un mondo)
        const rb = bboxOf(r);
        for (const s of [rb[0] < 0 ? 1 : 0, rb[2] > 1 ? -1 : 0]) {
          if (!s) continue;
          const c = r.slice();
          for (let q = 0; q < c.length; q += 2) c[q] = c[q]! + s;
          rings.push(c);
          bboxOf(c, bbox);
        }
        bboxOf(r, bbox);
        if (k === 0) {
          const c = ringCentroid(r);
          if (c.area > best.area) {
            const b = bboxOf(r);
            best = { area: c.area, x: c.x, y: c.y, w: b[2] - b[0], h: b[3] - b[1] };
          }
        }
      });
    }
    if (!rings.length) return;
    countries.push({ name: names[i]!, color: color[i]!, rings, bbox, labelX: best.x, labelY: best.y, labelW: best.w, labelH: best.h });
  });
  const coast = prepareLines(mesh(topology, obj as never, (a, b) => a === b) as MultiLineString);
  const borders = prepareLines(mesh(topology, obj as never, (a, b) => a !== b) as MultiLineString);
  return { countries, coast, borders };
}

// ---------------------------------------------------------------- etichette

/** Da questo zoom in su si scrivono i nomi dei paesi (sotto, il planisfero intero e' troppo piccolo). */
export const LABEL_MIN_ZOOM = 3;
/** Da questo zoom in su si usano i confini a 1:10 milioni (sotto bastano quelli a 1:50 milioni, cinque volte piu' leggeri). */
export const HIRES_ZOOM = 5;

/** Un paese candidato al nome, gia' in pixel dello schermo. */
export interface LabelCandidate {
  name: string;
  x: number;
  y: number;
  /** Larghezza e altezza in pixel del poligono piu' grande del paese. */
  w: number;
  h: number;
}

export interface PlacedLabel {
  name: string;
  x: number;
  y: number;
  /** Corpo del carattere in pixel. */
  size: number;
  box: { x0: number; y0: number; x1: number; y1: number };
}

/** Corpo del nome: piu' grande per i paesi grandi a schermo (11, 12 o 13 px). */
export function labelSize(w: number, h: number): number {
  const area = w * h;
  return area > 120_000 ? 13 : area > 30_000 ? 12 : 11;
}

/**
 * Sceglie i nomi da scrivere. Regole: niente sotto `LABEL_MIN_ZOOM`; un nome si scrive solo se sta dentro il paese (larghezza del
 * testo fino al 90% della larghezza del poligono piu' grande, altezza almeno 1,3 volte il corpo); si danno prima ai paesi piu'
 * grandi e si scarta chi toccherebbe un nome gia' messo (con 4 px d'aria). Con lo zoom i paesi crescono a schermo, quindi i nomi
 * aumentano da soli. `measure(testo, corpo)` da' la larghezza in pixel (sul canvas `measureText`, nei test una stima).
 */
export function selectLabels(candidates: readonly LabelCandidate[], zoom: number, measure: (text: string, size: number) => number): PlacedLabel[] {
  if (zoom < LABEL_MIN_ZOOM) return [];
  const gap = 4;
  const placed: PlacedLabel[] = [];
  const sorted = [...candidates].filter((c) => c.name).sort((a, b) => b.w * b.h - a.w * a.h || a.name.localeCompare(b.name));
  for (const c of sorted) {
    const size = labelSize(c.w, c.h);
    const tw = measure(c.name, size);
    if (tw > c.w * 0.9 || size * 1.3 > c.h) continue;
    const box = { x0: c.x - tw / 2 - gap, y0: c.y - size / 2 - gap, x1: c.x + tw / 2 + gap, y1: c.y + size / 2 + gap };
    if (placed.some((p) => box.x0 < p.box.x1 && box.x1 > p.box.x0 && box.y0 < p.box.y1 && box.y1 > p.box.y0)) continue;
    placed.push({ name: c.name, x: c.x, y: c.y, size, box });
  }
  return placed;
}

/** Stima della larghezza di un testo in un carattere senza grazie (circa 0,55 em per lettera): per i test e per quando manca il canvas. */
export function estimateTextWidth(text: string, size: number): number {
  return text.length * size * 0.55;
}

/** Spessore delle linee in pixel secondo lo zoom: sottili sul planisfero, piu' marcate avvicinandosi. */
export function lineWidths(zoom: number): { border: number; coast: number } {
  const border = Math.min(1.8, Math.max(0.6, 0.5 + 0.25 * (zoom - 2)));
  return { border, coast: Math.min(2.2, border + 0.3) };
}
