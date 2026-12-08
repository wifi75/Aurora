import { create } from 'zustand';
import type { DecodedMessage, DecodeTag } from '../api/schemas';
import { browserStorage } from './theme';
import { senderOf, wishReason, type Wishlist } from './wishlist';

/**
 * Aurora Alert: le stazioni che meritano attenzione, ricavate dalle decodifiche che il motore gia' etichetta (novita' di paese, zona,
 * griglia, prefisso, nominativo) e dalla lista dei desiderati. Qui solo la logica (classificazione, raccolta, filtri), senza grafica.
 */

/** I tipi di avviso, dal piu' importante. */
export const ALERT_KINDS = ['wanted', 'dxcc', 'dxccBand', 'zone', 'itu', 'grid', 'px', 'call', 'callBand'] as const;
export type AlertKind = (typeof ALERT_KINDS)[number];

/** La novita' del motore che corrisponde a ogni tipo (il motore da' un'etichetta sola per decodifica, la piu' importante). */
const TAG_KIND: Partial<Record<DecodeTag, AlertKind>> = {
  new_dxcc: 'dxcc',
  new_dxcc_band: 'dxccBand',
  new_zone: 'zone',
  new_zone_band: 'zone',
  new_itu: 'itu',
  new_itu_band: 'itu',
  new_grid: 'grid',
  new_grid_band: 'grid',
  new_px: 'px',
  new_px_band: 'px',
  new_call: 'call',
  new_call_band: 'callBand',
};

/** L'etichetta del motore da accendere perche' un tipo venga calcolato (vedi `highlightFor.ts`). */
export const KIND_TAG: Partial<Record<AlertKind, DecodeTag>> = {
  dxcc: 'new_dxcc',
  dxccBand: 'new_dxcc_band',
  zone: 'new_zone',
  itu: 'new_itu',
  grid: 'new_grid',
  px: 'new_px',
  call: 'new_call',
  callBand: 'new_call_band',
};

/** I tipi di avviso di una decodifica: quello dell'etichetta del motore e, se la stazione e' nella lista, «desiderato». */
export function classify(d: Pick<DecodedMessage, 'text' | 'tag' | 'country'>, wishlist: Wishlist, band: string | null, grid: string | null): AlertKind[] {
  const out: AlertKind[] = [];
  const sender = senderOf(d.text);
  if (!sender) return out;
  if (wishReason(wishlist, sender.call, grid ?? sender.grid, d.country ?? null, band)) out.push('wanted');
  const k = d.tag ? TAG_KIND[d.tag] : undefined;
  if (k) out.push(k);
  return out;
}

/** Una stazione in avviso. */
export interface AlertItem {
  call: string;
  kinds: AlertKind[];
  /** Il tipo piu' importante (per colore e ordine). */
  top: AlertKind;
  country: string | null;
  grid: string | null;
  band: string | null;
  mode: string;
  /** Frequenza della radio + scostamento audio, Hz. */
  freqHz: number;
  snr: number;
  /** L'ora dell'ultima ricezione (ms UTC del giorno, come le decodifiche). */
  timeMs: number;
  /** Ora del PC alla prima comparsa, per suoni e animazioni. */
  since: number;
  /** L'id della decodifica piu' recente: per rispondere. */
  decodeId: number;
  text: string;
  cq: boolean;
  lotw: string | null;
}

export interface Context {
  wishlist: Wishlist;
  dialHz: number;
  band: string | null;
  mode: string;
  /** Il proprio nominativo: le proprie trasmissioni non sono avvisi. */
  myCall: string;
  now: number;
}

const rank = (k: AlertKind) => ALERT_KINDS.indexOf(k);

/**
 * Aggiunge alle stazioni gia' in avviso quelle delle decodifiche nuove (dalla piu' recente). Una stazione resta una riga sola: si aggiornano
 * ora, SNR, frequenza e decodifica; i tipi si sommano. Il locatore si ricorda dai messaggi che lo dicono (CQ, risposte).
 */
export function collect(prev: ReadonlyMap<string, AlertItem>, decodes: readonly DecodedMessage[], grids: Map<string, string>, ctx: Context): Map<string, AlertItem> {
  const next = new Map(prev);
  const me = ctx.myCall.trim().toUpperCase();
  // dalla piu' vecchia alla piu' recente: l'ultima vince
  for (let i = decodes.length - 1; i >= 0; i--) {
    const d = decodes[i]!;
    if (d.id < 0) continue;
    const sender = senderOf(d.text);
    if (!sender) continue;
    const call = sender.call.toUpperCase();
    if (call === me) continue;
    if (sender.grid) grids.set(call, sender.grid);
    const grid = grids.get(call) ?? null;
    const kinds = classify(d, ctx.wishlist, ctx.band, grid);
    const old = next.get(call);
    if (kinds.length === 0 && !old) continue;
    // gia' contata (le decodifiche si rileggono a ogni aggiornamento) o piu' vecchia di quella in elenco
    if (old && (old.decodeId === d.id || old.timeMs > d.time_ms)) continue;
    const all = [...new Set([...(old?.kinds ?? []), ...kinds])].sort((a, b) => rank(a) - rank(b));
    next.set(call, {
      call,
      kinds: all,
      top: all[0]!,
      country: d.country ?? old?.country ?? null,
      grid,
      band: ctx.band,
      mode: ctx.mode,
      freqHz: ctx.dialHz + d.freq_hz,
      snr: d.snr,
      timeMs: d.time_ms,
      since: old?.since ?? ctx.now,
      decodeId: d.id,
      text: d.text,
      cq: /^(CQ|QRZ)\s/i.test(d.text.trim()),
      lotw: d.lotw_last_upload ?? old?.lotw ?? null,
    });
  }
  return next;
}

/** Toglie le stazioni non piu' ricevute da `keepMs` (rispetto alla ricezione piu' recente). */
export function prune(items: Map<string, AlertItem>, newestMs: number, keepMs: number): Map<string, AlertItem> {
  for (const [k, v] of items) if (newestMs - v.timeMs > keepMs) items.delete(k);
  return items;
}

export interface AlertFilter {
  kinds: ReadonlySet<AlertKind>;
  /** Banda scelta, o '' per tutte. */
  band: string;
  onlyCq: boolean;
  search: string;
}

/** Le righe da mostrare: filtrate per tipo, banda, solo CQ e testo cercato; le piu' importanti e poi le piu' recenti prima. */
export function filterAlerts(items: Iterable<AlertItem>, f: AlertFilter, hidden: ReadonlySet<string> = new Set()): AlertItem[] {
  const q = f.search.trim().toUpperCase();
  return [...items]
    .filter((a) => !hidden.has(a.call))
    .filter((a) => a.kinds.some((k) => f.kinds.has(k)))
    .filter((a) => f.band === '' || a.band === f.band)
    .filter((a) => !f.onlyCq || a.cq)
    .filter((a) => q === '' || a.call.includes(q) || (a.country ?? '').toUpperCase().includes(q) || (a.grid ?? '').includes(q))
    .sort((a, b) => rank(a.top) - rank(b.top) || b.timeMs - a.timeMs);
}

/** Le stazioni comparse per la prima volta adesso (non in `seen`), per il suono e il popup; `seen` si aggiorna. */
export function freshArrivals(items: Iterable<AlertItem>, seen: Set<string>): AlertItem[] {
  const out: AlertItem[] = [];
  for (const a of items) {
    if (seen.has(a.call)) continue;
    seen.add(a.call);
    out.push(a);
  }
  return out;
}

// ---- preferenze della finestra (spente di fabbrica) ----

export interface AlertPrefs {
  /** Tipi mostrati nell'elenco (di fabbrica tutti tranne «mai collegato», che con un log giovane sarebbe quasi ogni stazione). */
  kinds: AlertKind[];
  /** Tipi che suonano all'arrivo di una stazione (di fabbrica nessuno). */
  sound: AlertKind[];
  /** Tipi che fanno comparire un avviso del sistema (di fabbrica nessuno). */
  popup: AlertKind[];
  /** Il suono di Aurora usato (banca dei suoni). */
  soundId: string;
  /** Animazioni della finestra (impulsi, archi, carte che scivolano). */
  anim: boolean;
  /** Mappa NASA nella finestra. */
  map: boolean;
  /** Minuti senza ricezione dopo cui una stazione esce dall'elenco. */
  keepMin: number;
}

const KEY = 'aurora-alert';

export function defaultAlertPrefs(): AlertPrefs {
  return { kinds: ALERT_KINDS.filter((k) => k !== 'call' && k !== 'callBand'), sound: [], popup: [], soundId: 'chime', anim: true, map: true, keepMin: 15 };
}

const kindList = (v: unknown): AlertKind[] | null => (Array.isArray(v) ? v.filter((k): k is AlertKind => (ALERT_KINDS as readonly string[]).includes(k as string)) : null);

export function readAlertPrefs(storage: Pick<Storage, 'getItem'> | null): AlertPrefs {
  const p = defaultAlertPrefs();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return p;
    const o = JSON.parse(raw) as Record<string, unknown>;
    p.kinds = kindList(o.kinds) ?? p.kinds;
    p.sound = kindList(o.sound) ?? p.sound;
    p.popup = kindList(o.popup) ?? p.popup;
    if (typeof o.soundId === 'string' && /^[a-z0-9]{1,24}$/.test(o.soundId)) p.soundId = o.soundId;
    if (typeof o.anim === 'boolean') p.anim = o.anim;
    if (typeof o.map === 'boolean') p.map = o.map;
    if (typeof o.keepMin === 'number' && Number.isFinite(o.keepMin)) p.keepMin = Math.min(120, Math.max(1, Math.round(o.keepMin)));
  } catch {
    return defaultAlertPrefs();
  }
  return p;
}

interface AlertPrefsState {
  prefs: AlertPrefs;
  set(change: Partial<AlertPrefs>): void;
}

export const useAlertWindowPrefs = create<AlertPrefsState>((set, get) => ({
  prefs: readAlertPrefs(browserStorage()),
  set(change) {
    const next = { ...get().prefs, ...change };
    try {
      browserStorage()?.setItem(KEY, JSON.stringify(next));
    } catch {
      // senza archivio vale finche' la finestra resta aperta
    }
    set({ prefs: next });
  },
}));

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === KEY) useAlertWindowPrefs.setState({ prefs: readAlertPrefs(browserStorage()) });
  });
}

// ---- apertura della finestra e risposta dalla finestra ----

/** Apre (o porta davanti) la finestra di Aurora Alert: nel programma per Windows la crea il guscio, come le altre finestre a parte. */
export function openAlertWindow(): void {
  window.open(`${location.origin}/#/finestra/avvisi`, 'aurora-avvisi', 'width=1100,height=720');
}

/** Chiave dell'archivio con cui la finestra di Aurora Alert chiede alla finestra principale di rispondere a una decodifica. */
export const ALERT_REPLY_KEY = 'aurora.alert.reply';

/** Dalla finestra di Aurora Alert: la risposta la fa la finestra principale, con le stesse regole del doppio clic sull'elenco dei decode. */
export function requestReply(decodeId: number): void {
  try {
    browserStorage()?.setItem(ALERT_REPLY_KEY, JSON.stringify({ id: decodeId, at: Date.now() }));
  } catch {
    // senza archivio non si parla con la finestra principale
  }
}

/** Nella finestra principale: esegue le risposte chieste da Aurora Alert (solo richieste fresche). Restituisce la funzione per smettere. */
export function followReplyRequests(onReply: (id: number) => void): () => void {
  const onStorage = (e: StorageEvent) => {
    if (e.key !== ALERT_REPLY_KEY || !e.newValue) return;
    try {
      const { id, at } = JSON.parse(e.newValue) as { id?: unknown; at?: unknown };
      if (typeof id === 'number' && Number.isInteger(id) && id >= 0 && typeof at === 'number' && Date.now() - at < 10_000) onReply(id);
    } catch {
      // richiesta illeggibile: si ignora
    }
  };
  window.addEventListener('storage', onStorage);
  return () => window.removeEventListener('storage', onStorage);
}
