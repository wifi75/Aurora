import { create } from 'zustand';
import type { DecodedMessage, DecodeTag } from '../api/schemas';
import type { SoundEvent } from '../lib/soundAssign';
import { browserStorage } from '../lib/theme';
import { baseCall, senderOf, wishReason, type Wishlist } from '../lib/wishlist';

/**
 * Lorenzo: le stazioni che meritano attenzione, ricavate dalle decodifiche che il motore gia' etichetta (novita' di paese, zona,
 * griglia, prefisso, nominativo) e dalla lista dei desiderati. Qui solo la logica (classificazione, raccolta, filtri), senza grafica.
 */

/** I tipi di avviso, dal piu' importante. */
export const ALERT_KINDS = ['wanted', 'wanted2', 'wanted3', 'dxcc', 'dxccBand', 'state', 'stateBand', 'continent', 'zone', 'itu', 'grid', 'px', 'cqDirected', 'pota', 'sota', 'keyword', 'call', 'callBand'] as const;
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

/** Le liste e i dati di Lorenzo che servono a classificare (oltre alle etichette del motore). */
export interface Extra {
  /** Lista dei cercati n. 2 e n. 3 (la n. 1 e' la lista dei desiderati di Aurora). */
  wanted2: readonly string[];
  wanted3: readonly string[];
  /** Parole chiave cercate nel testo dei decode. */
  keywords: readonly string[];
  /** Il proprio continente (dal motore), per i CQ diretti. */
  myContinent: string | null;
  /** I continenti gia' collegati (dal log), o null se non si sa: senza, niente «nuovo continente». */
  workedContinents: ReadonlySet<string> | null;
}

export const NO_EXTRA: Extra = { wanted2: [], wanted3: [], keywords: [], myContinent: null, workedContinents: null };

const CONTINENTS = new Set(['EU', 'NA', 'SA', 'AS', 'AF', 'OC', 'AN']);

/** Un nominativo e' in una lista (anche con prefisso o suffisso: F/K1ABC, K1ABC/P). */
export function inList(list: readonly string[], call: string): boolean {
  const c = call.toUpperCase();
  const base = baseCall(c);
  return list.some((x) => {
    const y = x.trim().toUpperCase();
    return y !== '' && (y === c || y === base);
  });
}

/**
 * Un CQ diretto a me: «CQ DX» da un altro continente, «CQ EU» (o un altro continente) quando e' il mio. Gli altri CQ con una parola
 * («CQ POTA», «CQ JA», «CQ TEST») non contano qui.
 */
export function cqDirectedToMe(text: string, myContinent: string | null, theirContinent: string | null): boolean {
  const t = text.trim().toUpperCase().split(/\s+/);
  if (t[0] !== 'CQ' || t.length < 3 || !myContinent) return false;
  const w = t[1]!;
  if (w === 'DX') return !!theirContinent && theirContinent !== myContinent;
  return CONTINENTS.has(w) && w === myContinent.toUpperCase();
}

/** Una delle parole chiave nel testo (senza distinguere maiuscole). */
export function keywordIn(text: string, keywords: readonly string[]): boolean {
  const t = text.toUpperCase();
  return keywords.some((k) => k.trim() !== '' && t.includes(k.trim().toUpperCase()));
}

/** I tipi di avviso di una decodifica: l'etichetta del motore, le liste dei cercati, POTA/SOTA, CQ diretti, parole chiave, continente nuovo. */
export function classify(
  d: Pick<DecodedMessage, 'text' | 'tag' | 'country'> & { continent?: string | null; state_novelty?: DecodedMessage['state_novelty'] },
  wishlist: Wishlist,
  band: string | null,
  grid: string | null,
  extra: Extra = NO_EXTRA,
): AlertKind[] {
  const out: AlertKind[] = [];
  const sender = senderOf(d.text);
  if (!sender) return out;
  if (wishReason(wishlist, sender.call, grid ?? sender.grid, d.country ?? null, band)) out.push('wanted');
  if (inList(extra.wanted2, sender.call)) out.push('wanted2');
  if (inList(extra.wanted3, sender.call)) out.push('wanted3');
  const k = d.tag ? TAG_KIND[d.tag] : undefined;
  if (k) out.push(k);
  // stato USA / provincia canadese nuovi: li calcola il motore dal log (campo STATE) e dal nominativo
  if (d.state_novelty === 'new_state') out.push('state');
  if (d.state_novelty === 'new_state_band') out.push('stateBand');
  const cont = d.continent ?? null;
  if (cont && extra.workedContinents && !extra.workedContinents.has(cont)) out.push('continent');
  // attivazioni dai parchi e dalle cime: lo dice il CQ stesso («CQ POTA ...», «CQ SOTA ...»)
  if (/^CQ\s+POTA\s/i.test(d.text.trim())) out.push('pota');
  if (/^CQ\s+SOTA\s/i.test(d.text.trim())) out.push('sota');
  if (cqDirectedToMe(d.text, extra.myContinent, cont)) out.push('cqDirected');
  if (keywordIn(d.text, extra.keywords)) out.push('keyword');
  return out.sort((a, b) => ALERT_KINDS.indexOf(a) - ALERT_KINDS.indexOf(b));
}

/** I continenti gia' collegati, dai paesi della scheda DXCC del log (un paese con almeno un QSO). */
export function workedContinentsOf(countries: ReadonlyArray<{ continent: string; cells: Record<string, Record<string, unknown>> }>): Set<string> {
  const out = new Set<string>();
  for (const c of countries) if (c.continent && Object.values(c.cells).some((row) => Object.keys(row).length > 0)) out.add(c.continent.toUpperCase());
  return out;
}

/** Le bande della tabella lavorato/confermato, come in JTAlert (160 m - 2 m). */
export const TABLE_BANDS = ['160m', '80m', '60m', '40m', '30m', '20m', '17m', '15m', '12m', '10m', '6m', '4m', '2m'] as const;

export interface BandCell {
  worked: boolean;
  confirmed: boolean;
  modes: string[];
}

/** Lavorato/confermato per banda dei QSO del log scelti (per nominativo, paese o stato). */
export function bandTable(qsos: ReadonlyArray<{ band: string; mode: string; confirmed?: boolean }>): Record<string, BandCell> {
  const out: Record<string, BandCell> = {};
  for (const q of qsos) {
    const b = q.band.toLowerCase();
    const cell = (out[b] ??= { worked: false, confirmed: false, modes: [] });
    cell.worked = true;
    cell.confirmed ||= q.confirmed === true;
    if (q.mode && !cell.modes.includes(q.mode)) cell.modes.push(q.mode);
  }
  return out;
}

/** Voce e suoni sono ammessi in quest'ora UTC (24 caselle) e non si e' «fuori dalla stazione». */
export function soundAllowed(hours: readonly boolean[], away: boolean, date: Date): boolean {
  return !away && hours[date.getUTCHours()] !== false;
}

/** Le decodifiche di un pannello dell'elenco: tutte, locali (stesso continente), DX (altri continenti), da lavorare (DXCC e cercati). */
export type PanelKind = 'alerts' | 'all' | 'local' | 'dx' | 'todo';
export const PANEL_KINDS: readonly PanelKind[] = ['alerts', 'all', 'local', 'dx', 'todo'];

export function panelFilter(kind: PanelKind, a: Pick<AlertItem, 'kinds' | 'continent'>, myContinent: string | null): boolean {
  switch (kind) {
    case 'alerts':
      return a.kinds.length > 0;
    case 'all':
      return true;
    case 'local':
      return !!myContinent && a.continent === myContinent;
    case 'dx':
      return !!myContinent && !!a.continent && a.continent !== myContinent;
    case 'todo':
      return a.kinds.some((k) => k === 'dxcc' || k === 'dxccBand' || k === 'state' || k === 'stateBand' || k === 'wanted' || k === 'wanted2' || k === 'wanted3' || k === 'continent');
  }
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
  /** Stato USA o provincia canadese (codice ADIF), se il motore lo sa. */
  state: string | null;
  /** Scarto di tempo (DT, secondi) dell'ultima ricezione. */
  dt: number;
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
  /** Liste e dati di Lorenzo. */
  extra?: Extra;
  /** Nominativi ignorati: non danno mai avviso. */
  ignored?: readonly string[];
  /** Tiene anche le stazioni senza avviso (per i pannelli «tutte», «locali», «DX»). */
  keepAll?: boolean;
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
    if (ctx.ignored && inList(ctx.ignored, call)) continue;
    if (sender.grid) grids.set(call, sender.grid);
    const grid = grids.get(call) ?? null;
    const kinds = classify(d, ctx.wishlist, ctx.band, grid, ctx.extra);
    const old = next.get(call);
    if (kinds.length === 0 && !old && !ctx.keepAll) continue;
    // gia' contata (le decodifiche si rileggono a ogni aggiornamento) o piu' vecchia di quella in elenco
    if (old && (old.decodeId === d.id || old.timeMs > d.time_ms)) continue;
    const all = [...new Set([...(old?.kinds ?? []), ...kinds])].sort((a, b) => rank(a) - rank(b));
    next.set(call, {
      call,
      kinds: all,
      top: all[0] ?? 'call',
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
      state: d.state ?? old?.state ?? null,
      lastQso: d.last_qso ?? old?.lastQso ?? null,
      dt: d.delta_time,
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
    .filter((a) => a.kinds.length > 0 && a.kinds.some((k) => f.kinds.has(k)))
    .filter((a) => f.band === '' || a.band === f.band)
    .filter((a) => !f.onlyCq || a.cq)
    .filter((a) => q === '' || a.call.includes(q) || (a.country ?? '').toUpperCase().includes(q) || (a.grid ?? '').includes(q))
    .sort((a, b) => rank(a.top) - rank(b.top) || b.timeMs - a.timeMs);
}

/** Le stazioni comparse per la prima volta adesso (non in `seen`), per il suono e il popup; `seen` si aggiorna. */
export function freshArrivals(items: Iterable<AlertItem>, seen: Set<string>): AlertItem[] {
  const out: AlertItem[] = [];
  for (const a of items) {
    if (a.kinds.length === 0 || seen.has(a.call)) continue;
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
  /** Suono di questo tipo; vuoto = il suono generale di Lorenzo. */
  soundId: string;
}

export type View = 'earth' | 'radar' | 'board';
export const VIEWS: readonly View[] = ['earth', 'radar', 'board'];

export type CardSize = 'compact' | 'normal' | 'wide';
export const CARD_SIZES: readonly CardSize[] = ['compact', 'normal', 'wide'];
export type UiSize = 'small' | 'medium' | 'large';
export const UI_SIZES: readonly UiSize[] = ['small', 'medium', 'large'];
/** Il carattere di base (px) per ogni scala: tutto e' in rem, quindi si scala insieme; il testo piu' piccolo resta sopra gli 11 px circa. */
export const UI_SIZE_PX: Record<UiSize, number> = { small: 15, medium: 16.5, large: 18 };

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
  /** Nominativi ignorati (mai un avviso), liste dei cercati n. 2 e n. 3, parole chiave. */
  ignored: string[];
  wanted2: string[];
  wanted3: string[];
  keywords: string[];
  /** Colore scelto per un tipo (`#rrggbb`); senza, quello dei decode (Impostazioni > Colori). */
  colors: Partial<Record<AlertKind, string>>;
  /** Le 24 ore UTC in cui voce e suoni sono ammessi. */
  hours: boolean[];
  /** «Fuori dalla stazione»: voce e suoni tacciono (popup e telefono restano). */
  away: boolean;
  /** I pannelli dell'elenco, da sinistra (1-4). */
  panels: PanelKind[];
  /** Scarto DT oltre il quale la stazione si evidenzia (secondi). */
  dtMax: number;
  /** I tasti rapidi della finestra (un tasto ciascuno). */
  keys: Record<HotAction, string>;
  /** Testi liberi pronti dalla scheda (13 caratteri; `{call}` = il nominativo). */
  macros: string[];
  /** Le finestrelle degli avvisi («Popup») invece delle notifiche di sistema. */
  popupWindow: boolean;
  /** dimensione delle schede delle stazioni: compatta (tessera di una riga, di fabbrica), normale, ampia */
  cardSize: CardSize;
  /** lato dei pannelli che galleggiano sopra la vista */
  side: 'left' | 'right';
  /** scala di tutta la finestra (carattere di base): piccola di fabbrica */
  uiSize: UiSize;
  /** pannelli sovrapposti visibili (tasto H) */
  overlays: boolean;
  /** griglia ogni 30° sulla Terra */
  grid: boolean;
  /** con Lorenzo aperto, i suoni di Aurora per le stesse novita' tacciono (vedi mute.ts) */
  muteAurora: boolean;
  /** Notifiche sul telefono mandate dal programma anche a finestra chiusa (la finestra allora non le manda). */
  phoneEngine: boolean;
}

const KEY = 'aurora-lorenzo';

export function defaultRule(kind: AlertKind): KindRule {
  // «mai collegato» e' quasi ogni stazione con un log giovane: nascosto di fabbrica
  return { show: kind !== 'call' && kind !== 'callBand' && kind !== 'keyword', sound: false, voice: false, popup: false, phone: false, onlyCq: false, only73: false, minSnr: -30, soundId: '' };
}

export function defaultLorenzoPrefs(): LorenzoPrefs {
  const rules = Object.fromEntries(ALERT_KINDS.map((k) => [k, defaultRule(k)])) as Record<AlertKind, KindRule>;
  return { rules, soundId: 'chime', sayCountry: false, anim: true, view: 'earth', keepMin: 15, lookup: true, ignored: [], wanted2: [], wanted3: [], keywords: [], colors: {}, hours: Array.from({ length: 24 }, () => true), away: false, panels: ['alerts'], phoneEngine: false, dtMax: 1, keys: { ...DEFAULT_KEYS }, macros: ['TNX QSL 73', '{call} 73'], popupWindow: true, cardSize: 'compact', side: 'right', uiSize: 'small', overlays: true, grid: true, muteAurora: true };
}

/** Id dei suoni del banco (lettere minuscole, cifre e trattino); vuoto = predefinito. */
const SOUND_ID_RE = /^[a-z0-9-]{0,24}$/;

/** Il suono da suonare per un tipo: quello scelto per il tipo o, se vuoto, quello generale. */
export function kindSound(prefs: Pick<LorenzoPrefs, 'rules' | 'soundId'>, kind: AlertKind): string {
  return prefs.rules[kind].soundId || prefs.soundId;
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
      if (typeof r.soundId === 'string' && SOUND_ID_RE.test(r.soundId)) p.rules[k].soundId = r.soundId;
    }
    if (typeof o.soundId === 'string' && o.soundId !== '' && SOUND_ID_RE.test(o.soundId)) p.soundId = o.soundId;
    for (const b of ['sayCountry', 'anim', 'lookup'] as const) if (typeof o[b] === 'boolean') p[b] = o[b];
    if (typeof o.view === 'string' && (VIEWS as readonly string[]).includes(o.view)) p.view = o.view as View;
    if (typeof o.keepMin === 'number' && Number.isFinite(o.keepMin)) p.keepMin = Math.min(120, Math.max(1, Math.round(o.keepMin)));
    for (const b of ['ignored', 'wanted2', 'wanted3', 'keywords'] as const) {
      const v = o[b];
      if (Array.isArray(v)) p[b] = v.filter((x): x is string => typeof x === 'string' && x.trim() !== '' && x.length <= 40).map((x) => x.trim().toUpperCase()).slice(0, 500);
    }
    if (o.colors && typeof o.colors === 'object') {
      for (const [k, v] of Object.entries(o.colors as Record<string, unknown>)) {
        if ((ALERT_KINDS as readonly string[]).includes(k) && typeof v === 'string' && /^#[0-9a-f]{6}$/i.test(v)) p.colors[k as AlertKind] = v;
      }
    }
    if (Array.isArray(o.hours) && o.hours.length === 24 && o.hours.every((h) => typeof h === 'boolean')) p.hours = o.hours as boolean[];
    if (typeof o.away === 'boolean') p.away = o.away;
    if (typeof o.phoneEngine === 'boolean') p.phoneEngine = o.phoneEngine;
    if (typeof o.popupWindow === 'boolean') p.popupWindow = o.popupWindow;
    if (o.uiSize === 'small' || o.uiSize === 'medium' || o.uiSize === 'large') p.uiSize = o.uiSize;
    if (o.side === 'left' || o.side === 'right') p.side = o.side;
    if (typeof o.overlays === 'boolean') p.overlays = o.overlays;
    if (typeof o.grid === 'boolean') p.grid = o.grid;
    if (typeof o.muteAurora === 'boolean') p.muteAurora = o.muteAurora;
    if (o.cardSize === 'compact' || o.cardSize === 'normal' || o.cardSize === 'wide') p.cardSize = o.cardSize;
    if (typeof o.dtMax === 'number' && Number.isFinite(o.dtMax)) p.dtMax = Math.min(5, Math.max(0.1, Math.round(o.dtMax * 10) / 10));
    if (o.keys && typeof o.keys === 'object') {
      for (const a of HOT_ACTIONS) {
        const v = (o.keys as Record<string, unknown>)[a];
        if (typeof v === 'string' && v.length >= 1 && v.length <= 12) p.keys[a] = v;
      }
    }
    if (Array.isArray(o.macros)) p.macros = o.macros.filter((x): x is string => typeof x === 'string' && x.trim() !== '' && x.length <= 20).map((x) => x.toUpperCase()).slice(0, 6);
    if (Array.isArray(o.panels)) {
      const panels = o.panels.filter((x): x is PanelKind => (PANEL_KINDS as readonly string[]).includes(x as string)).slice(0, 4);
      if (panels.length > 0) p.panels = panels;
    }
  } catch {
    return defaultLorenzoPrefs();
  }
  return p;
}

/** Un elenco scritto a mano (spazi, virgole, a capo) in voci pulite, maiuscole, senza doppioni, al massimo 500. */
export function parseList(text: string): string[] {
  const out: string[] = [];
  for (const w of text.split(/[\s,;]+/)) {
    const v = w.trim().toUpperCase();
    if (v && v.length <= 40 && !out.includes(v)) out.push(v);
  }
  return out.slice(0, 500);
}

/** Le azioni dei tasti rapidi sulla stazione scelta (cambio vista: su tutta la finestra). */
export type HotAction = 'reply' | 'ignore' | 'wanted' | 'hide' | 'view';
export const HOT_ACTIONS: readonly HotAction[] = ['reply', 'ignore', 'wanted', 'hide', 'view'];
export const DEFAULT_KEYS: Record<HotAction, string> = { reply: 'Enter', ignore: 'i', wanted: 'w', hide: 'Delete', view: 'v' };

/** L'azione di un tasto premuto (senza Ctrl/Alt/Meta, che restano al sistema). */
export function keyAction(e: Pick<KeyboardEvent, 'key' | 'ctrlKey' | 'altKey' | 'metaKey'>, keys: Record<HotAction, string>): HotAction | null {
  if (e.ctrlKey || e.altKey || e.metaKey) return null;
  return HOT_ACTIONS.find((a) => keys[a].toLowerCase() === e.key.toLowerCase()) ?? null;
}

/** Lo scarto DT e' fuori tolleranza. */
export function dtOut(dt: number, max: number): boolean {
  return Number.isFinite(dt) && Math.abs(dt) > max;
}

/** Il testo libero che il motore accetta: 13 caratteri, lettere, cifre, spazio e `+-./?` (vedi `POST /commands/free-text`). */
export function validFreeText(text: string): boolean {
  return text.length > 0 && text.length <= 13 && /^[A-Z0-9 +\-./?]+$/.test(text);
}

/** Una macro con il nominativo al posto di `{call}`, in maiuscolo e senza spazi doppi. */
export function expandMacro(macro: string, call: string): string {
  return macro.replace(/\{call\}/gi, call).toUpperCase().replace(/\s+/g, ' ').trim();
}

export interface BandActivity {
  band: string;
  /** Stazioni diverse ricevute dai decode dell'ultima ora. */
  decoded: number;
  /** Stazioni diverse spottate dal cluster nell'ultima mezz'ora. */
  spotted: number;
}

/** Stazioni attive per banda: dai decode dell'ultima ora (archivio storico) e dagli spot recenti del cluster, solo bande della tabella. */
export function bandActivity(
  rows: ReadonlyArray<{ ts_ms: number; band: string | null; call: string | null }>,
  spots: ReadonlyArray<{ received_ms: number; band: string | null; dx_call: string }>,
  nowMs: number,
): BandActivity[] {
  const dec = new Map<string, Set<string>>();
  const spt = new Map<string, Set<string>>();
  for (const r of rows) {
    const b = r.band?.toLowerCase();
    if (!b || !r.call || nowMs - r.ts_ms > 3_600_000) continue;
    (dec.get(b) ?? dec.set(b, new Set()).get(b))?.add(r.call.toUpperCase());
  }
  for (const s of spots) {
    const b = s.band?.toLowerCase();
    if (!b || nowMs - s.received_ms > 1_800_000) continue;
    (spt.get(b) ?? spt.set(b, new Set()).get(b))?.add(s.dx_call.toUpperCase());
  }
  return TABLE_BANDS.map((band) => ({ band, decoded: dec.get(band)?.size ?? 0, spotted: spt.get(band)?.size ?? 0 }));
}

/** Le bande piu' attive (decode + spot), dalla piu' attiva, senza quelle vuote. */
export function busiestBands(activity: readonly BandActivity[], n = 3): BandActivity[] {
  return [...activity].filter((a) => a.decoded + a.spotted > 0).sort((a, b) => b.decoded + b.spotted - (a.decoded + a.spotted)).slice(0, n);
}

/** La finestrella degli avvisi: gli ultimi arrivi, scritti nell'archivio del browser (la finestrella lo ascolta). */
/** Il nome completo, uguale in tutte le lingue (come «Aurora — Multimode Ham Radio Station»). */
export const LORENZO_FULL_NAME = 'Lorenzo — Ham Radio Alert';
export const LORENZO_POPUP_KEY = 'aurora.lorenzo.popup';
export interface PopupAlert {
  call: string;
  kind: AlertKind;
  country: string | null;
  snr: number;
  band: string | null;
  at: number;
  decodeId: number;
}

/** Aggiunge gli arrivi in cima, senza doppioni dello stesso nominativo, al massimo `max`. */
export function pushPopup(list: readonly PopupAlert[], add: readonly PopupAlert[], max = 8): PopupAlert[] {
  const out = [...add];
  for (const a of list) if (!out.some((x) => x.call === a.call)) out.push(a);
  return out.slice(0, max);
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
  wanted2: 'wanted',
  wanted3: 'wanted',
  dxcc: 'new_dxcc',
  dxccBand: 'new_dxcc_band',
  // nessuna frase registrata per lo stato: la voce dice il nominativo dopo il suono generico
  state: 'first_message',
  stateBand: 'first_message',
  zone: 'new_zone',
  itu: 'new_itu',
  grid: 'new_grid',
  px: 'new_px',
  continent: 'new_dxcc',
  cqDirected: 'cq',
  keyword: 'first_message',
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
  // piccola di partenza (la vista e' a tutta finestra, i pannelli galleggiano): il programma Windows la apre della misura chiesta
  window.open(`${location.origin}/?w=760&h=520#/finestra/lorenzo`, 'aurora-lorenzo', 'width=760,height=520');
}

/** Chiave dell'archivio con cui la finestra di Lorenzo chiede alla finestra principale di rispondere a una decodifica. */
/** Chiude la finestra di Lorenzo o la finestrella: nel programma per Windows (finestre senza cornice) serve l'indirizzo speciale. */
export function closeLorenzoWindow(): void {
  window.close();
  location.href = `${location.origin}/__chiudi-finestra`;
}

/** Apre (o porta davanti) la finestrella degli avvisi: nel programma Windows sta sempre davanti alle altre. */
export function openLorenzoPopup(): void {
  window.open(`${location.origin}/?w=380&h=320#/finestra/lorenzopop`, 'aurora-lorenzopop', 'width=380,height=300');
}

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
