import { beforeEach, describe, expect, it } from 'vitest';
import { defaultPrefs, formatDistance, readPrefs, savePrefs, usePrefs } from './prefs';

function memory(initial: Record<string, string> = {}) {
  const data = { ...initial };
  return { data, getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => { data[k] = v; } };
}
const broken = { getItem: () => { throw new Error('no'); }, setItem: () => { throw new Error('no'); } };

describe('display preferences', () => {
  beforeEach(() => localStorage.clear());

  it('start in kilometres with country, flag, distance and DT shown', () => {
    expect(defaultPrefs()).toEqual({ distanceUnit: 'km', showCountry: true, showFlag: true, showDistance: true, showDt: true, showAge: false, bandBottom: false, rxBottom: false, rxExclusive: false, doubleClickReply: true, singleClickReply: false, confirmUnseenCall: true, confirmListCall: false, escStop: true, clearOnChange: true, keepOnMove: false, decodeKeep: 200, log4omCount: 20, dxpedDays: 15, insertBlank: true, gapStyle: 'bold', gapSize: 'normal', gapColor: 'accent', showTx: true, showAzimuth: false, estimateFromCountry: false, showQmap: false, contestOrder: 'valore', contestOnlyCq: false, cmdTune: true, cmdLogQso: true, sstvSmooth: false, keepWindowsVolume: false, lorenzo: false, txDxQsl: false });
    expect(readPrefs(memory())).toEqual(defaultPrefs());
    expect(readPrefs(null)).toEqual(defaultPrefs());
  });

  it('period separator look: size and colour are remembered, wrong values are ignored', () => {
    const store = memory();
    savePrefs(store, { ...defaultPrefs(), gapSize: 'small', gapColor: 'yellow' });
    expect(readPrefs(store)).toMatchObject({ gapSize: 'small', gapColor: 'yellow' });
    expect(readPrefs(memory({ 'aurora-prefs': JSON.stringify({ gapSize: 'huge', gapColor: 'pink' }) }))).toMatchObject({ gapSize: 'normal', gapColor: 'accent' });
  });

  it('are remembered and sanitised', () => {
    const store = memory();
    savePrefs(store, { ...defaultPrefs(), distanceUnit: 'mi', showFlag: false });
    expect(readPrefs(store)).toEqual({ ...defaultPrefs(), distanceUnit: 'mi', showFlag: false });
    expect(readPrefs(memory({ 'aurora-prefs': '{"distanceUnit":"leghe","showCountry":"no","showDt":false}' }))).toEqual({ ...defaultPrefs(), showDt: false });
    expect(readPrefs(memory({ 'aurora-prefs': 'non json' }))).toEqual(defaultPrefs());
    expect(readPrefs(broken)).toEqual(defaultPrefs());
    expect(() => savePrefs(broken, defaultPrefs())).not.toThrow();
  });

  it('keep only the offered decode list sizes (#205)', () => {
    expect(readPrefs(memory({ 'aurora-prefs': '{"decodeKeep":1000}' })).decodeKeep).toBe(1000);
    expect(readPrefs(memory({ 'aurora-prefs': '{"decodeKeep":99999}' })).decodeKeep).toBe(200);
    expect(readPrefs(memory({ 'aurora-prefs': '{"decodeKeep":"500"}' })).decodeKeep).toBe(200);
  });

  it('the shared store updates and persists at once', () => {
    usePrefs.getState().set({ distanceUnit: 'mi' });
    expect(usePrefs.getState().prefs.distanceUnit).toBe('mi');
    expect(JSON.parse(localStorage.getItem('aurora-prefs') ?? '{}').distanceUnit).toBe('mi');
    usePrefs.getState().reset();
    expect(usePrefs.getState().prefs).toEqual(defaultPrefs());
  });
});

describe('formatDistance', () => {
  it('writes kilometres or miles', () => {
    expect(formatDistance(1000, 'km')).toBe('1000 km');
    expect(formatDistance(1000, 'mi')).toBe('621 mi');
    expect(formatDistance(0, 'km')).toBe('0 km');
  });
});

describe('log4omCount', () => {
  it('keeps a saved number inside 1-200 and falls back to 20', () => {
    const store = (v: unknown) => ({ getItem: () => JSON.stringify({ log4omCount: v }) });
    expect(readPrefs(store(35)).log4omCount).toBe(35);
    expect(readPrefs(store(9999)).log4omCount).toBe(200);
    expect(readPrefs(store(0)).log4omCount).toBe(1);
    expect(readPrefs(store('x')).log4omCount).toBe(20);
  });

  it('keeps «LoTW and confirmations in the Transmit window» (#187), off by default', () => {
    expect(defaultPrefs().txDxQsl).toBe(false);
    const store = memory();
    savePrefs(store, { ...defaultPrefs(), txDxQsl: true });
    expect(readPrefs(store).txDxQsl).toBe(true);
    expect(readPrefs(memory({ 'aurora-prefs': JSON.stringify({ txDxQsl: 'yes' }) })).txDxQsl).toBe(false);
  });
});
