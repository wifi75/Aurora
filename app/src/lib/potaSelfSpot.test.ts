import { describe, expect, it } from 'vitest';
import { spotKey, validSpotPark } from './potaSelfSpot';

describe('autospot POTA', () => {
  it('accetta solo riferimenti come IT-0001', () => {
    for (const ok of ['IT-0001', 'K-12345', 'A1B2-0001']) expect(validSpotPark(ok)).toBe(true);
    for (const bad of ['', 'IT0001', 'it-0001', 'IT-001', 'IT-123456', 'ABCDE-0001', ' IT-0001']) expect(validSpotPark(bad)).toBe(false);
  });

  it('la chiave cambia con frequenza (100 Hz) o modo, non con qualche hertz', () => {
    expect(spotKey(14_074_000, 'FT8')).toBe(spotKey(14_074_020, 'ft8'));
    expect(spotKey(14_074_000, 'FT8')).not.toBe(spotKey(7_074_000, 'FT8'));
    expect(spotKey(14_074_000, 'FT8')).not.toBe(spotKey(14_074_000, 'FT4'));
    expect(spotKey(0, 'FT8')).toBeNull();
    expect(spotKey(14_074_000, '')).toBeNull();
  });
});

describe('codici d’errore dello spot', () => {
  it('traduce i codici noti e lascia il testo del core per gli altri', async () => {
    const { spotErrorKey } = await import('./potaSelfSpot');
    expect(spotErrorKey('mode_unsupported')).toBe('pact.err.mode_unsupported');
    expect(spotErrorKey('boh')).toBeNull();
    expect(spotErrorKey(null)).toBeNull();
  });
});
