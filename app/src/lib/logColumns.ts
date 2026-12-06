import type { QslServiceKey } from '../api/client';
import { QSL_SERVICES } from './qslServices';

/** Una colonna di conferma del log: servizio e lato (`qsl.sent`, `lotw.rcvd`...). */
export type QslColumn = `${QslServiceKey}.${'sent' | 'rcvd'}`;

/** I gruppi del selettore delle colonne: QSL di carta, LoTW, eQSL, QRZ.com e i servizi solo di invio insieme. */
export const QSL_COLUMN_GROUPS: readonly { id: string; services: readonly QslServiceKey[] }[] = [
  { id: 'qsl', services: ['qsl'] },
  { id: 'lotw', services: ['lotw'] },
  { id: 'eqsl', services: ['eqsl'] },
  { id: 'qrz', services: ['qrz'] },
  { id: 'upload', services: ['clublog', 'hamqth', 'hrdlog'] },
];

/** Le colonne di un servizio: inviata e, se il servizio la ha, ricevuta. */
export function columnsOf(service: QslServiceKey): QslColumn[] {
  const info = QSL_SERVICES.find((s) => s.key === service);
  return info?.hasRcvd ? [`${service}.sent`, `${service}.rcvd`] : [`${service}.sent`];
}

/** Tutte le colonne, nell'ordine dei gruppi. */
export const ALL_QSL_COLUMNS: readonly QslColumn[] = QSL_COLUMN_GROUPS.flatMap((g) => g.services.flatMap(columnsOf));

/** Di fabbrica: QSL di carta e LoTW. */
export const DEFAULT_QSL_COLUMNS: readonly QslColumn[] = ['qsl.sent', 'qsl.rcvd', 'lotw.sent', 'lotw.rcvd'];

const KEY = 'aurora-log-qsl-columns';

/** Le colonne scelte (ricordate nel browser); nell'ordine di [`ALL_QSL_COLUMNS`]. */
export function readQslColumns(store: Storage | null): QslColumn[] {
  try {
    const raw = store?.getItem(KEY);
    if (raw == null) return [...DEFAULT_QSL_COLUMNS];
    const list: unknown = JSON.parse(raw);
    if (!Array.isArray(list)) return [...DEFAULT_QSL_COLUMNS];
    return ALL_QSL_COLUMNS.filter((c) => list.includes(c));
  } catch {
    return [...DEFAULT_QSL_COLUMNS];
  }
}

export function saveQslColumns(store: Storage | null, cols: readonly QslColumn[]): void {
  try {
    store?.setItem(KEY, JSON.stringify(cols));
  } catch {
    // spazio pieno o archivio non disponibile: la scelta vale fino alla chiusura
  }
}

/** Accende o spegne delle colonne, tenendo l'ordine. */
export function withColumns(cols: readonly QslColumn[], change: readonly QslColumn[], on: boolean): QslColumn[] {
  return ALL_QSL_COLUMNS.filter((c) => (change.includes(c) ? on : cols.includes(c)));
}
