import { describe, expect, it } from 'vitest';
import { flakeCount, FLAKES_MAX, FLAKES_MIN, makeFlakes } from './ThemeEffects';

describe('flakeCount', () => {
  it('cresce con la larghezza della barra, uno ogni ~25 px', () => {
    expect(flakeCount(1918)).toBe(77);
    expect(flakeCount(1280)).toBe(51);
    expect(flakeCount(1280)).toBeGreaterThan(flakeCount(800));
  });
  it('ha un minimo e un massimo', () => {
    expect(flakeCount(375)).toBe(FLAKES_MIN);
    expect(flakeCount(0)).toBe(FLAKES_MIN);
    expect(flakeCount(Number.NaN)).toBe(FLAKES_MIN);
    expect(flakeCount(7680)).toBe(FLAKES_MAX);
  });
});

describe('makeFlakes', () => {
  it('e deterministica e tiene le misure in 2-5 px dentro la barra', () => {
    const a = makeFlakes(60);
    expect(makeFlakes(60)).toEqual(a);
    for (const f of a) {
      expect(f.size).toBeGreaterThanOrEqual(2);
      expect(f.size).toBeLessThanOrEqual(5);
      expect(f.x).toBeGreaterThan(0);
      expect(f.x).toBeLessThan(100);
    }
  });
});
