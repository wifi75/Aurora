import { describe, expect, it } from 'vitest';
import { bandLabel, heatColor, rangeOf, readRfSpectrumOn, saveRfSpectrumOn } from './rfSpectrum';

function memory(): Pick<Storage, 'getItem' | 'setItem' | 'removeItem'> {
  const m = new Map<string, string>();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v), removeItem: (k) => void m.delete(k) };
}

describe('rf spectrum (#191)', () => {
  it('is off by default and remembers the choice', () => {
    const store = memory();
    expect(readRfSpectrumOn(store)).toBe(false);
    saveRfSpectrumOn(true, store);
    expect(readRfSpectrumOn(store)).toBe(true);
    saveRfSpectrumOn(false, store);
    expect(readRfSpectrumOn(store)).toBe(false);
    expect(readRfSpectrumOn(null)).toBe(false);
  });

  it('labels the band with the centre and half the width', () => {
    expect(bandLabel(145_800_000, 2_400_000)).toMatch(/145[.,]800 MHz ± 1[.,]2 MHz/);
    expect(bandLabel(435_000_000, 1_000_000)).toMatch(/± 500 kHz/);
  });

  it('colours run from dark blue to light yellow and never leave the 0-255 range', () => {
    const [r0, g0, b0] = heatColor(0);
    const [r1, g1, b1] = heatColor(1);
    expect(b0).toBeLessThan(100);
    expect(r1 + g1).toBeGreaterThan(r0 + g0 + 300);
    for (const v of [-5, 0.3, 0.5, 0.9, 7, Number.NaN]) {
      for (const c of heatColor(v)) expect(c >= 0 && c <= 255).toBe(true);
    }
    expect(b1).toBeLessThan(255);
  });

  it('keeps at least 20 dB between floor and peak', () => {
    expect(rangeOf([])).toEqual({ lo: -100, hi: -60 });
    const flat = rangeOf([-90, -90, -90, -90]);
    expect(flat.hi - flat.lo).toBeGreaterThanOrEqual(20);
    const peak = rangeOf([-95, -94, -96, -40, -95, -93, -95, -94, -96, -95]);
    expect(peak.hi).toBe(-40);
    expect(peak.lo).toBeLessThan(-90);
  });
});
