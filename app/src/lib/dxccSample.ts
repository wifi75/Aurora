import type { DxccLabels, DxccMatrix } from './dxccCard';
import { DXCC_BANDS } from './dxccPrefs';

/** Le opzioni della scheda come le chiede la card al core (vedi matrixOptions). */
export interface SampleOptions {
  dig_ft8?: boolean;
  dig_ft4?: boolean;
  cw?: boolean;
}

/** Le righe dell'esempio con le opzioni date (CW solo se chiesta). */
function sampleRows(opts: SampleOptions): string[] {
  return opts.cw ? ['FT8', 'FT4', 'DIG', 'CW'] : ['FT8', 'FT4', 'DIG'];
}

/** Le righe che finiscono nella riga DIG: DIG stessa e, con le opzioni, FT8 e FT4. */
function digSources(opts: SampleOptions): string[] {
  return ['DIG', ...(opts.dig_ft8 ? ['FT8'] : []), ...(opts.dig_ft4 ? ['FT4'] : [])];
}

/** Dati d'esempio per l'anteprima nelle impostazioni: nessun dato del log vero. Con DIG fuso la riga DIG vale almeno quanto la piu' piena
 *  delle righe fuse (i paesi si contano come unione, non come somma). */
export function sampleMatrix(opts: SampleOptions = {}): DxccMatrix {
  const base: DxccMatrix['totals'] = {};
  for (const row of ['FT8', 'FT4', 'DIG', 'CW']) {
    base[row] = {};
    DXCC_BANDS.forEach((b, i) => {
      const n = (i * 7 + row.length * 3) % 5 === 0 ? 0 : 12 + ((i * 11 + row.length) % 80);
      base[row]![b] = { countries: n, unconfirmed: n > 40 ? 3 : 0, state: n > 40 ? 'unconfirmed' : 'worked' };
    });
  }
  const rows = sampleRows(opts);
  const totals: DxccMatrix['totals'] = {};
  for (const row of rows) totals[row] = base[row]!;
  const fused = digSources(opts);
  if (fused.length > 1) {
    totals.DIG = {};
    for (const b of DXCC_BANDS) {
      const best = fused.map((r) => base[r]![b]!).reduce((a, c) => (c.countries > a.countries ? c : a));
      totals.DIG[b] = best;
    }
  }
  const digWorked = 20 + (opts.dig_ft8 ? 170 : 0) + (opts.dig_ft4 ? 10 : 0);
  const row_worked: Record<string, number> = { FT8: 190, FT4: 90, DIG: Math.min(digWorked, 200) };
  if (opts.cw) row_worked.CW = 60;
  return { bands: [...DXCC_BANDS], rows, worked: 214, total: 340, qsos: 1830, row_worked, totals, subject: null };
}

/** Le caselle di una stazione d'esempio: FT8 e FT4 diversi, per vedere i colori per modo; con DIG fuso la riga DIG unisce le caselle
 *  (verde se almeno una delle righe fuse e' verde). */
export function sampleStationCells(opts: SampleOptions = {}): Record<string, Record<string, 'worked' | 'unconfirmed'>> {
  const cells: Record<string, Record<string, 'worked' | 'unconfirmed'>> = {
    FT8: { '40m': 'worked', '30m': 'unconfirmed', '20m': 'worked', '17m': 'worked', '15m': 'unconfirmed' },
    FT4: { '20m': 'unconfirmed', '17m': 'worked', '10m': 'unconfirmed' },
    DIG: { '20m': 'worked', '15m': 'unconfirmed' },
  };
  const dig: Record<string, 'worked' | 'unconfirmed'> = {};
  for (const r of digSources(opts)) {
    for (const [band, state] of Object.entries(cells[r]!)) if (dig[band] !== 'worked') dig[band] = state;
  }
  cells.DIG = dig;
  if (opts.cw) cells.CW = { '40m': 'worked', '20m': 'unconfirmed', '15m': 'worked' };
  return cells;
}

/** Etichette d'esempio: alcune accese, altre spente. */
export function sampleLabels(): DxccLabels {
  return { new_one: false, new_band: true, new_mode: true, new_grid: false, grid_band: true, grid_mode: false };
}

/** Scheda senza dati (core non raggiungibile o log vuoto): tutte le caselle restano grigie, la struttura c'e' sempre. */
export function emptyMatrix(): DxccMatrix {
  return { bands: [...DXCC_BANDS], rows: ['FT8', 'FT4', 'DIG', 'CW'], worked: 0, total: 0, qsos: 0, row_worked: {}, totals: {}, subject: null };
}
