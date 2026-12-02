import { describe, expect, it } from 'vitest';
import { defaultBoard } from '../lib/boardLayout';
import { boardRows, dividerRange, findDividers, moveDivider, ROWS, rowHeight, swapBand, swapCells, swapUnit } from './GridBoard';

// Stazione FT8 con RX acceso: RX sopra il Log, a destra Bande aperte a tutta altezza
const cells = {
  rx: { x: 0, y: 0, w: 6, h: 5 },
  log: { x: 0, y: 5, w: 6, h: 9 },
  dxmap: { x: 6, y: 0, w: 6, h: 14 },
};
const linked = { rx: 'log', log: 'rx' };

describe('scambio dei blocchi legati', () => {
  it('senza legame RX non ha vicini con cui scambiarsi (il difetto)', () => {
    expect(swapBand(cells, 'rx')).toHaveLength(1);
  });

  it('RX e Log formano una sola unita alta quanto il vicino', () => {
    expect(swapUnit(cells, 'rx', linked)).toEqual({ ids: ['rx', 'log'], cell: { x: 0, y: 0, w: 6, h: 14 } });
    expect(swapBand(cells, 'log', linked).map((u) => u.ids)).toEqual([['rx', 'log'], ['dxmap']]);
  });

  it('trascinando la barretta di RX si spostano insieme RX e Log', () => {
    const [own, other] = swapBand(cells, 'rx', linked);
    const next = swapCells(cells, own!, other!);
    expect(next.rx).toEqual({ x: 6, y: 0, w: 6, h: 5 });
    expect(next.log).toEqual({ x: 6, y: 5, w: 6, h: 9 });
    expect(next.dxmap).toEqual({ x: 0, y: 0, w: 6, h: 14 });
  });
});

// #147: la Cascata non si spostava ne' si ridimensionava (nella pagina bloccata non c'era nessuna maniglia in orizzontale) e la pagina scorreva
describe('divisori orizzontali della disposizione di partenza', () => {
  const board = defaultBoard();
  const rows = findDividers(board, 'y');

  it('c e una maniglia per ogni confine orizzontale: Cascata, Trasmissione e CQ, Comandi', () => {
    expect(rows.map((d) => [d.line, d.from, d.to, d.before.slice().sort(), d.after.slice().sort()])).toEqual(
      expect.arrayContaining([
        [18.5, 0, 6, ['all', 'log'], ['waterfall']],
        [12.5, 6, 12, ['cluster', 'cmds'], ['cq', 'tx']],
        [8.25, 9.5, 12, ['dxmap'], ['cmds']],
      ]),
    );
    expect(rows).toHaveLength(3);
  });

  it('alzare il divisore della Cascata la fa piu alta e accorcia Attivita di banda e Log', () => {
    const dv = rows.find((d) => d.after.includes('waterfall'))!;
    const next = moveDivider(board, dv, -4);
    expect(next.waterfall).toEqual({ x: 0, y: 14.5, w: 6, h: 9.5 });
    expect(next.all!.h).toBe(14.5);
    expect(next.log!.h).toBe(14.5);
    // le altre non si muovono
    expect(next.tx).toEqual(board.tx);
    expect(next.cluster).toEqual(board.cluster);
  });

  it('nessun blocco scende sotto le 3 righe', () => {
    const dv = rows.find((d) => d.after.includes('waterfall'))!;
    const [lo, hi] = dividerRange(board, dv);
    expect(lo).toBe(3 - 18.5);
    expect(hi).toBe(5.5 - 3);
    const next = moveDivider(board, dv, lo);
    expect(next.all!.h).toBe(3);
    // il divisore dei blocchi sopra (Bande aperte e Comandi) lascia 3 righe a ciascuno
    const small = rows.find((d) => d.after.includes('cmds') && d.before.includes('dxmap'))!;
    expect(dividerRange(board, small)).toEqual([3 - 8.25, 4.25 - 3]);
  });

  it('i blocchi legati (RX sopra il Log) non hanno il divisore in mezzo', () => {
    const withRx = { ...board, rx: { x: 3.25, y: 0, w: 2.75, h: 7 }, log: { x: 3.25, y: 7, w: 2.75, h: 11.5 } };
    const found = findDividers(withRx, 'y', { rx: 'log', log: 'rx' });
    expect(found.some((d) => d.line === 7)).toBe(false);
    // quello della Cascata resta e sposta il Log (il blocco che tocca la linea), non RX
    const dv = found.find((d) => d.after.includes('waterfall'))!;
    expect(dv.before.slice().sort()).toEqual(['all', 'log']);
  });

  it('i divisori verticali restano quelli di prima', () => {
    const cols = findDividers(board, 'x');
    expect(cols.length).toBeGreaterThan(0);
    const dv = cols.find((d) => d.line === 6 && d.before.includes('log'))!;
    expect(moveDivider(board, dv, 1).log!.w).toBe(board.log.w + 1);
  });
});

describe('altezza delle righe: la pagina combacia con la finestra', () => {
  it('con 24 righe le righe e gli spazi fanno esattamente l altezza disponibile', () => {
    const h = 845;
    const row = rowHeight(h, boardRows(defaultBoard()));
    expect(24 * (row + 6) + 6).toBeCloseTo(h, 6);
  });

  it('una disposizione salvata piu bassa di 24 righe stringe le righe invece di far scorrere la pagina', () => {
    const saved = { ...defaultBoard(), waterfall: { x: 0, y: 18.5, w: 6, h: 6.75 } };
    const rows = boardRows(saved);
    expect(rows).toBe(25.25);
    const row = rowHeight(845, rows);
    expect(rows * (row + 6) + 6).toBeCloseTo(845, 6);
    expect(row).toBeLessThan(rowHeight(845, ROWS));
  });

  it('finestra molto bassa: la riga non scende sotto 14 px (poi si scorre)', () => {
    expect(rowHeight(300, 24)).toBe(14);
  });
});
