import { describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { EMPTY_WISHLIST } from '../lib/wishlist';
import {
  NO_EXTRA,
  bandTable,
  classify,
  collect,
  cqDirectedToMe,
  defaultLorenzoPrefs,
  filterAlerts,
  freshArrivals,
  inList,
  keywordIn,
  panelFilter,
  parseList,
  readLorenzoPrefs,
  soundAllowed,
  workedContinentsOf,
  type Context,
} from './model';

const dec = (id: number, text: string, extra: Partial<DecodedMessage> = {}): DecodedMessage => ({
  id,
  time_ms: id * 15_000,
  snr: -10,
  delta_time: 0.1,
  freq_hz: 1200,
  text,
  tag: null,
  country: 'Japan',
  ...extra,
});
const ctx = (over: Partial<Context> = {}): Context => ({ wishlist: EMPTY_WISHLIST, dialHz: 14_074_000, band: '20m', mode: 'FT8', myCall: 'IU3ABC', now: 1000, ...over });

describe('liste e parole chiave', () => {
  it('inList riconosce il nominativo anche con prefisso o suffisso', () => {
    expect(inList(['JA1XYZ'], 'JA1XYZ/P')).toBe(true);
    expect(inList(['ja1xyz'], 'JA1XYZ')).toBe(true);
    expect(inList(['JA1XY'], 'JA1XYZ')).toBe(false);
    expect(inList([''], 'JA1XYZ')).toBe(false);
  });
  it('parseList pulisce, mette in maiuscolo e toglie i doppioni', () => {
    expect(parseList(' ja1xyz, K1ABC;\nja1xyz  ')).toEqual(['JA1XYZ', 'K1ABC']);
    expect(parseList('')).toEqual([]);
  });
  it('keywordIn cerca senza distinguere maiuscole', () => {
    expect(keywordIn('CQ DXPED VP8ABC GD18', ['dxped'])).toBe(true);
    expect(keywordIn('CQ JA1XYZ PM95', ['IOTA', ' '])).toBe(false);
  });
});

describe('CQ diretto', () => {
  it('CQ DX conta solo da un altro continente', () => {
    expect(cqDirectedToMe('CQ DX JA1XYZ PM95', 'EU', 'AS')).toBe(true);
    expect(cqDirectedToMe('CQ DX DL1ABC JO62', 'EU', 'EU')).toBe(false);
  });
  it('CQ con il mio continente conta, gli altri no', () => {
    expect(cqDirectedToMe('CQ EU JA1XYZ PM95', 'EU', 'AS')).toBe(true);
    expect(cqDirectedToMe('CQ NA JA1XYZ PM95', 'EU', 'AS')).toBe(false);
    expect(cqDirectedToMe('CQ JA1XYZ PM95', 'EU', 'AS')).toBe(false);
    expect(cqDirectedToMe('CQ POTA K1ABC FN42', 'EU', 'NA')).toBe(false);
    expect(cqDirectedToMe('CQ EU JA1XYZ PM95', null, 'AS')).toBe(false);
  });
});

describe('classify con i dati di Lorenzo', () => {
  const extra = { ...NO_EXTRA, wanted2: ['JA1XYZ'], wanted3: ['K1ABC'], keywords: ['DXPED'], myContinent: 'EU', workedContinents: new Set(['EU', 'NA']) };
  it('aggiunge desiderati 2 e 3, continente nuovo, CQ diretto e parola chiave', () => {
    expect(classify({ ...dec(1, 'CQ DX JA1XYZ PM95'), continent: 'AS' }, EMPTY_WISHLIST, '20m', null, extra)).toEqual(['wanted2', 'continent', 'cqDirected']);
    expect(classify({ ...dec(1, 'CQ DXPED K1ABC FN42'), continent: 'NA' }, EMPTY_WISHLIST, '20m', null, extra)).toEqual(['wanted3', 'keyword']);
  });
  it('senza i continenti collegati non inventa il nuovo continente', () => {
    expect(classify({ ...dec(1, 'CQ JA1ABC PM95'), continent: 'AS' }, EMPTY_WISHLIST, '20m', null, { ...extra, workedContinents: null })).toEqual([]);
  });
  it('workedContinentsOf prende solo i paesi con QSO', () => {
    const s = workedContinentsOf([
      { continent: 'EU', cells: { '20m': { FT8: 'W' } } },
      { continent: 'AS', cells: { '20m': {} } },
      { continent: 'na', cells: { '40m': { CW: 'C' } } },
    ]);
    expect([...s].sort()).toEqual(['EU', 'NA']);
  });
});

describe('collect con ignorati e pannelli', () => {
  it('gli ignorati non entrano mai', () => {
    const m = collect(new Map(), [dec(1, 'CQ JA1XYZ PM95', { tag: 'new_dxcc' })], new Map(), ctx({ ignored: ['JA1XYZ'] }));
    expect(m.size).toBe(0);
  });
  it('keepAll tiene anche chi non ha avvisi, ma non li segnala', () => {
    const m = collect(new Map(), [dec(1, 'CQ JA1XYZ PM95')], new Map(), ctx({ keepAll: true }));
    expect(m.get('JA1XYZ')?.kinds).toEqual([]);
    expect(filterAlerts(m.values(), { kinds: new Set(['dxcc']), band: '', onlyCq: false, search: '' })).toEqual([]);
    expect(freshArrivals(m.values(), new Set())).toEqual([]);
    expect(collect(new Map(), [dec(1, 'CQ JA1XYZ PM95')], new Map(), ctx()).size).toBe(0);
  });
  it('panelFilter divide locali, DX e da lavorare', () => {
    expect(panelFilter('local', { kinds: [], continent: 'EU' }, 'EU')).toBe(true);
    expect(panelFilter('dx', { kinds: [], continent: 'EU' }, 'EU')).toBe(false);
    expect(panelFilter('dx', { kinds: [], continent: 'AS' }, 'EU')).toBe(true);
    expect(panelFilter('dx', { kinds: [], continent: 'AS' }, null)).toBe(false);
    expect(panelFilter('todo', { kinds: ['grid'], continent: 'AS' }, 'EU')).toBe(false);
    expect(panelFilter('todo', { kinds: ['wanted3'], continent: 'AS' }, 'EU')).toBe(true);
    expect(panelFilter('all', { kinds: [], continent: null }, 'EU')).toBe(true);
    expect(panelFilter('alerts', { kinds: [], continent: null }, 'EU')).toBe(false);
  });
});

describe('tabella per banda', () => {
  it('lavorato e confermato per banda, con i modi', () => {
    const t = bandTable([
      { band: '20M', mode: 'FT8' },
      { band: '20m', mode: 'CW', confirmed: true },
      { band: '40m', mode: 'FT8', confirmed: false },
    ]);
    expect(t['20m']).toEqual({ worked: true, confirmed: true, modes: ['FT8', 'CW'] });
    expect(t['40m']?.confirmed).toBe(false);
    expect(t['80m']).toBeUndefined();
  });
});

describe('fascia oraria e fuori dalla stazione', () => {
  const hours = Array.from({ length: 24 }, (_, h) => h >= 7 && h < 22);
  it('voce e suoni solo nelle ore accese (UTC)', () => {
    expect(soundAllowed(hours, false, new Date(Date.UTC(2026, 0, 1, 7, 0)))).toBe(true);
    expect(soundAllowed(hours, false, new Date(Date.UTC(2026, 0, 1, 21, 59)))).toBe(true);
    expect(soundAllowed(hours, false, new Date(Date.UTC(2026, 0, 1, 22, 0)))).toBe(false);
    expect(soundAllowed(hours, false, new Date(Date.UTC(2026, 0, 1, 3, 30)))).toBe(false);
  });
  it('fuori dalla stazione zittisce sempre', () => {
    expect(soundAllowed(defaultLorenzoPrefs().hours, true, new Date(Date.UTC(2026, 0, 1, 12)))).toBe(false);
    expect(soundAllowed(defaultLorenzoPrefs().hours, false, new Date(Date.UTC(2026, 0, 1, 12)))).toBe(true);
  });
});

describe('preferenze della fase 2', () => {
  const store = (o: unknown) => ({ getItem: () => JSON.stringify(o) });
  it('legge liste, colori, ore, fuori stazione e pannelli', () => {
    const hours = Array.from({ length: 24 }, (_, i) => i % 2 === 0);
    const p = readLorenzoPrefs(store({ ignored: [' k1abc '], wanted2: ['ja1xyz'], keywords: ['iota'], colors: { dxcc: '#ff0000' }, hours, away: true, panels: ['all', 'dx'] }));
    expect(p.ignored).toEqual(['K1ABC']);
    expect(p.wanted2).toEqual(['JA1XYZ']);
    expect(p.keywords).toEqual(['IOTA']);
    expect(p.colors).toEqual({ dxcc: '#ff0000' });
    expect(p.hours).toEqual(hours);
    expect(p.away).toBe(true);
    expect(p.panels).toEqual(['all', 'dx']);
  });
  it('scarta colori, ore e pannelli non validi', () => {
    const p = readLorenzoPrefs(store({ colors: { dxcc: 'red', foo: '#000000' }, hours: [true], panels: ['nope'], ignored: [3, ''] }));
    expect(p.colors).toEqual({});
    expect(p.hours.every(Boolean)).toBe(true);
    expect(p.panels).toEqual(['alerts']);
    expect(p.ignored).toEqual([]);
  });
});

describe('stati USA e province canadesi (fase 3)', () => {
  it('la novita’ dello stato dal motore diventa un tipo di avviso', () => {
    expect(classify({ ...dec(1, 'CQ VE3XX FN03'), state_novelty: 'new_state' }, EMPTY_WISHLIST, '20m', null)).toEqual(['state']);
    expect(classify({ ...dec(1, 'CQ K1ABC FN42'), state_novelty: 'new_state_band' }, EMPTY_WISHLIST, '20m', null)).toEqual(['stateBand']);
    expect(classify({ ...dec(1, 'CQ K1ABC FN42'), state_novelty: null }, EMPTY_WISHLIST, '20m', null)).toEqual([]);
  });
  it('lo stato resta sulla stazione anche quando un messaggio dopo non lo porta', () => {
    const first = collect(new Map(), [dec(1, 'CQ VE3XX FN03', { state: 'ON', state_novelty: 'new_state' })], new Map(), ctx());
    expect(first.get('VE3XX')?.state).toBe('ON');
    const next = collect(first, [dec(2, 'IU3ABC VE3XX -05')], new Map(), ctx());
    expect(next.get('VE3XX')?.state).toBe('ON');
    expect(panelFilter('todo', { kinds: ['stateBand'], continent: 'NA' }, 'EU')).toBe(true);
  });
  it('telefono dal programma: spento di fabbrica, letto dalle preferenze', () => {
    expect(defaultLorenzoPrefs().phoneEngine).toBe(false);
    expect(readLorenzoPrefs({ getItem: () => JSON.stringify({ phoneEngine: true }) }).phoneEngine).toBe(true);
    expect(readLorenzoPrefs({ getItem: () => JSON.stringify({ phoneEngine: 'si' }) }).phoneEngine).toBe(false);
  });
});
