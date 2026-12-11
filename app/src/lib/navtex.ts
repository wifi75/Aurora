import type { Key } from '../i18n';
import { onDigi, type DigiStreamEvent } from './digiBus';

/** Un messaggio NAVTEX ricevuto (evento `navtex` dei modi testuali: intestazione B1B2nn in `message`, testo in `text`). */
export interface NavtexMsg {
  /** Ora di arrivo (ms, UTC). */
  time_ms: number;
  /** B1: la stazione (A-Z). */
  station: string;
  /** B2: il tipo di messaggio (A-Z). */
  subject: string;
  /** nn: il numero (0 = urgente). */
  number: number;
  text: string;
  /** `NNNN` ricevuto. */
  complete: boolean;
}

/** Le frequenze NAVTEX (kHz), solo a titolo informativo: Aurora non le scrive alla radio. */
export const NAVTEX_FREQS_KHZ = [518, 490, 4209.5] as const;

/** I tipi di messaggio B2 con un testo proprio (V-Y: servizi speciali; gli altri: riservati). */
export const NAVTEX_SUBJECTS = ['A', 'B', 'C', 'D', 'E', 'F', 'G', 'H', 'J', 'K', 'L', 'V', 'W', 'X', 'Y', 'Z'] as const;

/** La chiave del testo del tipo B2. */
export function subjectKey(subject: string): Key {
  if (subject.length === 1 && 'VWXY'.includes(subject)) return 'navtex.subj.V';
  return (NAVTEX_SUBJECTS as readonly string[]).includes(subject) ? (`navtex.subj.${subject}` as Key) : 'navtex.subj.other';
}

/** Un messaggio che non si puo' nascondere (come nei ricevitori NAVTEX veri): avvisi di navigazione (A), meteo (B), soccorso (D), numero 00. */
export function isMandatory(m: Pick<NavtexMsg, 'subject' | 'number'>): boolean {
  return m.subject === 'A' || m.subject === 'B' || m.subject === 'D' || m.number === 0;
}

export interface NavtexFilter {
  /** Le stazioni B1 nascoste. */
  hiddenStations: string[];
  /** I tipi B2 nascosti. */
  hiddenSubjects: string[];
}

export const NO_FILTER: NavtexFilter = { hiddenStations: [], hiddenSubjects: [] };

export function isVisible(m: NavtexMsg, f: NavtexFilter): boolean {
  return isMandatory(m) || (!f.hiddenStations.includes(m.station) && !f.hiddenSubjects.includes(m.subject));
}

/** Il messaggio di un evento `navtex`, o null se l'intestazione non e' valida. */
export function fromEvent(e: Pick<DigiStreamEvent, 'kind' | 'message' | 'text' | 'state'>, now: number): NavtexMsg | null {
  if (e.kind !== 'navtex') return null;
  const h = /^([A-Z])([A-Z])(\d\d)$/.exec(e.message ?? '');
  if (!h?.[1] || !h[2] || !h[3]) return null;
  return { time_ms: now, station: h[1], subject: h[2], number: Number(h[3]), text: e.text ?? '', complete: e.state === 'complete' };
}

/** L'intestazione B1B2nn. */
export function header(m: NavtexMsg): string {
  return `${m.station}${m.subject}${String(m.number).padStart(2, '0')}`;
}

/** I messaggi come testo da salvare (dal piu' vecchio): ora UTC, intestazione, testo. */
export function toText(list: NavtexMsg[]): string {
  return list
    .map((m) => `${new Date(m.time_ms).toISOString().slice(0, 16).replace('T', ' ')} UTC  ZCZC ${header(m)}${m.complete ? '' : ' (?)'}\r\n${m.text.replace(/\n/g, '\r\n')}\r\nNNNN\r\n`)
    .join('\r\n');
}

// --- l'elenco dei messaggi: resta anche lasciando la pagina, salvato nel browser (ultimi MAX) ---

const KEY = 'aurora.navtex.messages';
const MAX = 300;
let list: NavtexMsg[] = load();
const listeners = new Set<() => void>();

function load(): NavtexMsg[] {
  try {
    const v: unknown = JSON.parse(localStorage.getItem(KEY) ?? '[]');
    return Array.isArray(v) ? (v as NavtexMsg[]).filter((m) => typeof m?.station === 'string' && typeof m?.text === 'string') : [];
  } catch {
    return [];
  }
}

function store(): void {
  try {
    localStorage.setItem(KEY, JSON.stringify(list));
  } catch {
    // spazio finito: l'elenco resta in memoria
  }
  for (const l of listeners) l();
}

export function getNavtex(): NavtexMsg[] {
  return list;
}

export function addNavtex(m: NavtexMsg): void {
  list = [...list, m].slice(-MAX);
  store();
}

export function clearNavtex(): void {
  list = [];
  store();
}

export function onNavtex(listener: () => void): () => void {
  listeners.add(listener);
  return () => listeners.delete(listener);
}

let started = false;

/** Comincia a raccogliere i messaggi dagli eventi (una volta sola). */
export function startNavtex(): void {
  if (started) return;
  started = true;
  onDigi((e) => {
    const m = fromEvent(e, Date.now());
    if (m) addNavtex(m);
  });
}
