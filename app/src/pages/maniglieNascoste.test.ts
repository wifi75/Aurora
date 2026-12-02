import { describe, expect, it } from 'vitest';
import { BOARD_IDS, defaultBoard } from '../lib/boardLayout';
import { dividerRange, findDividers, moveDivider, type Cell } from '../components/GridBoard';
import { fillGaps } from './Live';

const RX_WITH_LOG: Record<string, string> = { rx: 'log', log: 'rx', moon: 'cq', cq: 'moon' };
const overlaps = (a: Cell, b: Cell) => a.x < b.x + b.w - 1e-6 && b.x < a.x + a.w - 1e-6 && a.y < b.y + b.h - 1e-6 && b.y < a.y + a.h - 1e-6;

/** La disposizione della Stazione con le schede `hidden` nascoste, come la costruisce la pagina (fillGaps sui buchi). */
function withHidden(hidden: string[]): Record<string, Cell> {
  const all = defaultBoard() as Record<string, Cell>;
  const rest = Object.fromEntries(Object.entries(all).filter(([id]) => !hidden.includes(id)));
  return hidden.length === 0 ? rest : fillGaps(rest, hidden.map((id) => all[id]!));
}

const subsets: string[][] = [];
for (let mask = 0; mask < 1 << BOARD_IDS.length; mask++) {
  const hidden = BOARD_IDS.filter((_, i) => mask & (1 << i)) as string[];
  if (hidden.length < BOARD_IDS.length - 1) subsets.push(hidden);
}

describe('maniglie con schede nascoste', () => {
  it('con qualunque insieme di schede nascoste le altre riempiono la pagina senza buchi ne sovrapposizioni', () => {
    for (const hidden of subsets) {
      const cells = withHidden(hidden);
      const list = Object.entries(cells);
      expect(list.length, hidden.join(',')).toBe(BOARD_IDS.length - hidden.length);
      expect(list.reduce((sum, [, c]) => sum + c.w * c.h, 0), hidden.join(',')).toBeCloseTo(12 * 24, 6);
      for (const [a, ac] of list) for (const [b, bc] of list) if (a < b) expect(overlaps(ac, bc), `${hidden.join(',')}: ${a}/${b}`).toBe(false);
    }
  });

  it('ogni coppia di schede una sopra l altra (o affiancate) con un tratto in comune ha la sua maniglia', () => {
    for (const hidden of subsets) {
      const cells = withHidden(hidden);
      for (const axis of ['x', 'y'] as const) {
        const dvs = findDividers(cells, axis);
        for (const [b, bc] of Object.entries(cells)) {
          for (const [a, ac] of Object.entries(cells)) {
            if (a === b) continue;
            const end = axis === 'x' ? bc.x + bc.w : bc.y + bc.h;
            const start = axis === 'x' ? ac.x : ac.y;
            if (Math.abs(end - start) > 0.01) continue;
            const ov = axis === 'x' ? Math.min(bc.y + bc.h, ac.y + ac.h) - Math.max(bc.y, ac.y) : Math.min(bc.x + bc.w, ac.x + ac.w) - Math.max(bc.x, ac.x);
            if (ov < 0.5) continue;
            expect(dvs.some((d) => d.before.includes(b) && d.after.includes(a)), `${hidden.join(',')}: ${axis} ${b}/${a}`).toBe(true);
          }
        }
      }
    }
  });

  it('spostare una maniglia fino ai limiti non sovrappone le schede ne scende sotto i minimi', () => {
    for (const hidden of subsets) {
      const cells = withHidden(hidden);
      for (const axis of ['x', 'y'] as const) {
        for (const dv of findDividers(cells, axis)) {
          const [lo, hi] = dividerRange(cells, dv);
          expect(lo).toBeLessThanOrEqual(0);
          expect(hi).toBeGreaterThanOrEqual(0);
          for (const d of [lo, hi, lo / 2, hi / 2]) {
            const next = moveDivider(cells, dv, d);
            const ids = Object.keys(next);
            for (const id of ids) {
              expect(next[id]!.w, `${hidden.join(',')} ${id} w`).toBeGreaterThanOrEqual(2 - 1e-9);
              expect(next[id]!.h, `${hidden.join(',')} ${id} h`).toBeGreaterThanOrEqual(3 - 1e-9);
              for (const other of ids) if (other !== id) expect(overlaps(next[id]!, next[other]!), `${hidden.join(',')}: ${id}/${other} d=${d}`).toBe(false);
            }
          }
        }
      }
    }
  });

  it('la Cascata si puo alzare e abbassare con qualunque scheda nascosta (se ha qualcosa sopra o sotto)', () => {
    for (const hidden of subsets.filter((h) => !h.includes('waterfall'))) {
      const cells = withHidden(hidden);
      const above = findDividers(cells, 'y').find((d) => d.after.includes('waterfall'));
      if (!above) continue;
      const [lo] = dividerRange(cells, above);
      expect(lo, hidden.join(',')).toBeLessThan(0);
    }
  });

  it('i blocchi legati (RX e Log) non hanno la maniglia tra loro', () => {
    const cells = { ...withHidden([]), rx: { x: 3.25, y: 0, w: 2.75, h: 7 }, log: { x: 3.25, y: 7, w: 2.75, h: 11.5 } };
    const dvs = findDividers(cells, 'y', RX_WITH_LOG);
    expect(dvs.some((d) => d.before.includes('rx') && d.after.includes('log'))).toBe(false);
  });

  it('partendo da bordi non allineati (tolleranza) e sovrapposizione parziale la maniglia c e', () => {
    const cells = { a: { x: 0, y: 0, w: 6, h: 10 }, b: { x: 3, y: 10.2, w: 9, h: 8 }, c: { x: 0, y: 10.2, w: 3, h: 8 } };
    const dvs = findDividers(cells, 'y');
    expect(dvs).toHaveLength(1);
    expect(dvs[0]!.before).toEqual(['a']);
    expect(dvs[0]!.after.sort()).toEqual(['b', 'c']);
    const [lo, hi] = dividerRange(cells, dvs[0]!);
    expect(lo).toBeLessThan(0);
    expect(hi).toBeGreaterThan(0);
  });
});
