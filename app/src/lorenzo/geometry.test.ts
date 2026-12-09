import { describe, expect, it } from 'vitest';
import { centerOf, coverWorld, fitWorld, fromScreen, LAT_BOT, LAT_TOP, ZOOM_OUT_MIN_FACTOR, moonPosition, nightMask, nightShade, project, terminatorLine, toScreen } from './geometry';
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
  it('terminatore al solstizio di giugno: circolo polare a mezzanotte, equatore a +-90 gradi dal Sole', () => {
    const date = new Date('2026-06-21T12:00:00Z');
    const sun = sunPosition(date);
    expect(sun.lat).toBeCloseTo(23.44, 0);
    const line = terminatorLine(date, 1);
    const near = (lon: number) => line.reduce((a, b) => (Math.abs(b.lon - lon) < Math.abs(a.lon - lon) ? b : a));
    const midnight = sun.lon > 0 ? sun.lon - 180 : sun.lon + 180;
    expect(near(midnight).lat).toBeCloseTo(66.56, 0);
    expect(Math.abs(near(sun.lon + 90 > 180 ? sun.lon - 270 : sun.lon + 90).lat)).toBeLessThan(1.5);
    expect(near(sun.lon).lat).toBeCloseTo(-66.56, 0);
  });
  it('terminatore al solstizio di dicembre: rovesciato', () => {
    const date = new Date('2026-12-21T12:00:00Z');
    const sun = sunPosition(date);
    const line = terminatorLine(date, 1);
    const midnight = sun.lon > 0 ? sun.lon - 180 : sun.lon + 180;
    const p = line.reduce((a, b) => (Math.abs(b.lon - midnight) < Math.abs(a.lon - midnight) ? b : a));
    expect(p.lat).toBeCloseTo(-66.56, 0);
  });
  it("terminatore all'equinozio: quasi un meridiano, ai poli a mezzanotte", () => {
    const date = new Date('2026-03-20T14:46:00Z');
    const sun = sunPosition(date);
    expect(Math.abs(sun.lat)).toBeLessThan(0.1);
    const line = terminatorLine(date, 1);
    const midnight = sun.lon > 0 ? sun.lon - 180 : sun.lon + 180;
    const p = line.reduce((a, b) => (Math.abs(b.lon - midnight) < Math.abs(a.lon - midnight) ? b : a));
    expect(Math.abs(p.lat)).toBeGreaterThan(80);
    expect(line.length).toBe(361);
    expect(line[0]!.lon).toBe(-180);
    expect(line[360]!.lon).toBe(180);
  });
  it('nightShade: penombra stretta in tre fasce', () => {
    expect(nightShade(5)).toBe(0);
    expect(nightShade(-1)).toBeGreaterThan(0);
    expect(nightShade(-3)).toBeGreaterThan(nightShade(-1));
    expect(nightShade(-5)).toBeGreaterThan(nightShade(-3));
    expect(nightShade(-6)).toBe(1);
  });
  it('coverWorld riempie il riquadro senza bande vuote, anche stretto o largo', () => {
    for (const [bw, bh] of [[760, 300], [1920, 500], [400, 700]] as const) {
      const w = coverWorld(bw, bh);
      expect(w.w).toBeGreaterThanOrEqual(bw);
      const top = w.y + ((90 - LAT_TOP) / 180) * w.h;
      const bot = w.y + ((90 - LAT_BOT) / 180) * w.h;
      expect(top).toBeLessThanOrEqual(0.001);
      expect(bot).toBeGreaterThanOrEqual(bh - 0.001);
      expect(w.x).toBeLessThanOrEqual(0);
      expect(w.x).toBeGreaterThan(-w.w);
    }
  });
  it('toScreen e fromScreen sono inversi, con zoom e centro', () => {
    const w = coverWorld(1000, 500, 2.5, 12, 45);
    const q = toScreen(w, 45, 12);
    expect(q.x).toBeCloseTo(500, 3);
    expect(q.y).toBeCloseTo(250, 3);
    const back = fromScreen(w, q.x, q.y);
    expect(back.lat).toBeCloseTo(45, 6);
    expect(back.lon).toBeCloseTo(12, 6);
    expect(centerOf(w, 1000, 500).lon).toBeCloseTo(12, 6);
  });
  it('moonPosition resta fra le declinazioni possibili', () => {
    const m = moonPosition(new Date('2026-12-08T00:00:00Z'));
    expect(Math.abs(m.lat)).toBeLessThan(29);
    expect(m.lon).toBeGreaterThanOrEqual(-180);
    expect(m.lon).toBeLessThanOrEqual(180);
  });

  it('coverWorld permette di rimpicciolire: mappa più bassa del riquadro, centrata, mai sotto il minimo', () => {
    const fill = coverWorld(1000, 500, 1);
    const small = coverWorld(1000, 500, 0.5);
    expect(small.h).toBeCloseTo(fill.h * 0.5, 5);
    // più bassa del riquadro: sta al centro, con spazio sopra e sotto
    const top = small.y + ((90 - LAT_TOP) / 180) * small.h;
    const bottom = 500 - (small.y + ((90 - LAT_BOT) / 180) * small.h);
    expect(top).toBeGreaterThan(0);
    expect(Math.abs(top - bottom)).toBeLessThan(1);
    // oltre il minimo non scende
    expect(coverWorld(1000, 500, 0.01).h).toBeCloseTo(fill.h * ZOOM_OUT_MIN_FACTOR, 5);
  });
});
