import type { Key } from '../i18n';

/**
 * I campi extra del riquadro «Inserisci QSO» (pagina Digimodi, vista SSB/log normale): la riga principale (nominativo, nome, QTH, RST)
 * e' sempre in vista, gli altri si scelgono dal pulsante «Campi». La scelta e' per dispositivo (browser storage).
 *
 * Solo campi che il log sa registrare (`POST /log/qsos`: locatore, commento, stato/provincia, QSL di carta, frequenza, modo, data e ora di
 * inizio) o che il programma ricava dal nominativo e mostra senza salvarli (paese, zona CQ, zona ITU).
 */
export type EntryFieldId = 'grid' | 'comment' | 'state' | 'freq' | 'mode' | 'start' | 'qslSent' | 'qslRcvd' | 'country' | 'cq' | 'itu';

export interface EntryFieldDef {
  id: EntryFieldId;
  /** Chiave del testo dell'etichetta. */
  label: Key;
  /** Solo da vedere: il valore viene dalla radio, dall'orologio o dal database dei prefissi, non si scrive. */
  readOnly: boolean;
}

/** L'ordine e' quello in cui compaiono nella zona sotto la riga principale. */
export const ENTRY_FIELDS: readonly EntryFieldDef[] = [
  { id: 'grid', label: 'ssbc.f.grid', readOnly: false },
  { id: 'state', label: 'ssbc.f.state', readOnly: false },
  { id: 'freq', label: 'ssbc.f.freq', readOnly: true },
  { id: 'mode', label: 'ssbc.f.mode', readOnly: true },
  { id: 'start', label: 'ssbc.f.start', readOnly: true },
  { id: 'country', label: 'ssbc.f.country', readOnly: true },
  { id: 'cq', label: 'ssbc.f.cq', readOnly: true },
  { id: 'itu', label: 'ssbc.f.itu', readOnly: true },
  { id: 'qslSent', label: 'ssbc.f.qslSent', readOnly: false },
  { id: 'qslRcvd', label: 'ssbc.f.qslRcvd', readOnly: false },
  { id: 'comment', label: 'ssbc.f.comment', readOnly: false },
];

/** Predefinito sobrio: locatore, commento, frequenza e modo. */
export const DEFAULT_ENTRY_FIELDS: readonly EntryFieldId[] = ['grid', 'freq', 'mode', 'comment'];

export const ENTRY_FIELDS_KEY = 'aurora.digi.entryfields';

const KNOWN = new Set<string>(ENTRY_FIELDS.map((f) => f.id));

/** La scelta salvata: un elenco di id. Valore mancante o rovinato = predefinito; id sconosciuti (di un'altra versione) si scartano. */
export function readEntryFields(storage: Pick<Storage, 'getItem'> | null): EntryFieldId[] {
  try {
    const raw = storage?.getItem(ENTRY_FIELDS_KEY);
    if (raw === null || raw === undefined) return [...DEFAULT_ENTRY_FIELDS];
    const v: unknown = JSON.parse(raw);
    if (!Array.isArray(v)) return [...DEFAULT_ENTRY_FIELDS];
    return ENTRY_FIELDS.filter((f) => v.includes(f.id) && KNOWN.has(f.id)).map((f) => f.id);
  } catch {
    return [...DEFAULT_ENTRY_FIELDS];
  }
}

export function writeEntryFields(storage: Pick<Storage, 'setItem'> | null, ids: readonly EntryFieldId[]): void {
  try {
    storage?.setItem(ENTRY_FIELDS_KEY, JSON.stringify(ids));
  } catch {
    // la scelta vale comunque finche' la pagina e' aperta
  }
}

/** Accende o spegne un campo mantenendo l'ordine della zona. */
export function toggleEntryField(ids: readonly EntryFieldId[], id: EntryFieldId, on: boolean): EntryFieldId[] {
  return ENTRY_FIELDS.filter((f) => (f.id === id ? on : ids.includes(f.id))).map((f) => f.id);
}

/** La frequenza come si legge a colpo d'occhio: MHz con quattro decimali (`14.0745`); `—` se la radio non la da'. */
export function formatEntryFreq(hz: number): string {
  return hz > 0 ? (hz / 1_000_000).toFixed(4) : '—';
}

/** Data e ora UTC di inizio: `AAAA-MM-GG HH:MM`. */
export function formatEntryStart(d: Date): string {
  return d.toISOString().slice(0, 16).replace('T', ' ');
}

/** Finestra del doppio Esc che svuota tutti i campi di «Inserisci QSO» (ms). */
export const DOUBLE_ESC_MS = 500;

/** Il secondo Esc arriva entro la finestra dal primo? (`prev` = istante dell'Esc precedente, `null` = nessuno.) */
export function isDoubleEsc(prev: number | null, now: number, windowMs: number = DOUBLE_ESC_MS): boolean {
  return prev !== null && now >= prev && now - prev <= windowMs;
}
