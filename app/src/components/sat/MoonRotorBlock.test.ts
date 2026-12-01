import { describe, expect, it } from 'vitest';
import { MOON_FOLLOW_MIN_DEG, moonNeedsMove } from './MoonRotorBlock';

describe('moonNeedsMove («Segui la Luna»)', () => {
  it('non muove mai il rotore con la Luna sotto l’orizzonte', () => {
    expect(moonNeedsMove(null, { az_deg: 120, el_deg: -0.1 })).toBe(false);
    expect(moonNeedsMove({ az: 10, el: 5 }, { az_deg: 200, el_deg: -20 })).toBe(false);
  });
  it('manda il primo comando appena la Luna e’ sopra l’orizzonte', () => {
    expect(moonNeedsMove(null, { az_deg: 120, el_deg: 0 })).toBe(true);
  });
  it('non martella: sotto lo scarto minimo nessun comando', () => {
    expect(moonNeedsMove({ az: 120, el: 30 }, { az_deg: 120.3, el_deg: 30.2 })).toBe(false);
    expect(moonNeedsMove({ az: 120, el: 30 }, { az_deg: 120 + MOON_FOLLOW_MIN_DEG, el_deg: 30 })).toBe(true);
    expect(moonNeedsMove({ az: 120, el: 30 }, { az_deg: 120, el_deg: 30.6 })).toBe(true);
  });
  it('lo scarto di azimut passa per il nord', () => {
    expect(moonNeedsMove({ az: 359.9, el: 10 }, { az_deg: 0.2, el_deg: 10 })).toBe(false);
    expect(moonNeedsMove({ az: 359.8, el: 10 }, { az_deg: 0.5, el_deg: 10 })).toBe(true);
  });
});
