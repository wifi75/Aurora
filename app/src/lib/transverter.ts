// Scostamento di frequenza per i transverter: le stesse regole di `rig-control/src/transverter.rs`, per l'anteprima e i controlli della
// scheda Radio. La conversione vera la fa il core, al confine del CAT (la radio parla IF, Aurora parla frequenza operativa).
import { BAND_NAMES, bandOf } from './format';

export interface TransverterBand {
  /** Banda operativa (per esempio `3cm`). */
  band: string;
  /** Banda della radio usata come IF (per esempio `2m`). */
  if_band: string;
  /** Oscillatore locale (Hz). */
  lo_hz: number;
  /** Con inversione: operativa = LO - IF. */
  inverted: boolean;
}

export interface TransverterConfig {
  enabled: boolean;
  bands: TransverterBand[];
  /** Il transverter in uso scelto a mano (banda operativa, per esempio `3cm`); vuoto = nessuno (#197). */
  use_band?: string;
}

export const TRANSVERTER_MAX_BANDS = 16;
export const TRANSVERTER_MAX_LO_HZ = 300_000_000_000;

export const TRANSVERTER_OFF: TransverterConfig = { enabled: false, bands: [] };

/** Frequenza operativa -> IF; `null` se negativa, nulla o non intera. */
export function toIf(b: TransverterBand, operatingHz: number): number | null {
  const hz = b.inverted ? b.lo_hz - operatingHz : operatingHz - b.lo_hz;
  return Number.isSafeInteger(hz) && hz > 0 ? hz : null;
}

/** IF -> frequenza operativa; `null` se negativa, nulla o non intera. */
export function toOperating(b: TransverterBand, ifHz: number): number | null {
  const hz = b.inverted ? b.lo_hz - ifHz : b.lo_hz + ifHz;
  return Number.isSafeInteger(hz) && hz > 0 ? hz : null;
}

/** Una proposta per una riga nuova: la prima banda microonde non ancora usata, con il suo LO tipico per una IF a 144 MHz. */
export function newTransverterBand(used: readonly string[]): TransverterBand {
  const typical: ReadonlyArray<readonly [string, number]> = [
    ['3cm', 10_224_000_000],
    ['23cm', 1_152_000_000],
    ['13cm', 2_176_000_000],
    ['6cm', 5_616_000_000],
    ['1.25cm', 23_904_000_000],
    ['70cm', 288_000_000],
  ];
  const pick = typical.find(([band]) => !used.includes(band)) ?? ['9cm', 3_256_000_000];
  return { band: pick[0], if_band: '2m', lo_hz: pick[1], inverted: false };
}

/** Il problema della sezione, come lo direbbe il core (`bad_transverter`), o `null`. */
export function transverterIssue(c: TransverterConfig | undefined): string | null {
  if (!c) return null;
  if (c.bands.length > TRANSVERTER_MAX_BANDS) return 'bad_transverter';
  const seen = new Set<string>();
  for (const b of c.bands) {
    if (!BAND_NAMES.includes(b.band) || !BAND_NAMES.includes(b.if_band) || b.band === b.if_band) return 'bad_transverter';
    if (!Number.isSafeInteger(b.lo_hz) || b.lo_hz <= 0 || b.lo_hz > TRANSVERTER_MAX_LO_HZ) return 'bad_transverter';
    if (seen.has(b.band)) return 'bad_transverter';
    seen.add(b.band);
  }
  return null;
}

/** La IF d'esempio dell'anteprima: inizio del segmento a banda stretta della banda della radio piu' 100 kHz (144,100 MHz per i 2 m). */
function sampleIf(ifBand: string): number | null {
  const edges: Record<string, number> = { '2m': 144_100_000, '70cm': 432_100_000, '6m': 50_100_000, '10m': 28_100_000, '4m': 70_100_000, '23cm': 1_296_100_000, '1.25m': 222_100_000 };
  return edges[ifBand] ?? null;
}

/** MHz con la virgola e i migliaia separati da uno spazio stretto, tre decimali: «10 368,100». */
export function mhz(hz: number): string {
  const [int = '', dec = ''] = (hz / 1e6).toFixed(3).split('.');
  return `${int.replace(/\B(?=(\d{3})+(?!\d))/g, ' ')},${dec}`;
}

/**
 * L'anteprima di una riga: una IF d'esempio nella banda della radio e la frequenza operativa che ne viene, con l'esito («ok» se la
 * frequenza operativa cade nella banda scelta). `null` se non si sa calcolare.
 */
export function transverterPreview(b: TransverterBand): { ifHz: number; operatingHz: number | null; inBand: boolean } | null {
  const ifHz = sampleIf(b.if_band);
  if (ifHz === null || !(b.lo_hz > 0)) return null;
  const operatingHz = toOperating(b, ifHz);
  return { ifHz, operatingHz, inBand: operatingHz !== null && bandOf(operatingHz) === b.band };
}
