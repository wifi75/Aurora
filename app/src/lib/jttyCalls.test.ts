import { describe, expect, it } from 'vitest';
import { byPriority, chatPrefix, isJttyCall, labelCallOf, labelCentreHz, placeLabels, updateLabels } from './jttyCalls';

describe('JTTY: nominativi e etichette', () => {
  it('riconosce i nominativi e scarta locatori, rapporti e potenze', () => {
    for (const c of ['IU3ABC', 'K1ABC', 'DL/IU3ABC', 'W1AW']) expect(isJttyCall(c)).toBe(true);
    for (const c of ['IO91', 'JN45', '599', '100W', '+12', 'CQ', 'ABCDEF', 'AB']) expect(isJttyCall(c)).toBe(false);
  });
  it('le due forme che danno etichetta', () => {
    expect(labelCallOf('CQ IU3ABC JN45', false)).toBe('IU3ABC');
    expect(labelCallOf('CQ DX IU3ABC', true)).toBe('IU3ABC');
    expect(labelCallOf('CQ IU3ABC', false)).toBeNull();
    expect(labelCallOf('IU3ABC: ciao a tutti', false)).toBe('IU3ABC');
    expect(labelCallOf('IU3ABC DE K1ABC', true)).toBeNull();
  });
  it('priorita e una sola etichetta per nominativo', () => {
    let l = updateLabels([], 'CQ K1ABC FN42', true, 1500, 0, 'IU3ABC', false);
    l = updateLabels(l, 'K2XYZ: IU3ABC ciao', true, 1800, 5, 'IU3ABC', false);
    l = updateLabels(l, 'CQ K1ABC FN42 K', true, 1510, 10, 'IU3ABC', false);
    expect(l).toHaveLength(2);
    expect(l.find((x) => x.call === 'K1ABC')?.freqHz).toBe(1510);
    expect(byPriority(l)[0]?.call).toBe('K2XYZ');
    expect(updateLabels(l, '', true, 0, 80, 'IU3ABC', false)).toHaveLength(0);
  });
  it('il centro e la collocazione in due righe', () => {
    expect(labelCentreHz(1000)).toBeCloseTo(1046.875);
    const mk = (f: number) => ({ call: 'A1B', kind: 'cq' as const, freqHz: f, atS: 0 });
    expect(placeLabels([mk(1000), mk(1010), mk(1020)], () => 100, 4)).toEqual([0, 1, null]);
  });
  it('prefisso MyCall una volta per giro', () => {
    expect(chatPrefix('ciao', 'iu3abc', true)).toEqual({ text: 'IU3ABC: ciao', used: true });
    expect(chatPrefix('IU3ABC: ciao', 'IU3ABC', true).text).toBe('IU3ABC: ciao');
    expect(chatPrefix('CQ CQ DE IU3ABC IU3ABC K', 'IU3ABC', true)).toEqual({ text: 'CQ CQ DE IU3ABC IU3ABC K', used: true });
    expect(chatPrefix('ciao', 'IU3ABC', false)).toEqual({ text: 'ciao', used: false });
  });
});
