import { beforeEach, describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { applyActivityFilters, applyFilters, beaconFilters, callOf, isFilterHighlight, isRecentQso, lastQsoYear, recentDates, defaultFilters, readFilters, saveFilters, useFilters, type Filters } from './filters';

const d = (id: number, text: string, over: Partial<DecodedMessage> = {}): DecodedMessage => ({
  id, time_ms: id, snr: -10, delta_time: 0, freq_hz: 1500, text, tag: null, country: null, continent: null, ...over,
});

const sample = [
  d(1, 'CQ DX JA1XYZ PM95', { country: 'Japan', continent: 'AS' }),
  d(2, 'AA1AA BB2BB -10', { country: 'Italy', continent: 'EU' }),
  d(3, 'BB2BB AA1AA RR73', { country: 'Italy', continent: 'EU' }),
  d(4, 'CC3CC DD4DD 73', { country: 'Germany', continent: 'EU' }),
  d(5, '<...> EE5EE KK00', { country: 'Spain', continent: 'EU' }),
  d(6, 'TNX 73 GL', {}),
  d(7, 'CQ W1ABC FN42', { country: 'United States', continent: 'NA' }),
];
const ids = (list: DecodedMessage[]) => list.map((x) => x.id);
const f = (over: Partial<Filters>): Filters => ({ ...defaultFilters(), ...over });

function memory(initial: Record<string, string> = {}) {
  const data = { ...initial };
  return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => { data[k] = v; } };
}
const broken = { getItem: () => { throw new Error('no'); }, setItem: () => { throw new Error('no'); } };

describe('callOf', () => {
  it('reads the sender of a message', () => {
    expect(callOf('CQ DX JA1XYZ PM95')).toBe('JA1XYZ');
    expect(callOf('AA1AA BB2BB -10')).toBe('BB2BB');
    expect(callOf('<...> EE5EE KK00')).toBe('EE5EE');
    expect(callOf('TNX 73 GL')).toBeNull();
  });
});

describe('applyFilters', () => {
  it('lets everything through by default', () => {
    expect(ids(applyFilters(sample, defaultFilters(), 'EU'))).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('hides the chosen continents', () => {
    expect(ids(applyFilters(sample, f({ hideContinents: ['AS', 'NA'] }), 'EU'))).toEqual([2, 3, 4, 5, 6]);
  });

  it('hides the chosen countries, ignoring case', () => {
    expect(ids(applyFilters(sample, f({ hideCountries: ['japan', 'ITALY'] }), 'EU'))).toEqual([4, 5, 6, 7]);
  });

  it('hides the chosen callsigns, with a trailing * as a prefix', () => {
    // si nascondono i messaggi di chi trasmette: il 3 e' di AA1AA verso BB2BB e resta
    expect(ids(applyFilters(sample, f({ hideCalls: ['bb2bb'] }), 'EU'))).toEqual([1, 3, 4, 5, 6, 7]);
    expect(ids(applyFilters(sample, f({ hideCalls: ['JA*', 'W1*'] }), 'EU'))).toEqual([2, 3, 4, 5, 6]);
  });

  it('shows only CQ', () => {
    expect(ids(applyFilters(sample, f({ only: 'cq' }), 'EU'))).toEqual([1, 7]);
  });

  it('shows CQ, RRR, RR73 and 73, or only CQ, RR73 and 73', () => {
    expect(ids(applyFilters(sample, f({ only: 'cq_rr73' }), 'EU'))).toEqual([1, 3, 4, 7]);
    const rrr = [d(1, 'AA1AA BB2BB RRR'), d(2, 'AA1AA BB2BB -10')];
    expect(ids(applyFilters(rrr, f({ only: 'cq_rrr' }), 'EU'))).toEqual([1]);
    expect(ids(applyFilters(rrr, f({ only: 'cq_rr73' }), 'EU'))).toEqual([]);
  });

  it('hides non-standard messages', () => {
    expect(ids(applyFilters(sample, f({ hideNonStandard: true }), 'EU'))).toEqual([1, 2, 3, 4, 7]);
  });

  it('hides the messages of the own continent, only when it is known', () => {
    expect(ids(applyFilters(sample, f({ hideOwnContinent: true }), 'EU'))).toEqual([1, 6, 7]);
    expect(ids(applyFilters(sample, f({ hideOwnContinent: true }), null))).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('hides the CQ of stations already worked on the band but keeps the rest of their traffic', () => {
    const list = [
      d(1, 'CQ K1ABC FN42', { tag: 'worked_call' }),
      d(2, 'AA1AA K1ABC -10', { tag: 'worked_call' }),
      d(3, 'CQ W1XYZ FN31', { tag: 'new_dxcc' }),
      d(4, 'CQ DL1AB JO62', { tag: null }),
    ];
    expect(ids(applyFilters(list, f({ hideWorked: true }), 'EU'))).toEqual([2, 3, 4]);
    expect(ids(applyFilters(list, f({ hideWorked: false }), 'EU'))).toEqual([1, 2, 3, 4]);
  });

  it('combines the filters', () => {
    expect(ids(applyFilters(sample, f({ only: 'cq', hideContinents: ['NA'] }), 'EU'))).toEqual([1]);
  });

  it('shows only the listed calls and prefixes (WSJT-X Whitelist)', () => {
    expect(ids(applyFilters(sample, f({ showOnlyCalls: ['JA*', 'AA1AA'] }), null))).toEqual([1, 3]);
  });

  it('always shows listed calls even when another filter hides them (Always Pass)', () => {
    expect(ids(applyFilters(sample, f({ hideContinents: ['AS', 'NA'], alwaysShowCalls: ['W1*'] }), null))).toEqual([2, 3, 4, 5, 6, 7]);
    expect(ids(applyFilters(sample, f({ showOnlyCalls: ['JA*'], alwaysShowCalls: ['W1ABC'] }), null))).toEqual([1, 7]);
  });

  it('hides every message of worked stations with hideWorkedAll (Hide B4)', () => {
    const list = [d(1, 'CQ K1ABC FN42', { tag: 'worked_call' }), d(2, 'K2XX K1ABC -05', { tag: 'worked_call' }), d(3, 'CQ K3NEW FN20')];
    expect(ids(applyFilters(list, f({ hideWorked: true }), null))).toEqual([2, 3]);
    expect(ids(applyFilters(list, f({ hideWorked: true, hideWorkedAll: true }), null))).toEqual([3]);
  });

  it('le nuove opzioni sono spente di fabbrica e si ricordano', () => {
    const base = defaultFilters();
    expect([base.hideWorkedRecent, base.showLastQsoYear]).toEqual([false, false]);
    const mem = memory();
    saveFilters(mem, f({ hideWorkedRecent: true, showLastQsoYear: true }));
    const back = readFilters(mem);
    expect([back.hideWorkedRecent, back.showLastQsoYear]).toEqual([true, true]);
    expect(readFilters(memory({ 'aurora-filters': '{"hideWorkedRecent":"si"}' })).hideWorkedRecent).toBe(false);
  });

  it('oggi e ieri si contano in UTC e l anno si legge dalla data', () => {
    const now = new Date('2026-01-01T00:30:00Z');
    expect(recentDates(now)).toEqual(['2026-01-01', '2025-12-31']);
    expect(isRecentQso('2025-12-31', now)).toBe(true);
    expect(isRecentQso('2025-12-30', now)).toBe(false);
    expect(isRecentQso(null, now)).toBe(false);
    expect(lastQsoYear('2024-06-30')).toBe('2024');
    expect(lastQsoYear('boh')).toBeNull();
    expect(lastQsoYear(undefined)).toBeNull();
  });

  it('nasconde le stazioni collegate oggi o ieri: i CQ, o tutto con hideWorkedAll; gli altri restano', () => {
    const [today, yesterday] = recentDates();
    const list = [
      d(1, 'CQ K1ABC FN42', { last_qso: today }),
      d(2, 'K2XX K1ABC -05', { last_qso: yesterday }),
      d(3, 'CQ K3OLD FN20', { last_qso: '2019-05-01' }),
      d(4, 'CQ K4NEW FN20'),
    ];
    expect(ids(applyFilters(list, f({}), null))).toEqual([1, 2, 3, 4]);
    expect(ids(applyFilters(list, f({ hideWorkedRecent: true }), null))).toEqual([2, 3, 4]);
    expect(ids(applyFilters(list, f({ hideWorkedRecent: true, hideWorkedAll: true }), null))).toEqual([3, 4]);
    expect(ids(applyFilters(list, f({ hideWorkedRecent: true, bypass: true }), null))).toEqual([1, 2, 3, 4]);
  });

  it('bypass suspends every filter', () => {
    expect(ids(applyFilters(sample, f({ only: 'cq', hideCalls: ['JA*'], showOnlyCalls: ['ZZ*'], bypass: true }), null))).toEqual([1, 2, 3, 4, 5, 6, 7]);
  });

  it('highlights by call, prefix or country', () => {
    expect(sample.filter((x) => isFilterHighlight(x, f({ highlightCalls: ['JA*'] }))).map((x) => x.id)).toEqual([1]);
    expect(sample.filter((x) => isFilterHighlight(x, f({ highlightCountries: ['germany'] }))).map((x) => x.id)).toEqual([4]);
    expect(sample.filter((x) => isFilterHighlight(x, defaultFilters())).length).toBe(0);
  });
});

describe('remembered filters', () => {
  beforeEach(() => localStorage.clear());

  it('remembers the WSJT-X style lists and switches', () => {
    const store = memory();
    const saved = f({ showOnlyCalls: ['JA*'], alwaysShowCalls: ['K1ABC'], highlightCalls: ['VK*'], highlightCountries: ['Japan'], hideWorkedAll: true, bypass: true });
    saveFilters(store, saved);
    expect(readFilters(store)).toEqual(saved);
  });

  it('start empty', () => {
    expect(readFilters(memory())).toEqual(defaultFilters());
    expect(readFilters(null)).toEqual(defaultFilters());
  });

  it('are remembered and sanitised', () => {
    const store = memory();
    saveFilters(store, f({ hideContinents: ['AS'], hideCountries: ['Japan'], hideCalls: ['AA1AA'], only: 'cq', hideNonStandard: true }));
    expect(readFilters(store)).toEqual(f({ hideContinents: ['AS'], hideCountries: ['Japan'], hideCalls: ['AA1AA'], only: 'cq', hideNonStandard: true }));
    const raw = '{"hideContinents":["AS","XX",5],"hideCountries":[1,"Spain"],"hideCalls":"no","only":"boh","hideNonStandard":"si"}';
    expect(readFilters(memory({ 'aurora-filters': raw }))).toEqual(f({ hideContinents: ['AS'], hideCountries: ['Spain'] }));
    expect(readFilters(memory({ 'aurora-filters': 'non json' }))).toEqual(defaultFilters());
    expect(readFilters(broken)).toEqual(defaultFilters());
    expect(() => saveFilters(broken, defaultFilters())).not.toThrow();
  });

  it('the shared store updates and persists at once', () => {
    useFilters.getState().set({ only: 'cq' });
    expect(useFilters.getState().filters.only).toBe('cq');
    expect(JSON.parse(localStorage.getItem('aurora-filters') ?? '{}').only).toBe('cq');
    useFilters.getState().reset();
    expect(useFilters.getState().filters).toEqual(defaultFilters());
  });
});

describe('applyActivityFilters: nuove sulla banda', () => {
  const ctx = { band: '20m', isToMe: () => false, distance: () => null };
  const list = [
    d(1, 'CQ AA1AA FN42', { tag: 'new_grid' }),
    d(2, 'CQ BB2BB FN43', { tag: 'new_grid_band' }),
    d(3, 'CQ CC3CC FN44', { tag: null }),
  ];
  it('«nuova griglia sulla banda» mostra anche la griglia nuova in assoluto', () => {
    expect(ids(applyActivityFilters(list, f({ tags: ['new_grid_band'] }), ctx))).toEqual([1, 2]);
  });
  it('«nuova griglia» da sola non comprende quella solo nuova sulla banda', () => {
    expect(ids(applyActivityFilters(list, f({ tags: ['new_grid'] }), ctx))).toEqual([1]);
  });
});

describe('filtri nei modi beacon (issue #172)', () => {
  const wspr = [d(1, 'G0ABC IO91 37'), d(2, 'IU3ABC JN65 23', { snr: -25 })];
  const ctx = { band: '20m', isToMe: () => false, distance: () => null };
  it('i filtri pensati per i QSO nascondono ogni riga WSPR', () => {
    const fl = f({ only: 'cq', hideNonStandard: true, hasGrid: true, tags: ['cq'] });
    expect(applyActivityFilters(applyFilters(wspr, fl, null), fl, ctx)).toEqual([]);
  });
  it('con beaconFilters le righe WSPR restano, gli altri filtri valgono ancora', () => {
    const fl = beaconFilters(f({ only: 'cq', hideNonStandard: true, hasGrid: true, tags: ['new_dxcc'], showOnlyCalls: ['JA*'], minSnr: -20 }));
    expect(ids(applyActivityFilters(applyFilters(wspr, fl, null), fl, ctx))).toEqual([1]);
  });
});
