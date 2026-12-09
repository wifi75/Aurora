import { create } from 'zustand';
import { putBandFilters } from '../api/client';
import { REMOTE_HOST } from './phone';
import type { DecodedMessage } from '../api/schemas';
import { browserStorage } from './theme';

export const CONTINENTS = ['AF', 'AN', 'AS', 'EU', 'NA', 'OC', 'SA'] as const;
export type OnlyMode = 'all' | 'cq' | 'cq_rrr' | 'cq_rr73';

/** Filtri dell'elenco dei messaggi, come la scheda Filtri del motore. Solo visualizzazione: nulla viene perso. */
export interface Filters {
  hideContinents: string[];
  hideCountries: string[];
  hideCalls: string[];
  only: OnlyMode;
  hideNonStandard: boolean;
  hideOwnContinent: boolean;
  /** Nasconde i CQ di stazioni gia' collegate su questa banda (il motore le segna `worked_call`); gli altri messaggi restano. */
  hideWorked: boolean;
  /** Con `hideWorked`: nasconde anche gli scambi delle stazioni gia' collegate, non solo i loro CQ («Hide B4» di WSJT-X). */
  hideWorkedAll: boolean;
  /** Nasconde le stazioni gia' collegate oggi o ieri (data UTC dell'ultimo QSO, `last_qso`): i CQ, o tutti i messaggi con `hideWorkedAll` («Hide stations worked today or yesterday» di WSJT-X). Spento di fabbrica. */
  hideWorkedRecent: boolean;
  /** Mostra in Attivita' di banda l'anno dell'ultimo QSO accanto alle stazioni gia' collegate. Spento di fabbrica. */
  showLastQsoYear: boolean;
  /** Mostra soltanto i messaggi di questi nominativi o prefissi (JA*); vuoto = tutti (la «Whitelist» di WSJT-X). */
  showOnlyCalls: string[];
  /** Nominativi o prefissi sempre visibili, anche se un altro filtro li nasconderebbe («Always Pass» di WSJT-X). */
  alwaysShowCalls: string[];
  /** Nominativi o prefissi da evidenziare nell'elenco («Highlight Whitelist entries» di WSJT-X). */
  highlightCalls: string[];
  /** Paesi da evidenziare nell'elenco («Highlight Territory» di WSJT-X). */
  highlightCountries: string[];
  /** Sospende tutti i filtri senza perderne le impostazioni (il «Bypass» di WSJT-X). */
  bypass: boolean;
  /** Novità da mostrare in Attività di banda (etichette del motore, logica «o»); vuoto = tutte le righe (pulsantino «Filtro»). */
  tags: string[];
  /** SNR minimo in dB; null = nessun limite. */
  minSnr: number | null;
  /** Distanza minima e massima in km (solo righe con locatore noto); null = nessun limite. */
  minKm: number | null;
  maxKm: number | null;
  /** Bande in cui Attività di banda mostra le righe; vuoto = tutte. */
  bands: string[];
  /** Nasconde i messaggi diretti a me (di solito restano evidenziati). */
  hideToMe: boolean;
  /** Solo chi manda il locatore (eccezione «Ha locatore» del filtro di Attivita' di banda). */
  hasGrid: boolean;
  /**
   * «Paese / griglia lavorati ma non confermati = nuovi» (issue #183): lo stato vero e' nelle impostazioni del motore
   * (`newDXCCUnconfirmed`, `newGridUnconfirmed`); qui servono solo per ricordarlo nei preset. Spenti di fabbrica.
   */
  unconfirmedDxcc: boolean;
  unconfirmedGrid: boolean;
}

const KEY = 'aurora-filters';
const ONLY: readonly string[] = ['all', 'cq', 'cq_rrr', 'cq_rr73'];

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

export function defaultFilters(): Filters {
  return { hideContinents: [], hideCountries: [], hideCalls: [], only: 'all', hideNonStandard: false, hideOwnContinent: false, hideWorked: false, hideWorkedAll: false, hideWorkedRecent: false, showLastQsoYear: false, showOnlyCalls: [], alwaysShowCalls: [], highlightCalls: [], highlightCountries: [], bypass: false, tags: [], minSnr: null, minKm: null, maxKm: null, bands: [], hideToMe: false, hasGrid: false, unconfirmedDxcc: false, unconfirmedGrid: false };
}

const isCallToken = (token: string) =>
  token.length >= 3 && /^[A-Z0-9/]+$/.test(token) && /\d/.test(token) && /[A-Z]/.test(token) && !/^[A-R]{2}\d{2}$/.test(token);

const CQ_WORDS = ['CQ', 'CQDX', 'QRZ'];

/** Nominativo di chi trasmette: dopo il CQ (saltando i modificatori) o il secondo del messaggio. */
export function callOf(text: string): string | null {
  const tokens = text.trim().toUpperCase().split(/\s+/);
  if (CQ_WORDS.includes(tokens[0] ?? '')) {
    for (const token of tokens.slice(1)) {
      if (isCallToken(token)) return token;
      if (!/^[A-Z]{2,4}$/.test(token)) break;
    }
    return null;
  }
  const second = tokens[1];
  return second && isCallToken(second) ? second : null;
}

export const isCq = (text: string) => CQ_WORDS.includes(text.trim().toUpperCase().split(/\s+/)[0] ?? '');

function isStandard(text: string): boolean {
  if (text.includes('<')) return false;
  const tokens = text.trim().toUpperCase().split(/\s+/);
  if (CQ_WORDS.includes(tokens[0] ?? '')) return callOf(text) !== null;
  return tokens.length >= 2 && isCallToken(tokens[0] ?? '') && isCallToken(tokens[1] ?? '');
}

export function callMatches(call: string | null, pattern: string): boolean {
  if (!call) return false;
  const p = pattern.trim().toUpperCase();
  return p.endsWith('*') ? call.startsWith(p.slice(0, -1)) : call === p;
}

function signoff(text: string, strict: boolean): boolean {
  const last = text.trim().toUpperCase().split(/\s+/).at(-1) ?? '';
  return last === 'RR73' || last === '73' || (!strict && last === 'RRR');
}

/**
 * Filtri ed evidenziazioni per nominativo, prefisso, paese e «gia' collegato» confrontati con WSJT-X 3.3
 * (`MessageFilterLogic` richiamata da `widgets/mainwindow.cpp`, impostazioni in `Configuration.cpp`, GPL-3.0):
 * Blacklist = `hideCalls`, Whitelist = `showOnlyCalls`, Always Pass = `alwaysShowCalls`, Hide B4 = `hideWorked`/`hideWorkedAll`,
 * Highlight Whitelist entries = `highlightCalls`, Highlight Territory = `highlightCountries`, Bypass = `bypass`.
 */
const anyMatch = (call: string | null, patterns: string[]) => patterns.some((p) => p.trim() !== '' && callMatches(call, p));

/** Vero se la riga va evidenziata per nominativo/prefisso o per paese (vale anche con il bypass, come in WSJT-X per la Whitelist). */
export function isFilterHighlight(d: Pick<DecodedMessage, 'text' | 'country'>, filters: Filters): boolean {
  if (filters.highlightCalls.length > 0 && anyMatch(callOf(d.text), filters.highlightCalls)) return true;
  if (filters.highlightCountries.length > 0 && d.country) {
    const country = d.country.toLowerCase();
    return filters.highlightCountries.some((c) => c.trim() !== '' && c.trim().toLowerCase() === country);
  }
  return false;
}

/** Data di oggi o di ieri in UTC (`AAAA-MM-GG`): un QSO di queste date e' «recente» per i filtri. */
export function recentDates(now: Date = new Date()): [string, string] {
  const day = (t: number) => new Date(t).toISOString().slice(0, 10);
  return [day(now.getTime()), day(now.getTime() - 86_400_000)];
}

/** Vero se l'ultimo QSO (`AAAA-MM-GG`) e' di oggi o di ieri. */
export const isRecentQso = (lastQso: string | null | undefined, now: Date = new Date()): boolean => !!lastQso && recentDates(now).includes(lastQso.slice(0, 10));

/** L'anno (`AAAA`) dell'ultimo QSO, se la data e' valida. */
export const lastQsoYear = (lastQso: string | null | undefined): string | null => (lastQso && /^\d{4}-\d{2}-\d{2}/.test(lastQso) ? lastQso.slice(0, 4) : null);

export function applyFilters(decodes: DecodedMessage[], filters: Filters, ownContinent: string | null | undefined): DecodedMessage[] {
  if (filters.bypass) return decodes;
  const recent = filters.hideWorkedRecent ? recentDates() : null;
  const countries = filters.hideCountries.map((c) => c.trim().toLowerCase());
  return decodes.filter((d) => {
    if (filters.alwaysShowCalls.length > 0 && anyMatch(callOf(d.text), filters.alwaysShowCalls)) return true;
    if (filters.showOnlyCalls.length > 0 && !anyMatch(callOf(d.text), filters.showOnlyCalls)) return false;
    if (d.continent && filters.hideContinents.includes(d.continent)) return false;
    if (filters.hideOwnContinent && ownContinent && d.continent === ownContinent) return false;
    if (d.country && countries.includes(d.country.toLowerCase())) return false;
    if (filters.hideCalls.length > 0) {
      const call = callOf(d.text);
      if (filters.hideCalls.some((p) => callMatches(call, p))) return false;
    }
    if (filters.only === 'cq' && !isCq(d.text)) return false;
    if (filters.only === 'cq_rrr' && !isCq(d.text) && !signoff(d.text, false)) return false;
    if (filters.only === 'cq_rr73' && !isCq(d.text) && !signoff(d.text, true)) return false;
    if (filters.hideNonStandard && !isStandard(d.text)) return false;
    if (filters.hideWorked && d.tag === 'worked_call' && (filters.hideWorkedAll || isCq(d.text))) return false;
    if (recent && d.last_qso && recent.includes(d.last_qso.slice(0, 10)) && (filters.hideWorkedAll || isCq(d.text))) return false;
    return true;
  });
}

const strings = (value: unknown): string[] => (Array.isArray(value) ? value.filter((v): v is string => typeof v === 'string') : []);

const numberOrNull = (v: unknown, min: number, max: number): number | null =>
  typeof v === 'number' && Number.isFinite(v) ? Math.min(max, Math.max(min, Math.round(v))) : null;

/** Le etichette delle novità che il filtro di Attività di banda sa scegliere (le stesse di «CQ e novità»). */
export const CQ_TAG_LIST = [
  'cq', 'new_dxcc', 'new_dxcc_band', 'new_zone', 'new_zone_band', 'new_itu', 'new_itu_band',
  'new_grid', 'new_grid_band', 'new_px', 'new_px_band', 'new_call', 'new_call_band', 'worked_call',
] as const;

/** Quello che serve ai filtri propri di Attività di banda e che il messaggio da solo non dice. */
export interface ActivityContext {
  /** Banda corrente (es. «20m»), se nota. */
  band: string | null;
  /** Il mio nominativo, per «nascondi i messaggi a me». */
  isToMe: (text: string) => boolean;
  /** Distanza in km dalla stazione che trasmette, se se ne conosce il locatore. */
  distance: (text: string) => number | null;
  /** «Nuovo stato» / «nuovo stato sulla banda» (stati USA), se si sa. */
  stateTag?: (d: DecodedMessage) => string | null;
}

/** Le pillole degli stati USA: le decide Aurora (ricerca dei nominativi e log), non il motore. */
export const STATE_TAG_LIST = ['new_state', 'new_state_band'] as const;

/**
 * Filtri propri di Attività di banda, dopo `applyFilters` (che vale anche per «CQ e novità»): novità in «o»,
 * SNR, distanza, bande, messaggi a me. Rispetta il bypass e «sempre mostrati».
 */
export function applyActivityFilters(decodes: DecodedMessage[], filters: Filters, ctx: ActivityContext): DecodedMessage[] {
  if (filters.bypass) return decodes;
  const tags = filters.tags.length > 0 ? new Set(filters.tags) : null;
  const useKm = filters.minKm !== null || filters.maxKm !== null;
  if (!tags && filters.minSnr === null && !useKm && !filters.hideToMe && !filters.hasGrid && filters.bands.length === 0) return decodes;
  // banda esclusa: nessuna riga (si vede soltanto la propria trasmissione)
  if (filters.bands.length > 0 && ctx.band !== null && !filters.bands.includes(ctx.band)) return [];
  return decodes.filter((d) => {
    if (filters.alwaysShowCalls.length > 0 && anyMatch(callOf(d.text), filters.alwaysShowCalls)) return true;
    if (tags) {
      // «CQ» comprende ogni CQ, anche quelli con un'etichetta di novità
      const st = tags.has('new_state') || tags.has('new_state_band') ? ctx.stateTag?.(d) ?? null : null;
      // una novità assoluta e' anche novità sulla banda: «sulla banda» comprende la sua versione senza banda
      const widened = (t: string | null): boolean => t !== null && (tags.has(t) || (t.endsWith('_band') === false && tags.has(`${t}_band`)));
      const hit = widened(d.tag) || (tags.has('cq') && isCq(d.text)) || widened(st);
      if (!hit) return false;
    }
    if (filters.minSnr !== null && d.snr < filters.minSnr) return false;
    if (filters.hideToMe && ctx.isToMe(d.text)) return false;
    // «Ha locatore»: dopo i due nominativi c'e' un locatore a 4 (RR73 non conta)
    if (filters.hasGrid && !d.text.split(/\s+/).slice(2).some((w) => /^[A-R]{2}[0-9]{2}$/.test(w) && w !== 'RR73')) return false;
    if (useKm) {
      const km = ctx.distance(d.text);
      if (km === null) return false;
      if (filters.minKm !== null && km < filters.minKm) return false;
      if (filters.maxKm !== null && km > filters.maxKm) return false;
    }
    return true;
  });
}

export function readFilters(storage: ReadableStorage): Filters {
  const filters = defaultFilters();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return filters;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    filters.hideContinents = strings(parsed.hideContinents).filter((c) => (CONTINENTS as readonly string[]).includes(c));
    filters.hideCountries = strings(parsed.hideCountries);
    filters.hideCalls = strings(parsed.hideCalls);
    if (typeof parsed.only === 'string' && ONLY.includes(parsed.only)) filters.only = parsed.only as OnlyMode;
    filters.hideNonStandard = parsed.hideNonStandard === true;
    filters.hideOwnContinent = parsed.hideOwnContinent === true;
    filters.hideWorked = parsed.hideWorked === true;
    filters.hideWorkedAll = parsed.hideWorkedAll === true;
    filters.hideWorkedRecent = parsed.hideWorkedRecent === true;
    filters.showLastQsoYear = parsed.showLastQsoYear === true;
    filters.showOnlyCalls = strings(parsed.showOnlyCalls);
    filters.alwaysShowCalls = strings(parsed.alwaysShowCalls);
    filters.highlightCalls = strings(parsed.highlightCalls);
    filters.highlightCountries = strings(parsed.highlightCountries);
    filters.bypass = parsed.bypass === true;
    filters.tags = strings(parsed.tags).filter((t) => (CQ_TAG_LIST as readonly string[]).includes(t));
    filters.minSnr = numberOrNull(parsed.minSnr, -40, 40);
    filters.minKm = numberOrNull(parsed.minKm, 0, 25000);
    filters.maxKm = numberOrNull(parsed.maxKm, 0, 25000);
    filters.bands = strings(parsed.bands);
    filters.hideToMe = parsed.hideToMe === true;
    filters.hasGrid = parsed.hasGrid === true;
    filters.unconfirmedDxcc = parsed.unconfirmedDxcc === true;
    filters.unconfirmedGrid = parsed.unconfirmedGrid === true;
  } catch {
    return defaultFilters();
  }
  return filters;
}

export function saveFilters(storage: WritableStorage, filters: Filters): void {
  try {
    storage?.setItem(KEY, JSON.stringify(filters));
  } catch {
    // senza archivio i filtri non vengono ricordati, ma l'interfaccia funziona lo stesso
  }
}

/** Vero se almeno un filtro restringe l'elenco (le evidenziazioni e il bypass non contano). */
export function hasActiveFilters(f: Filters): boolean {
  return f.hideContinents.length > 0 || f.hideCountries.length > 0 || f.hideCalls.length > 0 || f.only !== 'all' || f.hideNonStandard
    || f.hideOwnContinent || f.hideWorked || f.hideWorkedRecent || f.showOnlyCalls.length > 0 || f.tags.length > 0 || f.minSnr !== null
    || f.minKm !== null || f.maxKm !== null || f.bands.length > 0 || f.hideToMe || f.hasGrid;
}

/** I filtri come li vede la lista di Attivita' di banda: in pausa passa tutto (il bypass), senza toccare i filtri salvati. */
export const listFilters = (f: Filters, paused: boolean): Filters => (paused && !f.bypass ? { ...f, bypass: true } : f);

/**
 * Nei modi beacon (WSPR, FST4W) il messaggio e' «NOMINATIVO LOCATORE POTENZA»: non ci sono CQ, secondo nominativo
 * ne' locatore dopo due nominativi, quindi «solo CQ», «nascondi non standard», «ha locatore», le novita' e la
 * Whitelist nasconderebbero ogni riga (issue #172). Per questi modi la lista li ignora; gli altri filtri restano.
 */
export const beaconFilters = (f: Filters): Filters => ({ ...f, only: 'all', hideNonStandard: false, hasGrid: false, tags: [], showOnlyCalls: [] });

interface PauseState {
  paused: boolean;
  setPaused(paused: boolean): void;
}

/**
 * «Filtri in pausa» di Attivita' di banda: solo in memoria (a ogni avvio i filtri sono attivi) e solo per la lista;
 * le Automazioni e le notifiche continuano a usare i filtri veri. Qualunque cambio dei filtri la termina.
 */
export const useFilterPause = create<PauseState>((set) => ({
  paused: false,
  setPaused: (paused) => set({ paused }),
}));

interface FiltersState {
  filters: Filters;
  set(change: Partial<Filters>): void;
  reset(): void;
}

/** Stato condiviso: cambiare un filtro nelle impostazioni aggiorna subito gli elenchi. */
export const useFilters = create<FiltersState>((set, get) => ({
  filters: readFilters(browserStorage()),
  set(change) {
    const next = { ...get().filters, ...change };
    saveFilters(browserStorage(), next);
    set({ filters: next });
    useFilterPause.setState({ paused: false });
    // anche le Automazioni seguono i filtri di Attivita' di banda; un client remoto (telefono, portatile in rete) non riscrive quelli del PC
    if (!REMOTE_HOST) void putBandFilters(next);
  },
  reset() {
    saveFilters(browserStorage(), defaultFilters());
    set({ filters: defaultFilters() });
    useFilterPause.setState({ paused: false });
    if (!REMOTE_HOST) void putBandFilters(defaultFilters());
  },
}));
