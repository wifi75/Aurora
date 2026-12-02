import { useEffect, useMemo, useRef, useState, type PointerEvent as ReactPointerEvent, type ReactNode } from 'react';

/** Un blocco della dashboard, in celle della griglia (12 colonne e 24 righe che riempiono la finestra). */
export interface Cell {
  x: number;
  y: number;
  w: number;
  h: number;
}

export const COLS = 12;
/** Righe della finestra intera: la griglia segue la finestra in larghezza e in altezza, cosi' i blocchi la riempiono sempre. */
export const ROWS = 24;
/** Fin dove una finestra puo' scendere: oltre le 24 righe le righe si stringono per far stare tutto (la pagina scorre solo con righe al minimo). */
export const MAX_ROWS = 60;
const GAP = 6;
/** Quanto vicino (px) un bordo deve arrivare a un altro per agganciarsi. */
const SNAP_PX = 10;

function overlaps(a: Cell, b: Cell): boolean {
  const e = 1e-6;
  return a.x < b.x + b.w - e && b.x < a.x + a.w - e && a.y < b.y + b.h - e && b.y < a.y + a.h - e;
}

/**
 * Sistema i blocchi senza sovrapposizioni, come una dashboard: quello che si sta muovendo resta dov'e', gli altri scendono quanto basta
 * e poi risalgono il piu' possibile (nessun buco in alto).
 */
export function arrange(cells: Record<string, Cell>, fixed?: string, lift = true): Record<string, Cell> {
  const ids = Object.keys(cells).sort((a, b) => (a === fixed ? -1 : b === fixed ? 1 : cells[a]!.y - cells[b]!.y || cells[a]!.x - cells[b]!.x));
  const placed: Record<string, Cell> = {};
  for (const id of ids) {
    const c = { ...cells[id]! };
    c.w = Math.max(2, Math.min(COLS, c.w));
    c.h = Math.max(3, c.h);
    c.x = Math.max(0, Math.min(COLS - c.w, c.x));
    c.y = Math.max(0, c.y);
    if (id !== fixed) {
      // risale finche' puo' (solo se `lift`: senza, il blocco resta dove l'hai messo), poi scende finche' non tocca nessuno
      while (lift && c.y > 0 && !Object.values(placed).some((p) => overlaps({ ...c, y: c.y - 1 }, p))) c.y -= 1;
      while (Object.values(placed).some((p) => overlaps(c, p))) c.y += 1;
    }
    if (!lift) c.y = Math.max(0, Math.min(c.y, MAX_ROWS - c.h));
    placed[id] = c;
  }
  return placed;
}

/** Dove mettere un blocco nuovo: il primo a tutta finestra, gli altri sotto, a meta' larghezza. */
export function freeCell(cells: Record<string, Cell>): Cell {
  const all = Object.values(cells);
  // il primo blocco riempie la finestra; gli altri vanno sotto, a meta' larghezza
  if (all.length === 0) return { x: 0, y: 0, w: COLS, h: ROWS };
  const bottom = all.reduce((m, c) => Math.max(m, c.y + c.h), 0);
  return { x: 0, y: bottom, w: 6, h: 12 };
}

/** Un gruppo di blocchi che si scambia come uno solo (per esempio RX sopra il Log): gli id e il riquadro che li contiene tutti. */
export interface SwapUnit {
  ids: string[];
  cell: Cell;
}

/** Il blocco `id` con quelli legati a lui (`linked`), come un'unica unita' da scambiare. */
export function swapUnit(cells: Record<string, Cell>, id: string, linked: Record<string, string> = {}): SwapUnit | null {
  const ids = [id, linked[id]].filter((k): k is string => k !== undefined && cells[k] !== undefined);
  if (!cells[id]) return null;
  const parts = ids.map((k) => cells[k]!);
  const x = Math.min(...parts.map((c) => c.x));
  const y = Math.min(...parts.map((c) => c.y));
  const w = Math.max(...parts.map((c) => c.x + c.w)) - x;
  const h = Math.max(...parts.map((c) => c.y + c.h)) - y;
  return { ids, cell: { x, y, w, h } };
}

/** Le unita' della stessa fascia di `id` (stessa altezza e stessa riga), da sinistra a destra: quelle con cui puo' scambiarsi. */
export function swapBand(cells: Record<string, Cell>, id: string, linked: Record<string, string> = {}): SwapUnit[] {
  const own = swapUnit(cells, id, linked);
  if (!own) return [];
  const seen = new Set<string>();
  const units: SwapUnit[] = [];
  for (const k of Object.keys(cells)) {
    if (seen.has(k)) continue;
    const u = swapUnit(cells, k, linked);
    if (!u) continue;
    u.ids.forEach((m) => seen.add(m));
    units.push(u);
  }
  return units.filter((u) => Math.abs(u.cell.y - own.cell.y) < 0.01 && Math.abs(u.cell.h - own.cell.h) < 0.01).sort((a, b) => a.cell.x - b.cell.x);
}

/** Scambia di posto due unita' vicine: le misure restano, ogni blocco di un'unita' si sposta insieme agli altri. */
export function swapCells(cells: Record<string, Cell>, a: SwapUnit, b: SwapUnit): Record<string, Cell> {
  const minX = Math.min(a.cell.x, b.cell.x);
  const maxEnd = Math.max(a.cell.x + a.cell.w, b.cell.x + b.cell.w);
  const [ax, bx] = a.cell.x < b.cell.x ? [maxEnd - a.cell.w, minX] : [minX, maxEnd - b.cell.w];
  const next = { ...cells };
  for (const [u, to] of [[a, ax], [b, bx]] as const) {
    const dx = to - u.cell.x;
    for (const k of u.ids) next[k] = { ...cells[k]!, x: cells[k]!.x + dx };
  }
  return next;
}

/** Una maniglia tra due gruppi di blocchi che si toccano lungo una linea (verticale: allarga e stringe; orizzontale: alza e abbassa). */
export interface Divider {
  key: string;
  axis: 'x' | 'y';
  /** La linea di confine in celle (colonne per `x`, righe per `y`). */
  line: number;
  /** Da dove a dove corre la maniglia lungo la linea, in celle. */
  from: number;
  to: number;
  /** I blocchi prima della linea (a sinistra o sopra) e dopo (a destra o sotto). */
  before: string[];
  after: string[];
}

/** Le righe minime di un blocco quando si sposta un divisore orizzontale (come il minimo di `arrange`). */
export const MIN_ROWS = 3;
/** Le colonne minime di un blocco quando si sposta un divisore verticale. */
export const MIN_COLS = 2;

/** Quanto (in celle) due bordi possono distare e contare come lo stesso confine: dopo che alcune schede sono nascoste i bordi non sono piu' quelli di partenza. */
const EDGE_TOL = 0.26;
/** Quanto (in celle) due schede devono avere in comune lungo il confine perche' ci sia una maniglia. */
const MIN_TOUCH = 0.5;

/**
 * Le maniglie per ridimensionare: una per ogni tratto di confine dove una scheda finisce e un'altra comincia (bordi uguali, o quasi, entro
 * un quarto di cella), anche se si sovrappongono solo in parte; le schede collegate da quei confini si muovono insieme. Con schede nascoste o
 * staccate le altre si allargano e i bordi non coincidono piu' con quelli di partenza: la maniglia c'e' lo stesso, e quanto si puo' spostare
 * lo decide `dividerRange` (minimi e schede vicine). `x`: confini verticali (si allarga a destra e a sinistra); `y`: confini orizzontali
 * (si alza e si abbassa, per esempio Cascata sotto Attivita' di banda e Log). I blocchi legati (RX e Log) non hanno maniglia tra loro: il loro
 * rapporto e' fisso.
 */
export function findDividers(cells: Record<string, Cell>, axis: 'x' | 'y', linked: Record<string, string> = {}): Divider[] {
  const list = Object.entries(cells);
  const pos = (c: Cell) => (axis === 'x' ? c.x : c.y);
  const size = (c: Cell) => (axis === 'x' ? c.w : c.h);
  const cross = (c: Cell) => (axis === 'x' ? c.y : c.x);
  const crossSize = (c: Cell) => (axis === 'x' ? c.h : c.w);
  // coppie (prima, dopo) con il bordo in comune e un tratto di contatto
  const pairs: Array<{ b: string; a: string; line: number; from: number; to: number }> = [];
  for (const [bi, bc] of list) {
    for (const [ai, ac] of list) {
      if (bi === ai || linked[bi] === ai || linked[ai] === bi) continue;
      const bEnd = pos(bc) + size(bc);
      if (Math.abs(pos(ac) - bEnd) > EDGE_TOL) continue;
      const from = Math.max(cross(bc), cross(ac));
      const to = Math.min(cross(bc) + crossSize(bc), cross(ac) + crossSize(ac));
      if (to - from < MIN_TOUCH - 0.01) continue;
      pairs.push({ b: bi, a: ai, line: (bEnd + pos(ac)) / 2, from, to });
    }
  }
  pairs.sort((p, q) => p.line - q.line);
  // confini alla stessa linea (entro la tolleranza)
  const bands: Array<typeof pairs> = [];
  for (const p of pairs) {
    const last = bands[bands.length - 1];
    if (last && p.line - last[0]!.line <= EDGE_TOL) last.push(p);
    else bands.push([p]);
  }
  const out: Divider[] = [];
  for (const band of bands) {
    // dentro la linea, le schede che si toccano formano un gruppo (una maniglia sola)
    const parent = new Map<string, string>();
    const find = (k: string): string => {
      let r = k;
      while (parent.get(r) !== r) r = parent.get(r)!;
      parent.set(k, r);
      return r;
    };
    for (const p of band) {
      for (const k of [`b${p.b}`, `a${p.a}`]) if (!parent.has(k)) parent.set(k, k);
      parent.set(find(`b${p.b}`), find(`a${p.a}`));
    }
    const groups = new Map<string, typeof pairs>();
    for (const p of band) groups.set(find(`b${p.b}`), [...(groups.get(find(`b${p.b}`)) ?? []), p]);
    for (const g of groups.values()) {
      const before = [...new Set(g.map((p) => p.b))];
      const after = [...new Set(g.map((p) => p.a))];
      // un blocco che sarebbe sia prima sia dopo la linea (misura quasi nulla) non si sposta
      if (before.some((id) => after.includes(id))) continue;
      const line = Math.round(((Math.max(...before.map((id) => pos(cells[id]!) + size(cells[id]!))) + Math.min(...after.map((id) => pos(cells[id]!)))) / 2) * 100) / 100;
      const from = Math.min(...g.map((p) => p.from));
      const to = Math.max(...g.map((p) => p.to));
      out.push({ key: `${axis}${line}|${from}`, axis, line, from, to, before, after });
    }
  }
  return out;
}

/** Sposta il divisore di `d` celle (positivo: a destra o in basso); i blocchi prima si allungano, quelli dopo si accorciano. I bordi sulla linea combaciano. */
export function moveDivider(cells: Record<string, Cell>, dv: Divider, d: number): Record<string, Cell> {
  const next = { ...cells };
  const at = dv.line + d;
  for (const id of dv.before) {
    const c = cells[id]!;
    next[id] = dv.axis === 'x' ? { ...c, w: at - c.x } : { ...c, h: at - c.y };
  }
  for (const id of dv.after) {
    const c = cells[id]!;
    next[id] = dv.axis === 'x' ? { ...c, x: at, w: c.x + c.w - at } : { ...c, y: at, h: c.y + c.h - at };
  }
  return next;
}

/**
 * Quanto puo' spostarsi il divisore (celle, negativo verso sinistra o l'alto): ogni blocco resta almeno della misura minima e nessun blocco
 * si sovrappone a una scheda vicina che non fa parte del gruppo (per esempio quando i bordi si sono spostati dopo aver nascosto una scheda).
 */
export function dividerRange(cells: Record<string, Cell>, dv: Divider): [number, number] {
  const min = dv.axis === 'x' ? MIN_COLS : MIN_ROWS;
  // misure vere dopo l'aggancio dei bordi alla linea
  const base = moveDivider(cells, dv, 0);
  const sz = (id: string) => (dv.axis === 'x' ? base[id]!.w : base[id]!.h);
  const lo = min - Math.min(...dv.before.map(sz));
  const hi = Math.min(...dv.after.map(sz)) - min;
  const moved = new Set([...dv.before, ...dv.after]);
  const others = Object.entries(cells).filter(([id]) => !moved.has(id)).map(([, c]) => c);
  const ok = (d: number) => {
    const next = moveDivider(cells, dv, d);
    return [...moved].every((id) => others.every((o) => !overlaps(next[id]!, o) || overlaps(cells[id]!, o)));
  };
  const reach = (limit: number, dir: 1 | -1): number => {
    let cur = 0;
    while (dir * (cur + dir * 0.25) <= dir * limit + 1e-9 && ok(cur + dir * 0.25)) cur += dir * 0.25;
    if (cur !== limit && Math.abs(limit - cur) < 0.25 && ok(limit)) cur = limit;
    return cur;
  };
  return [reach(Math.min(0, lo), -1), reach(Math.max(0, hi), 1)];
}

/** Altezza minima di una riga (px): sotto, la pagina scorre. */
export const MIN_ROW_PX = 14;

/** Le righe in cui si divide l'altezza della pagina: almeno 24, di piu' se un blocco arriva piu' in basso (le righe si stringono e la pagina non scorre). */
export function boardRows(cells: Record<string, Cell>): number {
  return Math.max(ROWS, Object.values(cells).reduce((m, c) => Math.max(m, c.y + c.h), 0));
}

/** L'altezza di una riga in px: l'altezza disponibile divisa per le righe, meno gli spazi (mai meno di 14 px: sotto, la pagina scorre). */
export function rowHeight(height: number, rows: number): number {
  return Math.max(MIN_ROW_PX, (height - GAP * (rows + 1)) / rows);
}

interface Props {
  cells: Record<string, Cell>;
  onChange(cells: Record<string, Cell>): void;
  /** Il contenuto di un blocco: `grip` va messo sulla barretta che si trascina. */
  render(id: string, grip: { onPointerDown(e: ReactPointerEvent<HTMLElement>): void }): ReactNode;
  /** Bloccata: i blocchi non si spostano e non si ridimensionano, restano dove sono. */
  locked?: boolean;
  /** Posizionamento libero: i blocchi non risalgono da soli per riempire i buchi, restano dove li lasci. */
  free?: boolean;
  /** Con la pagina bloccata: la barretta si trascina solo a destra e a sinistra e scambia di posto il blocco con il vicino della stessa altezza. */
  swap?: boolean;
  /** Blocchi legati che nello scambio si muovono insieme (in tutte e due le direzioni, per esempio `{ rx: 'log', log: 'rx' }`). */
  linked?: Record<string, string>;
}

/**
 * Dashboard a blocchi (secondo schermo): ogni blocco si trascina dalla sua barretta e si ridimensiona dall'angolo in basso a destra;
 * i blocchi si agganciano alla griglia e gli altri si spostano per fargli posto.
 */
export function GridBoard({ cells, onChange, render, locked = false, free = false, swap = false, linked }: Props) {
  const box = useRef<HTMLDivElement | null>(null);
  const [width, setWidth] = useState(1000);
  const [height, setHeight] = useState(700);
  const [live, setLive] = useState<Record<string, Cell> | null>(null);
  /** Le linee guida mostrate mentre si trascina: dove il bordo si e' agganciato a un'altra finestra o al bordo della pagina. */
  const [guides, setGuides] = useState<Array<{ axis: 'x' | 'y'; at: number }>>([]);
  /** Lo scambio a destra e a sinistra: il blocco che si sta trascinando segue il mouse (in px). */
  const [swapDrag, setSwapDrag] = useState<{ ids: string[]; dx: number } | null>(null);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const fit = () => {
      setWidth(el.clientWidth);
      setHeight(el.parentElement?.clientHeight ?? el.clientHeight);
    };
    fit();
    const ro = new ResizeObserver(fit);
    ro.observe(el);
    // anche il contenitore: se cambia lo spazio disponibile (il display in testata che si carica, la finestra che si alza o si abbassa, la scala
    // dell'interfaccia) le righe si rimisurano; prima restava lo spazio di prima e in fondo rimaneva una striscia vuota
    if (el.parentElement) ro.observe(el.parentElement);
    // all'apertura lo spazio sopra cambia ancora (display, caratteri, scala dell'interfaccia): si rimisura qualche volta dopo l'avvio
    const later = [60, 400, 1500].map((ms) => window.setTimeout(fit, ms));
    return () => {
      later.forEach((id) => window.clearTimeout(id));
      ro.disconnect();
    };
  }, []);
  const colW = (width - GAP * (COLS + 1)) / COLS;
  // altezza di una riga: la finestra divisa in ROWS righe (mai meno di 14 px, oltre si scorre)
  const shown = live ?? cells;
  // la riga e' 1/24 della finestra; se la disposizione salvata arriva piu' in basso le righe si stringono (misurate sulla disposizione salvata,
  // non su quella che si trascina) e la pagina combacia con la finestra senza scorrere
  const ROW = rowHeight(height, boardRows(cells));
  // la pagina scorre solo se le righe sono arrivate al minimo (finestra molto bassa): altrimenti combacia con la finestra e la rotellina sopra una scheda
  // non fa muovere tutte le schede di qualche pixel (arrotondamenti dello zoom: l altezza intera contro quella frazionaria)
  const scrolls = (height - GAP * (boardRows(cells) + 1)) / boardRows(cells) < MIN_ROW_PX;
  useEffect(() => {
    box.current?.parentElement?.classList.toggle('live-board--scroll', scrolls);
  }, [scrolls]);

  const track = (id: string, mode: 'move' | 'size') => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const start = { x: e.clientX, y: e.clientY };
    const from = cells[id];
    if (!from) return;
    let last = cells;
    let frame = 0;
    let latest: PointerEvent | null = null;
    const apply = () => {
      frame = 0;
      const ev = latest;
      if (!ev) return;
      const dx = (ev.clientX - start.x) / (colW + GAP);
      const dy = (ev.clientY - start.y) / (ROW + GAP);
      if (!free) {
        const next = mode === 'move' ? { ...from, x: from.x + Math.round(dx), y: Math.max(0, from.y + Math.round(dy)) } : { ...from, w: from.w + Math.round(dx), h: from.h + Math.round(dy) };
        last = arrange({ ...cells, [id]: next }, id, true);
        setLive(last);
        return;
      }
      // libero e preciso: i bordi si agganciano a quelli delle altre finestre e della pagina (con le linee guida), altrimenti a un quarto di cella
      const others = Object.entries(cells).filter(([k]) => k !== id).map(([, c]) => c);
      const thX = SNAP_PX / (colW + GAP);
      const thY = SNAP_PX / (ROW + GAP);
      const xEdges = [0, COLS, ...others.flatMap((o) => [o.x, o.x + o.w])];
      const yEdges = [0, ...others.flatMap((o) => [o.y, o.y + o.h])];
      const found: Array<{ axis: 'x' | 'y'; at: number }> = [];
      /** Il valore di `edge` agganciato al bordo piu' vicino (entro la soglia) oppure al quarto di cella; registra la guida. */
      const snapEdge = (edge: number, edges: number[], th: number, axis: 'x' | 'y'): { value: number; hit: boolean } => {
        let best = edge;
        let bestDistance = th;
        for (const c of edges) {
          const d = Math.abs(edge - c);
          if (d < bestDistance) {
            bestDistance = d;
            best = c;
          }
        }
        if (best !== edge) {
          found.push({ axis, at: best });
          return { value: best, hit: true };
        }
        return { value: Math.round(edge * 4) / 4, hit: false };
      };
      let next: Cell;
      if (mode === 'move') {
        let x = from.x + dx;
        let y = Math.max(0, from.y + dy);
        // si prova il bordo sinistro e poi quello destro: vince quello che si aggancia
        const left = snapEdge(x, xEdges, thX, 'x');
        if (left.hit) x = left.value;
        else {
          const right = snapEdge(x + from.w, xEdges, thX, 'x');
          x = right.hit ? right.value - from.w : left.value;
        }
        const top = snapEdge(y, yEdges, thY, 'y');
        if (top.hit) y = top.value;
        else {
          const bottom = snapEdge(y + from.h, yEdges, thY, 'y');
          y = bottom.hit ? bottom.value - from.h : top.value;
        }
        next = { ...from, x: Math.max(0, Math.min(COLS - from.w, x)), y: Math.max(0, y) };
      } else {
        const right = snapEdge(from.x + from.w + dx, xEdges, thX, 'x').value;
        const bottom = snapEdge(from.y + from.h + dy, yEdges, thY, 'y').value;
        next = { ...from, w: Math.max(2, right - from.x), h: Math.max(3, bottom - from.y) };
      }
      setGuides(found);
      last = arrange({ ...cells, [id]: next }, id, false);
      setLive(last);
    };
    const move = (ev: PointerEvent) => {
      latest = ev;
      if (!frame) frame = requestAnimationFrame(apply);
    };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      if (frame) cancelAnimationFrame(frame);
      apply();
      setLive(null);
      setGuides([]);
      // libero: `last` e' gia' sistemato con la finestra mossa ferma dove l'hai messa; risistemarlo senza di lei la rimetterebbe dove stava
      onChange(free ? last : arrange(last, undefined, true));
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  };

  /** Scambio a destra e a sinistra (pagina bloccata): le misure restano, cambiano solo i posti dei due blocchi vicini della stessa altezza. */
  const trackSwap = (id: string) => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const own = swapUnit(cells, id, linked);
    const rect = box.current?.getBoundingClientRect();
    if (!own || !rect) return;
    const startX = e.clientX;
    const band = swapBand(cells, id, linked);
    const index = band.findIndex((u) => u.ids.includes(id));
    const swapped = (other: SwapUnit): Record<string, Cell> => swapCells(cells, own, other);
    let target: SwapUnit | null = null;
    const pick = (ev: PointerEvent): SwapUnit | null => {
      const gx = (ev.clientX - rect.left - GAP) / (colW + GAP);
      const right = band[index + 1];
      const left = band[index - 1];
      if (right && gx > right.cell.x + right.cell.w * 0.3) return right;
      if (left && gx < left.cell.x + left.cell.w * 0.7) return left;
      return null;
    };
    const move = (ev: PointerEvent) => {
      target = pick(ev);
      const preview = target ? swapped(target) : null;
      setLive(preview);
      const shiftX = preview ? (preview[id]!.x - cells[id]!.x) * (colW + GAP) : 0;
      setSwapDrag({ ids: own.ids, dx: ev.clientX - startX - shiftX });
    };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      setLive(null);
      setSwapDrag(null);
      if (target) onChange(swapped(target));
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  };

  const dividers = findDividers(shown, 'x', linked).concat(findDividers(shown, 'y', linked));
  const trackDivider = (dv: Divider) => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0) return;
    e.preventDefault();
    const start = cells;
    if (![...dv.before, ...dv.after].every((id) => start[id])) return;
    const startPos = dv.axis === 'x' ? e.clientX : e.clientY;
    let next: Record<string, Cell> = cells;
    // ogni blocco resta largo almeno 2 colonne e alto almeno 3 righe
    const [lo, hi] = dividerRange(start, dv);
    const step = dv.axis === 'x' ? colW + GAP : ROW + GAP;
    const move = (ev: PointerEvent) => {
      const raw = ((dv.axis === 'x' ? ev.clientX : ev.clientY) - startPos) / step;
      // a quarti di colonna o di riga
      const d = Math.max(lo, Math.min(hi, Math.round(raw * 4) / 4));
      next = moveDivider(start, dv, d);
      setLive(next);
    };
    const stop = () => {
      window.removeEventListener('pointermove', move);
      window.removeEventListener('pointerup', stop);
      setLive(null);
      if (next !== cells) onChange(next);
    };
    window.addEventListener('pointermove', move);
    window.addEventListener('pointerup', stop);
  };

  // il contenuto di ogni blocco si ridisegna solo quando cambia qualcosa di vero (dati, misure salvate): non a ogni fotogramma del trascinamento
  // eslint-disable-next-line react-hooks/exhaustive-deps
  const nodes = useMemo(() => Object.fromEntries(Object.keys(cells).map((id) => [id, render(id, { onPointerDown: locked ? (swap ? trackSwap(id) : () => undefined) : track(id, 'move') })])), [cells, render, locked, free, swap, linked, colW, ROW, onChange]);
  const bottom = Object.values(shown).reduce((m, c) => Math.max(m, c.y + c.h), 0);
  return (
    <div ref={box} className={`grid-board${live ? ' grid-board--moving' : ''}`} style={{ height: Math.floor(bottom * (ROW + GAP) + GAP) }}>
      {guides.map((g, i) => (
        <div
          key={`${g.axis}${i}`}
          className={`grid-guide grid-guide--${g.axis}`}
          style={g.axis === 'x' ? { left: GAP + g.at * (colW + GAP) - GAP / 2 } : { top: GAP + g.at * (ROW + GAP) - GAP / 2 }}
          aria-hidden="true"
        />
      ))}
      {Object.entries(shown).map(([id, c]) => (
        <div
          key={id}
          className="grid-block"
          style={{ left: GAP + c.x * (colW + GAP), top: GAP + c.y * (ROW + GAP), width: c.w * (colW + GAP) - GAP, height: c.h * (ROW + GAP) - GAP, ...(swapDrag?.ids.includes(id) ? { transform: `translateX(${swapDrag.dx}px)`, zIndex: 40, transition: 'none' } : null) }}
        >
          {nodes[id] ?? render(id, { onPointerDown: locked ? () => undefined : track(id, 'move') })}
          {locked ? null : <div className="grid-resize" onPointerDown={track(id, 'size')} aria-hidden="true" />}
        </div>
      ))}
      {swap
        ? dividers.map((dv) => (
            <div
              key={dv.key}
              className={`grid-divider grid-divider--${dv.axis === 'x' ? 'v' : 'h'}`}
              // una sola maniglia per tutto il tratto: muove insieme i blocchi delle due parti
              style={
                dv.axis === 'x'
                  ? { left: GAP + dv.line * (colW + GAP) - GAP / 2 - 3, top: GAP + dv.from * (ROW + GAP), height: (dv.to - dv.from) * (ROW + GAP) - GAP }
                  : { top: GAP + dv.line * (ROW + GAP) - GAP / 2 - 5, left: GAP + dv.from * (colW + GAP), width: (dv.to - dv.from) * (colW + GAP) - GAP }
              }
              onPointerDown={trackDivider(dv)}
              title={dv.axis === 'x' ? '↔' : '↕'}
              aria-hidden="true"
            />
          ))
        : null}
    </div>
  );
}
