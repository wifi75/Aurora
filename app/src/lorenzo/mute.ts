import type { SoundEvent } from '../lib/soundAssign';

/**
 * Con la finestra di Lorenzo aperta, i suoni di Aurora per le stesse novita' tacciono: suona solo Lorenzo, con le sue regole (anche quando
 * in Lorenzo il suono di quel tipo e' spento: con Lorenzo aperto decidono le sue regole). La finestra di Lorenzo scrive un battito
 * nell'archivio del browser ogni 5 secondi; Aurora la considera aperta se il battito ha meno di 15 secondi, cosi' una chiusura brusca non
 * lascia Aurora muta. La chiave non comincia con «aurora» e quindi non va sul server: vale solo nel browser (o nel programma) dove Lorenzo
 * e' aperto, mai sul telefono o in un altro browser.
 */
export const LORENZO_BEAT_KEY = 'lorenzo-beat';
export const BEAT_EVERY_MS = 5_000;
export const BEAT_TTL_MS = 15_000;

/**
 * Gli eventi sonori di Aurora che Lorenzo copre con i suoi tipi di avviso. Restano ad Aurora: CQ, chiamate a me, messaggi in
 * trasmissione, nominativi gia' lavorati, CQ speciali, primo messaggio, QSO a log (e i suoni che non passano da qui: satelliti, radio,
 * errori).
 */
export const LORENZO_COVERED: ReadonlySet<SoundEvent> = new Set<SoundEvent>([
  'new_zone',
  'new_zone_band',
  'new_itu',
  'new_itu_band',
  'new_dxcc',
  'new_dxcc_band',
  'new_grid',
  'new_grid_band',
  'new_px',
  'new_px_band',
  'new_call',
  'new_call_band',
  'wanted',
  'new_dx_popup',
]);

export interface MuteState {
  /** Opzione «Lorenzo» accesa (Impostazioni > Lorenzo). */
  lorenzoOn: boolean;
  /** Interruttore «Con Lorenzo aperto, zittisci i suoni di Aurora» (acceso di fabbrica). */
  muteAurora: boolean;
  /** Ultimo battito della finestra di Lorenzo (ms), o null se non c'e'. */
  beat: number | null;
  now: number;
}

/** La finestra di Lorenzo e' aperta? Battito recente (e non nel futuro oltre un piccolo scarto d'orologio). */
export function lorenzoAlive(beat: number | null, now: number): boolean {
  return beat !== null && Number.isFinite(beat) && now - beat < BEAT_TTL_MS && beat - now < BEAT_EVERY_MS;
}

/** Il suono di Aurora per questo evento tace? Solo con Lorenzo acceso, aperto, interruttore acceso ed evento coperto da Lorenzo. */
export function auroraSilenced(event: SoundEvent | null | undefined, s: MuteState): boolean {
  if (!event || !s.lorenzoOn || !s.muteAurora) return false;
  if (!LORENZO_COVERED.has(event)) return false;
  return lorenzoAlive(s.beat, s.now);
}

function readJson(storage: Pick<Storage, 'getItem'>, key: string): Record<string, unknown> | null {
  try {
    const v = JSON.parse(storage.getItem(key) ?? 'null') as unknown;
    return v && typeof v === 'object' ? (v as Record<string, unknown>) : null;
  } catch {
    return null;
  }
}

/** Lo stato letto dall'archivio del browser (preferenze di Aurora e di Lorenzo, battito). */
export function readMuteState(storage: Pick<Storage, 'getItem'> | null, now = Date.now()): MuteState {
  if (!storage) return { lorenzoOn: false, muteAurora: true, beat: null, now };
  const app = readJson(storage, 'aurora-prefs');
  const lor = readJson(storage, 'aurora-lorenzo');
  const raw = Number(storage.getItem(LORENZO_BEAT_KEY));
  return {
    lorenzoOn: app?.lorenzo === true,
    muteAurora: lor?.muteAurora !== false,
    beat: Number.isFinite(raw) && raw > 0 ? raw : null,
    now,
  };
}

/** Per i chiamanti di Aurora: tace questo evento adesso? */
export function silencedByLorenzo(event: SoundEvent | null | undefined): boolean {
  if (typeof localStorage === 'undefined') return false;
  return auroraSilenced(event, readMuteState(localStorage));
}

/** Il battito della finestra di Lorenzo: parte subito, ogni 5 secondi, e si toglie alla chiusura. Restituisce la funzione che lo ferma. */
export function startLorenzoBeat(storage: Pick<Storage, 'setItem' | 'removeItem'> = localStorage): () => void {
  const beat = () => {
    try {
      storage.setItem(LORENZO_BEAT_KEY, String(Date.now()));
    } catch {
      // archivio pieno o vietato: Aurora non tace, nessun danno
    }
  };
  const stop = () => {
    try {
      storage.removeItem(LORENZO_BEAT_KEY);
    } catch {
      // niente
    }
  };
  beat();
  const id = window.setInterval(beat, BEAT_EVERY_MS);
  window.addEventListener('pagehide', stop);
  return () => {
    window.clearInterval(id);
    window.removeEventListener('pagehide', stop);
    stop();
  };
}
