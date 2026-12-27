import { describe, expect, it } from 'vitest';
import { loggedFreqHz } from './logFrequency';

describe('frequenza che va nel log (#248)', () => {
  it('di fabbrica e\' la frequenza vera del segnale: radio + tono, come JTDX', () => {
    expect(loggedFreqHz(7_074_000, 1_000, false)).toBe(7_075_000);
    expect(loggedFreqHz(14_074_000, 1_234.4, false)).toBe(14_075_234);
  });
  it('con «solo la frequenza della radio» e\' quella della radio, e la banda non cambia', () => {
    expect(loggedFreqHz(7_074_000, 1_000, true)).toBe(7_074_000);
    expect(loggedFreqHz(14_074_000, 2_900, true)).toBe(14_074_000);
  });
  it('senza la radio (0 o negativa) non si scrive niente, in tutti e due i modi', () => {
    expect(loggedFreqHz(0, 1_000, false)).toBe(0);
    expect(loggedFreqHz(0, 1_000, true)).toBe(0);
    expect(loggedFreqHz(-5, 1_000, false)).toBe(0);
  });
});
