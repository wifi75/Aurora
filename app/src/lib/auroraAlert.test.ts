import { describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { ALERT_KINDS, classify, collect, filterAlerts, freshArrivals, prune, readAlertPrefs, type AlertItem, type Context } from './auroraAlert';
import { EMPTY_WISHLIST } from './wishlist';

const dec = (id: number, text: string, tag: DecodedMessage['tag'] = null, extra: Partial<DecodedMessage> = {}): DecodedMessage => ({
  id,
  time_ms: id * 15_000,
  snr: -10,
  delta_time: 0.1,
  freq_hz: 1200,
  text,
  tag,
  country: 'Japan',
  ...extra,
});

const ctx = (over: Partial<Context> = {}): Context => ({ wishlist: EMPTY_WISHLIST, dialHz: 14_074_000, band: '20m', mode: 'FT8', myCall: 'IU3ABC', now: 1000, ...over });

describe('classify', () => {
  it('traduce le etichette del motore nei tipi di avviso', () => {
    expect(classify(dec(1, 'CQ JA1XYZ PM95', 'new_dxcc'), EMPTY_WISHLIST, '20m', null)).toEqual(['dxcc']);
    expect(classify(dec(1, 'CQ JA1XYZ PM95', 'new_zone_band'), EMPTY_WISHLIST, '20m', null)).toEqual(['zone']);
    expect(classify(dec(1, 'CQ JA1XYZ PM95', 'new_call_band'), EMPTY_WISHLIST, '20m', null)).toEqual(['callBand']);
    expect(classify(dec(1, 'CQ JA1XYZ PM95', 'cq'), EMPTY_WISHLIST, '20m', null)).toEqual([]);
  });
  it('aggiunge «desiderato» dalla lista, anche per locatore ricordato', () => {
    const list = { ...EMPTY_WISHLIST, enabled: true, grids: ['PM95'] };
    expect(classify(dec(1, 'IU3ABC JA1XYZ -10'), list, '20m', 'PM95')).toEqual(['wanted']);
    expect(classify(dec(1, 'IU3ABC JA1XYZ -10', 'new_dxcc'), list, '20m', 'PM95')).toEqual(['wanted', 'dxcc']);
    expect(classify(dec(1, 'IU3ABC JA1XYZ -10'), list, '20m', null)).toEqual([]);
  });
});

describe('collect', () => {
  it('una riga per stazione, con l\'ultima ricezione, e senza le proprie trasmissioni', () => {
    const grids = new Map<string, string>();
    const decodes = [dec(3, 'IU3ABC JA1XYZ R-05', null, { snr: -5 }), dec(2, 'CQ IU3ABC IO91'), dec(1, 'CQ JA1XYZ PM95', 'new_dxcc')];
    const items = collect(new Map(), decodes, grids, ctx());
    expect([...items.keys()]).toEqual(['JA1XYZ']);
    const a = items.get('JA1XYZ')!;
    expect(a.decodeId).toBe(3);
    expect(a.snr).toBe(-5);
    expect(a.grid).toBe('PM95');
    expect(a.kinds).toEqual(['dxcc']);
    expect(a.freqHz).toBe(14_075_200);
    expect(a.cq).toBe(false);
  });
  it('non cambia una stazione gia\' contata rileggendo le stesse decodifiche', () => {
    const grids = new Map<string, string>();
    const first = collect(new Map(), [dec(1, 'CQ JA1XYZ PM95', 'new_dxcc')], grids, ctx());
    const again = collect(first, [dec(1, 'CQ JA1XYZ PM95', 'new_dxcc')], grids, ctx({ band: '40m', now: 9999 }));
    expect(again.get('JA1XYZ')?.band).toBe('20m');
    expect(again.get('JA1XYZ')?.since).toBe(1000);
  });
  it('prune toglie chi non si riceve piu\'', () => {
    const items = collect(new Map(), [dec(1, 'CQ JA1XYZ PM95', 'new_dxcc')], new Map(), ctx());
    expect(prune(items, 15_000 + 60_000, 120_000).size).toBe(1);
    expect(prune(items, 15_000 + 600_000, 120_000).size).toBe(0);
  });
});

describe('filterAlerts', () => {
  const item = (call: string, top: AlertItem['top'], band: string, cq: boolean, timeMs: number): AlertItem => ({
    call, kinds: [top], top, country: 'Japan', grid: 'PM95', band, mode: 'FT8', freqHz: 0, snr: 0, timeMs, since: 0, decodeId: 1, text: '', cq, lotw: null,
  });
  const all = [item('A1A', 'grid', '20m', true, 3), item('B1B', 'dxcc', '40m', false, 1), item('C1C', 'grid', '20m', false, 5)];
  const f = { kinds: new Set(ALERT_KINDS), band: '', onlyCq: false, search: '' };
  it('ordina per importanza e poi per ora', () => {
    expect(filterAlerts(all, f).map((a) => a.call)).toEqual(['B1B', 'C1C', 'A1A']);
  });
  it('filtra per tipo, banda, CQ, ricerca e nascosti', () => {
    expect(filterAlerts(all, { ...f, kinds: new Set(['grid'] as const) }).map((a) => a.call)).toEqual(['C1C', 'A1A']);
    expect(filterAlerts(all, { ...f, band: '40m' }).map((a) => a.call)).toEqual(['B1B']);
    expect(filterAlerts(all, { ...f, onlyCq: true }).map((a) => a.call)).toEqual(['A1A']);
    expect(filterAlerts(all, { ...f, search: 'c1' }).map((a) => a.call)).toEqual(['C1C']);
    expect(filterAlerts(all, f, new Set(['B1B'])).map((a) => a.call)).toEqual(['C1C', 'A1A']);
  });
  it('freshArrivals segnala una stazione una volta sola', () => {
    const seen = new Set<string>();
    expect(freshArrivals(all, seen)).toHaveLength(3);
    expect(freshArrivals(all, seen)).toHaveLength(0);
  });
});

describe('readAlertPrefs', () => {
  it('di fabbrica niente suoni ne\' popup', () => {
    const p = readAlertPrefs(null);
    expect(p.sound).toEqual([]);
    expect(p.popup).toEqual([]);
    expect(p.kinds).toEqual(['wanted', 'dxcc', 'dxccBand', 'zone', 'itu', 'grid', 'px']);
  });
  it('scarta valori non validi', () => {
    const p = readAlertPrefs({ getItem: () => JSON.stringify({ sound: ['dxcc', 'boh'], soundId: '../x', keepMin: 9999 }) });
    expect(p.sound).toEqual(['dxcc']);
    expect(p.soundId).toBe('chime');
    expect(p.keepMin).toBe(120);
  });
});
