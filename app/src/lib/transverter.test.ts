import { describe, expect, it } from 'vitest';
import { mhz, newTransverterBand, toIf, toOperating, transverterIssue, transverterPreview, type TransverterBand } from './transverter';

const x3cm = (inverted: boolean, lo_hz: number): TransverterBand => ({ band: '3cm', if_band: '2m', lo_hz, inverted });

describe('transverter', () => {
  it('converte nei due sensi con il segno +', () => {
    const b = x3cm(false, 10_224_000_000);
    expect(toIf(b, 10_368_100_000)).toBe(144_100_000);
    expect(toOperating(b, 144_100_000)).toBe(10_368_100_000);
  });

  it('converte nei due sensi con il segno - (inversione)', () => {
    const b = x3cm(true, 10_512_200_000);
    expect(toIf(b, 10_368_100_000)).toBe(144_100_000);
    expect(toOperating(b, 144_100_000)).toBe(10_368_100_000);
    expect(toIf(b, 10_368_000_000)).toBe(144_200_000);
  });

  it('frequenze negative o nulle non si convertono', () => {
    expect(toIf(x3cm(false, 10_400_000_000), 10_368_100_000)).toBeNull();
    expect(toOperating(x3cm(true, 100), 144_100_000)).toBeNull();
    expect(toOperating(x3cm(true, 144_100_000), 144_100_000)).toBeNull();
  });

  it('anteprima con la IF d esempio e controllo della banda', () => {
    expect(transverterPreview(x3cm(false, 10_224_000_000))).toEqual({ ifHz: 144_100_000, operatingHz: 10_368_100_000, inBand: true });
    expect(transverterPreview(x3cm(false, 1_000_000))?.inBand).toBe(false);
    expect(transverterPreview(x3cm(false, 0))).toBeNull();
    expect(mhz(10_368_100_000)).toBe('10 368,100');
    expect(mhz(144_100_000)).toBe('144,100');
  });

  it('controlli come il core', () => {
    expect(transverterIssue(undefined)).toBeNull();
    expect(transverterIssue({ enabled: false, bands: [] })).toBeNull();
    expect(transverterIssue({ enabled: true, bands: [x3cm(false, 10_224_000_000)] })).toBeNull();
    expect(transverterIssue({ enabled: true, bands: [x3cm(false, 0)] })).toBe('bad_transverter');
    expect(transverterIssue({ enabled: true, bands: [x3cm(false, 1), x3cm(false, 2)] })).toBe('bad_transverter');
    expect(transverterIssue({ enabled: true, bands: [{ ...x3cm(false, 1), if_band: '3cm' }] })).toBe('bad_transverter');
  });

  it('riga nuova: banda non ancora usata', () => {
    expect(newTransverterBand([]).band).toBe('3cm');
    expect(newTransverterBand(['3cm']).band).toBe('23cm');
  });
});
