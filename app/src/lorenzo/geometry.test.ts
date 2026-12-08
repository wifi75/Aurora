import { describe, expect, it } from 'vitest';
import { fitWorld, nightMask, project } from './geometry';
import { sunPosition } from '../lib/terminator';

describe('alertMap', () => {
  it('project porta i punti noti al posto giusto', () => {
    expect(project(0, 0, 360, 180)).toEqual({ x: 180, y: 90 });
    expect(project(90, -180, 360, 180)).toEqual({ x: 0, y: 0 });
    expect(project(0, 190, 360, 180).x).toBeCloseTo(10);
  });
  it('fitWorld tiene il rapporto 2:1 e centra', () => {
    expect(fitWorld(1000, 300)).toEqual({ x: 200, y: 0, w: 600, h: 300 });
    expect(fitWorld(400, 400)).toEqual({ x: 0, y: 100, w: 400, h: 200 });
  });
  it('nightMask: giorno sotto il Sole, notte agli antipodi', () => {
    const date = new Date('2026-03-20T12:00:00Z');
    const sun = sunPosition(date);
    const w = 72;
    const h = 36;
    const m = nightMask(date, w, h);
    const at = (lat: number, lon: number) => {
      const i = Math.min(w - 1, Math.floor(((lon + 180) / 360) * w));
      const j = Math.min(h - 1, Math.floor(((90 - lat) / 180) * h));
      return m[j * w + i]!;
    };
    expect(at(sun.lat, sun.lon)).toBe(0);
    const anti = sun.lon > 0 ? sun.lon - 180 : sun.lon + 180;
    expect(at(-sun.lat, anti)).toBe(255);
  });
});
