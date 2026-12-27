/**
 * Lo spettro radio largo della chiavetta (#191), per la pagina Satelliti: scelta dell'utente (spento di fabbrica), etichetta della
 * banda e colore della cascata.
 */
import { browserStorage } from './theme';

type KeyValueStore = Pick<Storage, 'getItem' | 'setItem' | 'removeItem'>;

const KEY = 'aurora-sat-rfspec';

/** Letto dalla memoria del browser: vero solo se l'utente l'ha acceso. */
export function readRfSpectrumOn(store: KeyValueStore | null = browserStorage()): boolean {
  try {
    return store?.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

export function saveRfSpectrumOn(on: boolean, store: KeyValueStore | null = browserStorage()): void {
  try {
    if (on) store?.setItem(KEY, '1');
    else store?.removeItem(KEY);
  } catch {
    // memoria non disponibile: la scelta vale fino alla chiusura
  }
}

/** «145,800 MHz ± 1,2 MHz»: il centro e meta' della larghezza dello spettro. */
export function bandLabel(centerHz: number, sampleRate: number): string {
  const mhz = (hz: number) => (hz / 1e6).toLocaleString(undefined, { minimumFractionDigits: 3, maximumFractionDigits: 3 });
  const half = sampleRate / 2;
  const halfText = half >= 1e6 ? `${(half / 1e6).toLocaleString(undefined, { maximumFractionDigits: 2 })} MHz` : `${Math.round(half / 1e3)} kHz`;
  return `${mhz(centerHz)} MHz ± ${halfText}`;
}

/** Il colore di un punto della cascata: 0 = fondo (blu scuro), 1 = picco (giallo chiaro). Tre numeri 0-255. */
export function heatColor(v: number): [number, number, number] {
  const x = Number.isFinite(v) ? Math.min(1, Math.max(0, v)) : 0;
  if (x < 0.5) {
    const k = x / 0.5;
    return [Math.round(10 + 30 * k), Math.round(20 + 90 * k), Math.round(60 + 160 * k)];
  }
  const k = (x - 0.5) / 0.5;
  return [Math.round(40 + 215 * k), Math.round(110 + 135 * k), Math.round(220 - 140 * k)];
}

/** Fondo e picco della scala da mostrare per una riga di valori in dB: il fondo e' il 10° percentile, il picco almeno 20 dB sopra. */
export function rangeOf(values: readonly number[]): { lo: number; hi: number } {
  if (values.length === 0) return { lo: -100, hi: -60 };
  const sorted = [...values].sort((a, b) => a - b);
  const lo = sorted[Math.floor(sorted.length * 0.1)] ?? -100;
  const hi = Math.max(lo + 20, sorted[sorted.length - 1] ?? -60);
  return { lo, hi };
}
