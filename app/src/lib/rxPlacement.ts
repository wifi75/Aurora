import { freeCell, type Cell } from '../components/GridBoard';

/**
 * Dove sta la Finestra RX nella pagina a blocchi (#200). Di fabbrica divide il posto del Log (RX sopra, Log sotto) e la disposizione salvata
 * non la contiene. Appena la si sposta o ridimensiona da sola (o la si sistema con il Log staccato) diventa una finestra come le altre: la sua
 * casella si salva a parte (`free`) e resta dove la si e' messa, anche accanto ad Attivita' di banda come in WSJT-X.
 */

const same = (a: Cell | undefined, b: Cell | undefined): boolean =>
  !!a && !!b && Math.abs(a.x - b.x) < 0.01 && Math.abs(a.y - b.y) < 0.01 && Math.abs(a.w - b.w) < 0.01 && Math.abs(a.h - b.h) < 0.01;

const overlaps = (a: Cell, b: Cell): boolean => a.x < b.x + b.w - 1e-6 && b.x < a.x + a.w - 1e-6 && a.y < b.y + b.h - 1e-6 && b.y < a.y + a.h - 1e-6;

/** Una casella valida (numeri finiti, misure positive). */
export function validRx(c: unknown): c is Cell {
  if (typeof c !== 'object' || c === null) return false;
  const { x, y, w, h } = c as Record<string, unknown>;
  return [x, y, w, h].every((n) => typeof n === 'number' && Number.isFinite(n)) && (w as number) > 0 && (h as number) > 0 && (x as number) >= 0 && (y as number) >= 0;
}

/** La RX libera va bene per queste finestre solo se non ne copre nessuna (altrimenti si torna alla RX sopra il Log). */
export function fitsRx(cells: Record<string, Cell>, rx: Cell | null | undefined): rx is Cell {
  return validRx(rx) && Object.entries(cells).every(([id, c]) => id === 'rx' || !overlaps(rx, c));
}

/** Le finestre da mostrare con la RX: libera dove l'ha messa l'operatore, altrimenti sopra il Log (o sotto le altre se il Log non c'e'). */
export function placeRx(cells: Record<string, Cell>, free: Cell | null): Record<string, Cell> {
  if (free) return { ...cells, rx: free };
  const log = cells.log;
  if (!log) return { ...cells, rx: freeCell(cells) };
  const rxH = Math.max(3, Math.round(log.h * 0.38 * 2) / 2);
  return { ...cells, rx: { x: log.x, y: log.y, w: log.w, h: rxH }, log: { ...log, y: log.y + rxH, h: log.h - rxH } };
}

/**
 * Dopo uno spostamento: le finestre da salvare e la casella della RX libera (`null`: la RX resta sopra il Log e il Log si salva intero, come
 * prima). Se la RX era gia' libera, o il Log non c'e', o la RX non e' piu' esattamente sopra il Log nella sua parte, diventa libera.
 */
export function splitRx(raw: Record<string, Cell>, wasFree: Cell | null): { cells: Record<string, Cell>; free: Cell | null } {
  const { rx, ...rest } = raw;
  if (!rx) return { cells: rest, free: wasFree };
  if (wasFree || !rest.log) return { cells: rest, free: rx };
  const log = { x: rest.log.x, w: rest.log.w, y: Math.min(rx.y, rest.log.y), h: rx.h + rest.log.h };
  const back = placeRx({ ...rest, log }, null);
  if (same(back.rx, rx) && same(back.log, rest.log)) return { cells: { ...rest, log }, free: null };
  return { cells: rest, free: rx };
}
