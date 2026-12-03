import { create } from 'zustand';
import { COLS, MAX_ROWS, type Cell } from '../components/GridBoard';
import { browserStorage } from './theme';

/**
 * La disposizione della pagina principale a blocchi (griglia di 12 colonne per 24 righe che riempie la finestra): ogni finestra ha la sua
 * posizione e la sua misura in celle. Si cambia trascinando (barra del titolo) e ridimensionando (angolo in basso a destra) finche'
 * `EDIT_LAYOUT` (lib/bottomLayout.ts) e' acceso; poi le misure salvate restano fisse. Chiave `aurora-board`, sincronizzata come le altre.
 */
export const BOARD_IDS = ['all', 'log', 'cluster', 'dxmap', 'cmds', 'cq', 'waterfall', 'tx'] as const;
export type BoardId = (typeof BOARD_IDS)[number];

const KEY = 'aurora-board';

/** Come stavano prima: attivita' di banda, log, cluster e comandi in alto; cascata, trasmissione, QSO e CQ in basso. */
export function defaultBoard(): Record<BoardId, Cell> {
  // la disposizione sistemata dal proprietario (fase di progetto chiusa); #147: Trasmissione e Cascata un po' piu' alte (a 1080p con la barra di
  // Windows le righe sono 35 px e il contenuto non ci stava), a spese di Cluster, Attivita' di banda e Log
  return {
    all: { x: 0, y: 0, w: 3.25, h: 18.5 },
    log: { x: 3.25, y: 0, w: 2.75, h: 18.5 },
    cluster: { x: 6, y: 0, w: 3.5, h: 12.5 },
    dxmap: { x: 9.5, y: 0, w: 2.5, h: 8.25 },
    // i Comandi in una finestra a se', sotto Bande aperte (richiesta del proprietario 2026-11-07)
    cmds: { x: 9.5, y: 8.25, w: 2.5, h: 4.25 },
    waterfall: { x: 0, y: 18.5, w: 6, h: 5.5 },
    tx: { x: 6, y: 12.5, w: 2.75, h: 11.5 },
    cq: { x: 8.75, y: 12.5, w: 3.25, h: 11.5 },
  };
}

function valid(c: unknown): c is Cell {
  if (typeof c !== 'object' || c === null) return false;
  const { x, y, w, h } = c as Record<string, unknown>;
  return [x, y, w, h].every((n) => typeof n === 'number' && Number.isFinite(n)) && (w as number) >= 1 && (h as number) >= 1 && (x as number) >= 0 && (y as number) >= 0 && (x as number) + (w as number) <= COLS && (y as number) + (h as number) <= MAX_ROWS;
}

const overlaps = (a: Cell, b: Cell) => a.x < b.x + b.w - 1e-6 && b.x < a.x + a.w - 1e-6 && a.y < b.y + b.h - 1e-6 && b.y < a.y + a.h - 1e-6;

/**
 * Nessuna finestra deve restare coperta da un'altra o fuori dallo schermo: le finestre si tengono dentro le 24 righe e, se due si
 * sovrappongono, quella che viene dopo (cascata, Trasmissione e QSO hanno la precedenza) va nel primo spazio libero della stessa misura;
 * se non c'e' posto, prova la misura di partenza e, in ultimo, torna tutta la disposizione di partenza.
 */
export function settleBoard(cells: Record<BoardId, Cell>): Record<BoardId, Cell> {
  const order: BoardId[] = ['waterfall', 'tx', 'cq', 'all', 'log', 'cluster', 'dxmap', 'cmds'];
  const placed: Partial<Record<BoardId, Cell>> = {};
  const fits = (c: Cell) => c.x >= 0 && c.y >= 0 && c.x + c.w <= COLS + 1e-6 && c.y + c.h <= MAX_ROWS + 1e-6 && Object.values(placed).every((p) => !overlaps(c, p));
  const spot = (w: number, h: number): Cell | null => {
    // il primo posto libero, il piu' in alto possibile; se la larghezza intera non entra si restringe (fino a 2 colonne) prima di scendere
    for (let y = 0; y + h <= MAX_ROWS + 1e-6; y += 0.5) for (let x = 0; x < COLS; x += 0.5) for (let ww = Math.min(w, COLS - x); ww >= 2; ww -= 0.5) if (fits({ x, y, w: ww, h })) return { x, y, w: ww, h };
    return null;
  };
  const base = defaultBoard();
  for (const id of order) {
    const c0 = cells[id];
    const c: Cell = { ...c0, y: Math.max(0, Math.min(c0.y, MAX_ROWS - c0.h)), x: Math.max(0, Math.min(c0.x, COLS - c0.w)) };
    const found = fits(c) ? c : (spot(c0.w, c0.h) ?? spot(base[id].w, base[id].h));
    if (!found) return base;
    placed[id] = found;
  }
  return placed as Record<BoardId, Cell>;
}

export function readBoard(storage: Pick<Storage, 'getItem'> | null): Record<BoardId, Cell> {
  const out = defaultBoard();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return out;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    for (const id of BOARD_IDS) if (valid(parsed[id])) out[id] = parsed[id] as Cell;
    // disposizioni salvate prima dei Comandi separati: Bande aperte si divide in due nello stesso spazio (sopra le bande, sotto i
    // Comandi), cosi' nessun'altra finestra si sposta e la disposizione non torna quella di partenza
    if (!valid(parsed.cmds) && valid(parsed.dxmap)) {
      const d = parsed.dxmap as Cell;
      const hc = Math.min(d.h - 2, Math.max(3.5, Math.round(d.h * 0.3 * 4) / 4));
      if (hc >= 1 && d.h - hc >= 1) {
        out.dxmap = { ...d, h: d.h - hc };
        out.cmds = { x: d.x, y: d.y + d.h - hc, w: d.w, h: hc };
      }
    }
    // una finestra rimasta sotto la parte visibile o coperta da un'altra viene rimessa a posto
    return settleBoard(out);
  } catch {
    return defaultBoard();
  }
}

/**
 * Dove si salvano le misure cambiate trascinando: nella disposizione a parte per l'insieme di schede staccate o nascoste (`awayKey`)
 * quando c'e', perche' e' quella che la pagina mostra, anche con «Sposta e ridimensiona le finestre» acceso; altrimenti nella disposizione di sempre.
 * Prima, in fase di progetto, si scriveva in quella di sempre mentre si mostrava l'altra e al rilascio la scheda tornava com'era (#147).
 */
export function boardSaveTarget(awayKey: string): 'away' | 'base' {
  return awayKey ? 'away' : 'base';
}

interface BoardState {
  cells: Record<BoardId, Cell>;
  set(cells: Record<string, Cell>): void;
  reset(): void;
}

function save(cells: Record<BoardId, Cell>): void {
  try {
    browserStorage()?.setItem(KEY, JSON.stringify(cells));
  } catch {
    // senza archivio la disposizione vale fino alla chiusura della pagina
  }
}

export const useBoard = create<BoardState>((set) => ({
  cells: readBoard(browserStorage()),
  set(cells) {
    // gia' sistemati da GridBoard (la finestra mossa resta dove l'hai lasciata, le altre si spostano): qui solo si tengono dentro la parte visibile
    const merged = { ...defaultBoard(), ...cells } as Record<BoardId, Cell>;
    const next = merged;
    save(next);
    set({ cells: next });
  },
  reset() {
    const next = defaultBoard();
    save(next);
    set({ cells: next });
  },
}));
