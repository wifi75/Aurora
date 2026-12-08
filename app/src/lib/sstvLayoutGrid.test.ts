import { describe, expect, it } from 'vitest';
import {
  GRID,
  MIN_W,
  SNAP,
  clampInto,
  fitWidth,
  isInside,
  layoutValid,
  maxImageWidth,
  normalizeLayout,
  overlaps,
  placeRect,
  snapPosition,
  snapToGrid,
  snapWidth,
  type GridGeo,
  type Rect,
} from './sstvLayout';

const bounds: Rect = { x: 100, y: 50, w: 1000, h: 600 };
const gap = 12;
const r = (x: number, y: number, w: number, h: number): Rect => ({ x, y, w, h });

describe('griglia della ricezione SSTV: aggancio', () => {
  it('porta le posizioni al passo di griglia contando dall\'angolo dell\'area', () => {
    expect(snapToGrid(103, 100)).toBe(100);
    expect(snapToGrid(100 + GRID * 3 + 3, 100)).toBe(100 + GRID * 3);
    const s = snapPosition(r(213, 177, 200, 100), [], bounds, gap);
    expect((s.x - bounds.x) % GRID).toBe(0);
    expect((s.y - bounds.y) % GRID).toBe(0);
  });

  it('si aggancia al bordo di un vicino entro la soglia e non oltre', () => {
    const other = r(500, 300, 300, 200);
    // bordo sinistro a 4 px dal bordo sinistro del vicino: si allinea
    expect(snapPosition(r(504, 100, 120, 80), [other], bounds, gap).x).toBe(500);
    // accanto al vicino, alla distanza della pagina (a destra e a sinistra)
    expect(snapPosition(r(500 + 300 + gap + 3, 100, 120, 80), [other], bounds, gap).x).toBe(500 + 300 + gap);
    expect(snapPosition(r(500 - 120 - gap - 4, 100, 120, 80), [other], bounds, gap).x).toBe(500 - 120 - gap);
    // stesso bordo basso
    expect(snapPosition(r(150, 300 + 200 - 80 + 5, 120, 80), [other], bounds, gap).y).toBe(300 + 200 - 80);
    // lontano oltre SNAP: va al passo di griglia, non al bordo del vicino
    const far = snapPosition(r(500 + SNAP + 5, 100, 120, 80), [other], bounds, gap);
    expect(far.x).not.toBe(500);
    expect((far.x - bounds.x) % GRID).toBe(0);
  });

  it('si aggancia ai bordi dell\'area', () => {
    expect(snapPosition(r(103, 53, 120, 80), [], bounds, gap)).toMatchObject({ x: 100, y: 50 });
    expect(snapPosition(r(1100 - 120 - 6, 650 - 80 - 3, 120, 80), [], bounds, gap)).toMatchObject({ x: 980, y: 570 });
  });

  it('la larghezza va alla griglia o a quella di un vicino', () => {
    const other = r(500, 300, 304, 200);
    expect(snapWidth(r(100, 60, 0, 0), 301, [other], bounds, gap, 900)).toBe(304);
    expect(snapWidth(r(100, 60, 0, 0), 413, [], bounds, gap, 900) % GRID).toBe(0);
    expect(snapWidth(r(100, 60, 0, 0), 50, [], bounds, gap, 900)).toBe(MIN_W);
    expect(snapWidth(r(100, 60, 0, 0), 2000, [], bounds, gap, 640)).toBe(640);
  });
});

describe('griglia della ricezione SSTV: dentro l\'area, senza sovrapposizioni', () => {
  it('non esce mai dall\'area', () => {
    const c = clampInto(r(-500, 9999, 300, 200), bounds);
    expect(isInside(c, bounds)).toBe(true);
    const big = clampInto(r(0, 0, 5000, 5000), bounds);
    expect(big.x).toBe(bounds.x);
    expect(big.y).toBe(bounds.y);
    const s = snapPosition(r(5000, -300, 200, 100), [], bounds, gap);
    expect(isInside(s, bounds)).toBe(true);
  });

  it('sfiorarsi di un pixel non e\' sovrapporsi, entrarsi si', () => {
    expect(overlaps(r(0, 0, 100, 100), r(100, 0, 100, 100))).toBe(false);
    expect(overlaps(r(0, 0, 100, 100), r(99.5, 0, 100, 100))).toBe(false);
    expect(overlaps(r(0, 0, 100, 100), r(90, 90, 100, 100))).toBe(true);
  });

  it('un riquadro lasciato sopra un altro va nel posto libero piu\' vicino, agganciato al bordo', () => {
    const wall = r(500, 50, 300, 600);
    const desired = r(560, 200, 200, 100);
    const res = placeRect(desired, { bounds, obstacles: [wall], targets: [wall], gap, fallback: r(110, 60, 200, 100) });
    expect(res.ok).toBe(true);
    expect(overlaps(res.rect, wall)).toBe(false);
    expect(isInside(res.rect, bounds)).toBe(true);
    // il posto piu' vicino e' alla destra del muro (a distanza 'gap') o a sinistra: mai lontano dal punto di rilascio
    expect(Math.abs(res.rect.x - desired.x)).toBeLessThan(300);
    expect([500 + 300 + gap, 500 - 200 - gap]).toContain(res.rect.x);
  });

  it('se non c\'e\' nessun posto libero torna dov\'era', () => {
    const full = r(100, 50, 1000, 600);
    const back = r(110, 60, 200, 100);
    const res = placeRect(r(300, 300, 200, 100), { bounds, obstacles: [full], targets: [full], gap, fallback: back });
    expect(res.rect).toEqual(back);
    expect(res.ok).toBe(false);
  });

  it('con un posto libero il risultato e\' sempre valido', () => {
    const obstacles = [r(100, 50, 200, 600), r(800, 50, 300, 600), r(300, 540, 500, 110)];
    for (let x = 90; x < 1100; x += 97) {
      for (let y = 40; y < 660; y += 83) {
        const res = placeRect(r(x, y, 240, 160), { bounds, obstacles, targets: obstacles, gap, fallback: r(312, 62, 240, 160) });
        expect(res.ok).toBe(true);
        expect(isInside(res.rect, bounds)).toBe(true);
        expect(obstacles.some((o) => overlaps(res.rect, o))).toBe(false);
      }
    }
  });

  it('la larghezza si restringe a passi di griglia finche\' e\' valida', () => {
    expect(fitWidth(500, (w) => w <= 333, 300)).toBe(500 - Math.ceil((500 - 333) / GRID) * GRID);
    expect(fitWidth(500, () => false, 321)).toBe(321);
  });

  it('il tetto della larghezza tiene dentro la colonna e la scheda a destra', () => {
    const w = maxImageWidth({ bounds, gap, asideW: 400, belowH: 200, ratio: 0.75 });
    expect(w + gap + 400).toBeLessThanOrEqual(bounds.w);
    expect(w * 0.75 + 200).toBeLessThanOrEqual(bounds.h);
  });
});

describe('griglia della ricezione SSTV: disposizione salvata', () => {
  const geo: GridGeo = {
    bounds,
    gap,
    fixed: [r(700, 50, 400, 600), r(100, 612, 588, 38)],
    belowH: 150,
    asideW: 400,
    img: { cur: r(100, 50, 400, 300), nat: r(100, 50, 400, 300), ratio: 0.75 },
    tune: { cur: r(100, 362, 400, 120), nat: r(100, 362, 400, 120) },
  };

  it('non tocca quel che l\'utente non ha cambiato', () => {
    expect(normalizeLayout({}, geo)).toEqual({});
  });

  it('riporta dentro l\'area un riquadro salvato fuori schermo', () => {
    const out = normalizeLayout({ imgX: 5000, imgY: -900 }, geo);
    const rect = r(100 + (out.imgX ?? 0), 50 + (out.imgY ?? 0), 400, 300);
    expect(isInside(rect, bounds)).toBe(true);
    expect(overlaps(rect, geo.fixed[0]!)).toBe(false);
  });

  it('aggancia alla griglia uno spostamento salvato a mano (anche di un pixel)', () => {
    const out = normalizeLayout({ tuneX: 203, tuneY: 7 }, geo);
    const x = 100 + (out.tuneX ?? 0);
    const y = 362 + (out.tuneY ?? 0);
    // a griglia, oppure agganciato al bordo di un vicino
    const onEdge = [100, 100 + 400 + gap, 700 - gap - 400, 700 + 400].includes(x);
    expect(onEdge || (x - bounds.x) % GRID === 0).toBe(true);
    expect(isInside(r(x, y, 400, 120), bounds)).toBe(true);
  });

  it('due riquadri salvati uno sull\'altro non restano sovrapposti', () => {
    const out = normalizeLayout({ imgX: 0, imgY: 0, tuneX: 0, tuneY: -300 }, geo);
    const img = r(100 + (out.imgX ?? 0), 50 + (out.imgY ?? 0), 400, 300);
    const tune = r(100 + (out.tuneX ?? 0), 362 + (out.tuneY ?? 0), 400, 120);
    expect(layoutValid([img, tune], bounds, geo.fixed)).toBe(true);
  });

  it('con una larghezza salvata troppo grande la riduce al tetto, a passi di griglia', () => {
    const out = normalizeLayout({ imgW: 1600 }, geo);
    const cap = maxImageWidth({ bounds, gap, asideW: 400, belowH: 150, ratio: 0.75 });
    expect(out.imgW).toBeLessThanOrEqual(cap);
    expect((out.imgW ?? 0) % GRID).toBe(0);
  });

  it('senza misure (vista nascosta) non cambia nulla', () => {
    const saved = { imgX: 12, imgY: 34, imgW: 300 };
    expect(normalizeLayout(saved, { ...geo, img: undefined })).toEqual(saved);
    expect(normalizeLayout(saved, { ...geo, bounds: r(0, 0, 0, 0) })).toEqual(saved);
  });

  it('e\' stabile: ripulire una disposizione gia\' pulita non la cambia', () => {
    const first = normalizeLayout({ imgX: 203, imgY: 41, tuneX: 5, tuneY: 380 }, geo);
    const second = normalizeLayout(first, {
      ...geo,
      img: { ...geo.img!, cur: r(100 + (first.imgX ?? 0), 50 + (first.imgY ?? 0), 400, 300) },
      tune: { ...geo.tune!, cur: r(100 + (first.tuneX ?? 0), 362 + (first.tuneY ?? 0), 400, 120) },
    });
    expect(second).toEqual(first);
  });
});
