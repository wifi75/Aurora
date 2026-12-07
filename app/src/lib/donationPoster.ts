import { browserStorage } from './theme';

/**
 * Locandina delle donazioni all'avvio: quando mostrarla. Stato per installazione nell'archivio del browser del programma (come le altre
 * preferenze). Regole: «Magari piu' tardi», X o Esc = ricompare dopo 3 mesi (90 giorni); «Ho gia' donato» = mai piu'; al massimo 4 comparse
 * in tutto. La comparsa si conta quando la locandina si mostra: chiudere il programma con la locandina aperta vale «piu' tardi».
 */
export const DONATION_KEY = 'aurora-locandina-donazioni';
export const DONATION_MAX_SHOWS = 4;
export const DONATION_PAUSE_MS = 90 * 86_400_000;
export const DONATION_URL = 'https://aurora.iu3wjq.com/sostieni/';

export interface DonationState {
  /** Quante volte e' gia' comparsa. */
  shown: number;
  /** Da quando puo' ricomparire (ms epoch); 0 = subito. */
  nextAt: number;
  /** «Ho gia' donato»: non ricompare piu'. */
  donated: boolean;
}

const EMPTY: DonationState = { shown: 0, nextAt: 0, donated: false };

export function readDonationState(store: Storage | null = browserStorage()): DonationState {
  try {
    const raw = store?.getItem(DONATION_KEY);
    if (!raw) return { ...EMPTY };
    const v = JSON.parse(raw) as Partial<DonationState>;
    return {
      shown: typeof v.shown === 'number' && Number.isFinite(v.shown) ? Math.max(0, Math.floor(v.shown)) : 0,
      nextAt: typeof v.nextAt === 'number' && Number.isFinite(v.nextAt) ? v.nextAt : 0,
      donated: v.donated === true,
    };
  } catch {
    return { ...EMPTY };
  }
}

function write(state: DonationState, store: Storage | null): void {
  try {
    store?.setItem(DONATION_KEY, JSON.stringify(state));
  } catch {
    // senza archivio la locandina non si ricorda: meglio non mostrarla piu' in questa sessione (lo fa chi chiama)
  }
}

/** La locandina puo' comparire adesso? */
export function donationDue(state: DonationState, now: number): boolean {
  return !state.donated && state.shown < DONATION_MAX_SHOWS && now >= state.nextAt;
}

/** Mostrata: si conta subito e la prossima comparsa va a fra 3 mesi (anche se il programma si chiude con la locandina aperta). */
export function markDonationShown(now: number, store: Storage | null = browserStorage()): DonationState {
  const s = readDonationState(store);
  const next = { ...s, shown: s.shown + 1, nextAt: now + DONATION_PAUSE_MS };
  write(next, store);
  return next;
}

/** Opzione «Mostra la richiesta di donazioni all'avvio» (Impostazioni › Informazioni): accesa di fabbrica; spenta, la locandina non compare mai. */
export const DONATION_ENABLED_KEY = 'aurora-locandina-donazioni-attiva';

export function donationEnabled(store: Storage | null = browserStorage()): boolean {
  try {
    return store?.getItem(DONATION_ENABLED_KEY) !== '0';
  } catch {
    return true;
  }
}

export function setDonationEnabled(on: boolean, store: Storage | null = browserStorage()): void {
  try {
    store?.setItem(DONATION_ENABLED_KEY, on ? '1' : '0');
  } catch {
    // senza archivio vale finche' la finestra resta aperta
  }
}

/** «Ho gia' donato»: mai piu'. */
export function markDonated(store: Storage | null = browserStorage()): DonationState {
  const next = { ...readDonationState(store), donated: true };
  write(next, store);
  return next;
}
