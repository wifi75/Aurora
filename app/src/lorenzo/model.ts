import { create } from 'zustand';
import type { DecodedMessage, DecodeTag } from '../api/schemas';
import type { SoundEvent } from '../lib/soundAssign';
import { browserStorage } from '../lib/theme';
import { senderOf, wishReason, type Wishlist } from '../lib/wishlist';

/**
 * Lorenzo: le stazioni che meritano attenzione, ricavate dalle decodifiche che il motore gia' etichetta (novita' di paese, zona,
 * griglia, prefisso, nominativo) e dalla lista dei desiderati. Qui solo la logica (classificazione, raccolta, filtri), senza grafica.
 */

/** I tipi di avviso, dal piu' importante. */
export const ALERT_KINDS = ['wanted', 'dxcc', 'dxccBand', 'zone', 'itu', 'grid', 'px', 'pota', 'sota', 'call', 'callBand'] as const;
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
  // attivazioni dai parchi e dalle cime: lo dice il CQ stesso («CQ POTA ...», «CQ SOTA ...»)
  if (/^CQ\s+POTA\s/i.test(d.text.trim())) out.push('pota');
  if (/^CQ\s+SOTA\s/i.test(d.text.trim())) out.push('sota');
  return out.sort((a, b) => ALERT_KINDS.indexOf(a) - ALERT_KINDS.indexOf(b));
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
  continent: string | null;
  /** Data dell'ultimo QSO con la stazione su questa banda (dal motore), o null se mai collegata. */
  lastQso: string | null;
  /** L'ultimo messaggio e' un saluto finale (73 o RR73): la stazione sta chiudendo un QSO. */
  closing: boolean;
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
      continent: d.continent ?? old?.continent ?? null,
      lastQso: d.last_qso ?? old?.lastQso ?? null,
      closing: /\s(RR)?73$/i.test(d.text.trim()),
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

// ---- preferenze (tutte nelle Impostazioni di Aurora, spente di fabbrica) ----

/** Le regole di un tipo di avviso. */
export interface KindRule {
  /** Si vede nell'elenco e sulle viste. */
  show: boolean;
  sound: boolean;
  voice: boolean;
  popup: boolean;
  /** Notifica sul telefono con ntfy (l'indirizzo e' quello della lista dei desiderati). */
  phone: boolean;
  /** Solo quando la stazione chiama CQ. */
  onlyCq: boolean;
  /** Solo quando la stazione chiude con 73 o RR73 (pronta per un altro QSO). */
  only73: boolean;
  /** SNR minimo (dB); sotto si mostra ma non suona ne' avvisa. */
  minSnr: number;
}

export type View = 'earth' | 'radar' | 'board';
export const VIEWS: readonly View[] = ['earth', 'radar', 'board'];

export interface LorenzoPrefs {
  rules: Record<AlertKind, KindRule>;
  /** Il suono di Aurora usato (banca dei suoni). */
  soundId: string;
  /** Dopo la voce registrata, il nome del paese detto dalla voce del sistema (se il sistema ne ha una). */
  sayCountry: boolean;
  /** Animazioni (impulsi, archi, fascio, carte che scivolano). */
  anim: boolean;
  /** La vista scelta. */
  view: View;
  /** Minuti senza ricezione dopo cui una stazione esce dall'elenco. */
  keepMin: number;
  /** Cerca nome e citta' della stazione scelta con le ricerche online di Aurora (QRZ.com, HamQTH). */
  lookup: boolean;
}

const KEY = 'aurora-lorenzo';

export function defaultRule(kind: AlertKind): KindRule {
  // «mai collegato» e' quasi ogni stazione con un log giovane: nascosto di fabbrica
  return { show: kind !== 'call' && kind !== 'callBand', sound: false, voice: false, popup: false, phone: false, onlyCq: false, only73: false, minSnr: -30 };
}

export function defaultLorenzoPrefs(): LorenzoPrefs {
  const rules = Object.fromEntries(ALERT_KINDS.map((k) => [k, defaultRule(k)])) as Record<AlertKind, KindRule>;
  return { rules, soundId: 'chime', sayCountry: false, anim: true, view: 'earth', keepMin: 15, lookup: true };
}

const BOOL_RULE_KEYS = ['show', 'sound', 'voice', 'popup', 'phone', 'onlyCq', 'only73'] as const;

export function readLorenzoPrefs(storage: Pick<Storage, 'getItem'> | null): LorenzoPrefs {
  const p = defaultLorenzoPrefs();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return p;
    const o = JSON.parse(raw) as Record<string, unknown>;
    const rules = (o.rules ?? {}) as Record<string, Record<string, unknown> | undefined>;
    for (const k of ALERT_KINDS) {
      const r = rules[k];
      if (!r || typeof r !== 'object') continue;
      for (const b of BOOL_RULE_KEYS) if (typeof r[b] === 'boolean') p.rules[k][b] = r[b];
      if (typeof r.minSnr === 'number' && Number.isFinite(r.minSnr)) p.rules[k].minSnr = Math.min(30, Math.max(-30, Math.round(r.minSnr)));
    }
    if (typeof o.soundId === 'string' && /^[a-z0-9]{1,24}$/.test(o.soundId)) p.soundId = o.soundId;
    for (const b of ['sayCountry', 'anim', 'lookup'] as const) if (typeof o[b] === 'boolean') p[b] = o[b];
    if (typeof o.view === 'string' && (VIEWS as readonly string[]).includes(o.view)) p.view = o.view as View;
    if (typeof o.keepMin === 'number' && Number.isFinite(o.keepMin)) p.keepMin = Math.min(120, Math.max(1, Math.round(o.keepMin)));
  } catch {
    return defaultLorenzoPrefs();
  }
  return p;
}

/** Le azioni che un arrivo fa scattare, secondo le regole dei suoi tipi (un tipo basta). */
export function triggered(
  a: Pick<AlertItem, 'kinds' | 'cq' | 'closing' | 'snr'>,
  rules: Record<AlertKind, KindRule>,
): { sound: boolean; voice: boolean; popup: boolean; phone: boolean; kind: AlertKind | null } {
  const out = { sound: false, voice: false, popup: false, phone: false, kind: null as AlertKind | null };
  for (const k of a.kinds) {
    const r = rules[k];
    if (!r.show || a.snr < r.minSnr || (r.onlyCq && !a.cq) || (r.only73 && !a.closing)) continue;
    if (r.sound || r.voice || r.popup || r.phone) out.kind ??= k;
    out.sound ||= r.sound;
    out.voice ||= r.voice;
    out.popup ||= r.popup;
    out.phone ||= r.phone;
  }
  return out;
}

/** I tipi mostrati. */
export function shownKinds(rules: Record<AlertKind, KindRule>): AlertKind[] {
  return ALERT_KINDS.filter((k) => rules[k].show);
}

interface LorenzoPrefsState {
  prefs: LorenzoPrefs;
  set(change: Partial<LorenzoPrefs>): void;
  setRule(kind: AlertKind, change: Partial<KindRule>): void;
}

export const useLorenzoPrefs = create<LorenzoPrefsState>((set, get) => ({
  prefs: readLorenzoPrefs(browserStorage()),
  set(change) {
    const next = { ...get().prefs, ...change };
    try {
      browserStorage()?.setItem(KEY, JSON.stringify(next));
    } catch {
      // senza archivio vale finche' la finestra resta aperta
    }
    set({ prefs: next });
  },
  setRule(kind, change) {
    const { prefs } = get();
    get().set({ rules: { ...prefs.rules, [kind]: { ...prefs.rules[kind], ...change } } });
  },
}));

if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === KEY) useLorenzoPrefs.setState({ prefs: readLorenzoPrefs(browserStorage()) });
  });
}

/** La frase della voce registrata per un tipo (`public/voice/`). */
export const KIND_VOICE: Record<AlertKind, SoundEvent> = {
  wanted: 'wanted',
  dxcc: 'new_dxcc',
  dxccBand: 'new_dxcc_band',
  zone: 'new_zone',
  itu: 'new_itu',
  grid: 'new_grid',
  px: 'new_px',
  pota: 'cq',
  sota: 'cq',
  call: 'new_call',
  callBand: 'new_call_band',
};

/** Il testo della notifica sul telefono (ntfy). */
export function phoneText(a: Pick<AlertItem, 'call' | 'country' | 'band' | 'mode' | 'snr' | 'freqHz'>, kindName: string): string {
  return `${kindName}: ${a.call}${a.country ? ` (${a.country})` : ''} ${a.band ?? ''} ${a.mode} ${(a.freqHz / 1000).toFixed(1)} kHz ${a.snr} dB`.replace(/\s+/g, ' ').trim();
}

// ---- apertura della finestra e risposta dalla finestra ----

/** Apre (o porta davanti) la finestra di Lorenzo: nel programma per Windows la crea il guscio, come le altre finestre a parte. */
export function openLorenzoWindow(): void {
  window.open(`${location.origin}/#/finestra/lorenzo`, 'aurora-lorenzo', 'width=1100,height=720');
}

/** Chiave dell'archivio con cui la finestra di Lorenzo chiede alla finestra principale di rispondere a una decodifica. */
export const LORENZO_REPLY_KEY = 'aurora.lorenzo.reply';

/** Dalla finestra di Lorenzo: la risposta la fa la finestra principale, con le stesse regole del doppio clic sull'elenco dei decode. */
export function requestReply(decodeId: number): void {
  try {
    browserStorage()?.setItem(LORENZO_REPLY_KEY, JSON.stringify({ id: decodeId, at: Date.now() }));
  } catch {
    // senza archivio non si parla con la finestra principale
  }
}

/** Nella finestra principale: esegue le risposte chieste da Lorenzo (solo richieste fresche). Restituisce la funzione per smettere. */
export function followReplyRequests(onReply: (id: number) => void): () => void {
  const onStorage = (e: StorageEvent) => {
    if (e.key !== LORENZO_REPLY_KEY || !e.newValue) return;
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
