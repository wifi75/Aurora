import { create } from 'zustand';
import { browserStorage } from './theme';

/*
 * Attivatore POTA (richiesta #115), opzione spenta di fabbrica. Con l'opzione accesa la pagina FT8 mostra un riquadro: si scrive il parco,
 * si preme «Inizia attivazione», si contano i QSO e alla fine «Chiudi ed esporta» scrive il file ADIF del periodo (lo fa il core).
 * Lo stato (parco e inizio) resta salvato anche chiudendo Aurora e si toglie alla chiusura dell'attivazione.
 */

export interface PotaActivation {
  park: string;
  /** Inizio, ms Unix. */
  startMs: number;
}

export interface PotaActivatorPrefs {
  enabled: boolean;
  /** L'ultimo parco scritto (si ripropone la volta dopo). */
  park: string;
  /** L'attivazione in corso, o nessuna. */
  active: PotaActivation | null;
}

export const POTA_ACTIVATOR_KEY = 'aurora-pota-activator';

const PARK_RE = /^[A-Z0-9]{1,3}-\d{3,5}$/;

/** Il riferimento scritto, in maiuscolo e senza spazi. */
export function normalizePark(text: string): string {
  return text.trim().toUpperCase();
}

/** Vero per un riferimento POTA valido (`IT-0001`, `K-12345`). */
export function validPark(text: string): boolean {
  return PARK_RE.test(normalizePark(text));
}

export function defaultPotaActivator(): PotaActivatorPrefs {
  return { enabled: false, park: '', active: null };
}

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

export function readPotaActivator(storage: ReadableStorage): PotaActivatorPrefs {
  const base = defaultPotaActivator();
  try {
    const raw = storage?.getItem(POTA_ACTIVATOR_KEY);
    if (!raw) return base;
    const p = JSON.parse(raw) as Record<string, unknown> | null;
    if (typeof p !== 'object' || p === null) return base;
    const a = p.active as Record<string, unknown> | null | undefined;
    const active =
      a && typeof a === 'object' && typeof a.park === 'string' && validPark(a.park) && typeof a.startMs === 'number' && Number.isFinite(a.startMs) && a.startMs > 0
        ? { park: normalizePark(a.park), startMs: a.startMs }
        : null;
    return { enabled: p.enabled === true, park: typeof p.park === 'string' ? p.park : '', active };
  } catch {
    return base;
  }
}

export function savePotaActivator(storage: WritableStorage, prefs: PotaActivatorPrefs): void {
  try {
    storage?.setItem(POTA_ACTIVATOR_KEY, JSON.stringify(prefs));
  } catch {
    // senza archivio la scelta non viene ricordata
  }
}

interface PotaActivatorState {
  prefs: PotaActivatorPrefs;
  set(next: PotaActivatorPrefs): void;
}

export const usePotaActivator = create<PotaActivatorState>((set) => ({
  prefs: readPotaActivator(browserStorage()),
  set(next) {
    savePotaActivator(browserStorage(), next);
    set({ prefs: next });
  },
}));

// le scelte fatte in un'altra finestra (Impostazioni staccate) valgono subito anche qui
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === null || e.key === POTA_ACTIVATOR_KEY) usePotaActivator.setState({ prefs: readPotaActivator(browserStorage()) });
  });
}

/** Un QSO del log come lo serve `/log/qsos`: `date` `AAAA-MM-GG`, `time` `HH:MM:SS`, UTC. */
export interface LoggedQso {
  date: string;
  time: string;
  call: string;
  band: string;
  mode: string;
}

/** L'istante (ms Unix) di un QSO del log, o NaN se data e ora non si leggono. */
export function qsoTimeMs(q: Pick<LoggedQso, 'date' | 'time'>): number {
  const time = q.time.length === 5 ? `${q.time}:00` : q.time;
  return Date.parse(`${q.date}T${time}Z`);
}

/**
 * I conti dell'attivazione: `total` i QSO a log da `startMs` a `nowMs`, `valid` quelli che POTA conta per l'attivatore: la stessa stazione
 * vale una volta per banda e modo nello stesso giorno UTC (un nuovo giorno UTC, un'altra banda o un altro modo contano di nuovo).
 */
export function activationCounts(qsos: readonly LoggedQso[], startMs: number, nowMs: number): { total: number; valid: number } {
  const seen = new Set<string>();
  let total = 0;
  for (const q of qsos) {
    const at = qsoTimeMs(q);
    if (!Number.isFinite(at) || at < startMs || at > nowMs) continue;
    total += 1;
    seen.add(`${q.call.trim().toUpperCase()}|${q.band.toLowerCase()}|${q.mode.toUpperCase()}|${q.date}`);
  }
  return { total, valid: seen.size };
}

/** Il tempo passato dall'inizio come `H:MM:SS`. */
export function elapsedText(ms: number): string {
  const s = Math.max(0, Math.floor(ms / 1000));
  const h = Math.floor(s / 3600);
  const m = Math.floor((s % 3600) / 60);
  return `${h}:${String(m).padStart(2, '0')}:${String(s % 60).padStart(2, '0')}`;
}
