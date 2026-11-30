import type { DecodedMessage } from '../api/schemas';
import { senderOf } from './wishlist';

/** Le colonne di «Attività di banda» per cui si può ordinare. */
export type SortCol = 'time' | 'snr' | 'dt' | 'freq' | 'msg' | 'country' | 'tag';
export interface SortState {
  col: SortCol;
  dir: 'asc' | 'desc';
}

const COLS: readonly SortCol[] = ['time', 'snr', 'dt', 'freq', 'msg', 'country', 'tag'];

/**
 * Il clic sul titolo di una colonna: crescente, poi decrescente, poi di nuovo l'ordine di arrivo (di fabbrica, `null`).
 * Un clic su un'altra colonna riparte da crescente.
 */
export function nextSort(state: SortState | null, col: SortCol): SortState | null {
  if (!state || state.col !== col) return { col, dir: 'asc' };
  return state.dir === 'asc' ? { col, dir: 'desc' } : null;
}

/** La chiave di una riga per la colonna scelta: numero per i valori numerici, testo (senza maiuscole) per gli altri. */
function keyOf(d: DecodedMessage, col: SortCol): number | string {
  switch (col) {
    case 'time':
      return d.time_ms;
    case 'snr':
      return d.snr;
    case 'dt':
      return d.delta_time;
    case 'freq':
      return d.freq_hz;
    case 'msg':
      return (senderOf(d.text)?.call ?? d.text).toUpperCase();
    case 'country':
      return (d.country ?? '').toLowerCase();
    case 'tag':
      return d.tag ?? '';
  }
}

/**
 * Le righe nell'ordine scelto. Non perde né duplica righe; a parità di chiave resta l'ordine di arrivo (ordinamento stabile), e le
 * righe senza il valore (paese sconosciuto) vanno sempre in fondo. Senza ordine scelto la lista torna com'è.
 */
export function sortDecodes(list: DecodedMessage[], state: SortState | null): DecodedMessage[] {
  if (!state) return list;
  const sign = state.dir === 'asc' ? 1 : -1;
  const indexed = list.map((d, i) => ({ d, i, k: keyOf(d, state.col) }));
  indexed.sort((a, b) => {
    const aEmpty = a.k === '';
    const bEmpty = b.k === '';
    if (aEmpty !== bEmpty) return aEmpty ? 1 : -1;
    if (a.k < b.k) return -sign;
    if (a.k > b.k) return sign;
    return a.i - b.i;
  });
  return indexed.map((x) => x.d);
}

const storageKey = (windowKey: string) => `${windowKey}.sort`;

/** L'ordine ricordato per questa finestra; qualunque problema con l'archivio o un valore strano = ordine di arrivo. */
export function readSort(storage: Pick<Storage, 'getItem'> | null, windowKey: string): SortState | null {
  try {
    const raw = storage?.getItem(storageKey(windowKey));
    if (!raw) return null;
    const parsed = JSON.parse(raw) as { col?: unknown; dir?: unknown };
    if ((COLS as readonly unknown[]).includes(parsed.col) && (parsed.dir === 'asc' || parsed.dir === 'desc')) return { col: parsed.col as SortCol, dir: parsed.dir };
  } catch {
    // archivio non leggibile: si parte dall'ordine di arrivo
  }
  return null;
}

export function saveSort(storage: Pick<Storage, 'setItem' | 'removeItem'> | null, windowKey: string, state: SortState | null): void {
  try {
    if (state) storage?.setItem(storageKey(windowKey), JSON.stringify(state));
    else storage?.removeItem(storageKey(windowKey));
  } catch {
    // senza archivio l'ordine non viene ricordato, ma l'elenco funziona lo stesso
  }
}
