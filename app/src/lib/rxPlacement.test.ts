import { describe, expect, it } from 'vitest';
import { defaultBoard } from './boardLayout';
import { fitsRx, placeRx, splitRx } from './rxPlacement';

describe('Finestra RX nella pagina a blocchi (#200)', () => {
  const board = defaultBoard() as Record<string, { x: number; y: number; w: number; h: number }>;

  it('di fabbrica sta sopra il Log e lo spostamento d\'altro salva il Log intero come prima', () => {
    const shown = placeRx(board, null);
    expect(shown.rx).toEqual({ x: 3.25, y: 0, w: 2.75, h: 7 });
    expect(shown.log).toEqual({ x: 3.25, y: 7, w: 2.75, h: 11.5 });
    const out = splitRx(shown, null);
    expect(out.free).toBeNull();
    expect(out.cells.log).toEqual(board.log);
    expect(out.cells.rx).toBeUndefined();
  });

  it('RX e Log scambiati insieme restano legati', () => {
    const shown = placeRx(board, null);
    const swapped = { ...shown, all: { ...shown.all!, x: 2.75 }, rx: { ...shown.rx!, x: 0 }, log: { ...shown.log!, x: 0 } };
    const out = splitRx(swapped, null);
    expect(out.free).toBeNull();
    expect(out.cells.log).toEqual({ ...board.log, x: 0 });
  });

  it('RX spostata accanto ad Attivita\' di banda diventa libera e si ricarica identica', () => {
    const shown = placeRx(board, null);
    const moved = { ...shown, all: { ...shown.all!, w: 2 }, rx: { x: 2, y: 0, w: 1.25, h: 18.5 } };
    const out = splitRx(moved, null);
    expect(out.free).toEqual({ x: 2, y: 0, w: 1.25, h: 18.5 });
    expect(out.cells.log).toEqual(shown.log);
    const again = placeRx(out.cells, out.free);
    expect(again.rx).toEqual(out.free);
    expect(again.log).toEqual(shown.log);
    expect(fitsRx(out.cells, out.free)).toBe(true);
  });

  it('una volta libera resta libera anche se torna sopra il Log', () => {
    const shown = placeRx(board, null);
    expect(splitRx(shown, shown.rx!).free).toEqual(shown.rx);
  });

  it('con il Log staccato la RX non sparisce e la sua posizione si salva', () => {
    const { log: _log, ...noLog } = board;
    const shown = placeRx(noLog, null);
    expect(shown.rx).toBeDefined();
    const moved = { ...shown, rx: { x: 3, y: 0, w: 3, h: 18.5 } };
    expect(splitRx(moved, null).free).toEqual({ x: 3, y: 0, w: 3, h: 18.5 });
  });

  it('una RX salvata che coprirebbe un\'altra finestra non si usa', () => {
    expect(fitsRx(board, { x: 0, y: 0, w: 2, h: 5 })).toBe(false);
    expect(fitsRx(board, null)).toBe(false);
  });
});
