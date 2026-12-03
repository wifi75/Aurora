import { describe, expect, it } from 'vitest';
import { ROWS } from '../components/GridBoard';
import { boardSaveTarget, defaultBoard } from './boardLayout';

describe('dove si salvano le misure trascinate (#147)', () => {
  it('con schede staccate o nascoste si salva nella disposizione mostrata, anche in fase di progetto', () => {
    expect(boardSaveTarget('rx')).toBe('away');
    expect(boardSaveTarget('cq,dxmap')).toBe('away');
  });
  it('senza schede staccate si salva nella disposizione di sempre', () => {
    expect(boardSaveTarget('')).toBe('base');
  });
});

describe('disposizione di partenza', () => {
  const cells = Object.entries(defaultBoard());
  it('nessuna finestra copre un\'altra e tutte stanno nelle righe visibili', () => {
    for (const [, c] of cells) expect(c.y + c.h).toBeLessThanOrEqual(ROWS + 1e-6);
    for (const [ia, a] of cells) {
      for (const [ib, b] of cells) {
        if (ia >= ib) continue;
        const over = a.x < b.x + b.w - 1e-6 && b.x < a.x + a.w - 1e-6 && a.y < b.y + b.h - 1e-6 && b.y < a.y + a.h - 1e-6;
        expect(over, `${ia} e ${ib}`).toBe(false);
      }
    }
  });
  it('#147: a 1080p (righe da circa 35 px) Trasmissione e Cascata hanno l\'altezza per il loro contenuto', () => {
    const board = defaultBoard();
    const row = 35; // altezza di una riga con lo spazio, finestra a tutto schermo con la barra di Windows
    expect(board.tx.h * row - 6).toBeGreaterThanOrEqual(380);
    expect(board.waterfall.h * row - 6).toBeGreaterThanOrEqual(180);
  });
});
