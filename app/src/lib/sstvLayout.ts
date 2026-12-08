// Disposizione a mano dei riquadri della ricezione SSTV (immagine e sintonia): archivio nel browser e logica di griglia.
// Le funzioni sono pure (nessun DOM): `components/sstv/Movable.tsx` misura i rettangoli e li passa qui. Tutto in pixel CSS.
// Regole, come nella dashboard di Zabbix: passi di griglia, aggancio ai bordi dei vicini, mai fuori dall'area utile, mai sovrapposti.

/** Disposizione scelta a mano dei riquadri della ricezione: larghezza (px) e spostamento (px) di ognuno dal suo posto naturale; manca = misura di fabbrica. */
export type SstvLayout = Partial<Record<'imgW' | 'imgX' | 'imgY' | 'tuneW' | 'tuneX' | 'tuneY', number>>;
export type PanelId = 'img' | 'tune';

export const LAYOUT_KEY = 'aurora.sstv.layout';
/** Passo della griglia (px): posizioni e larghezze si fermano ai multipli, contando dall'angolo in alto a sinistra dell'area utile. */
export const GRID = 8;
/** Distanza (px) entro cui un bordo si aggancia a quello di un vicino. */
export const SNAP = 10;
export const MIN_W = 224;
export const MAX_W = 1600;
export const MAX_MOVE = 1200;
const KEYS = ['imgW', 'imgX', 'imgY', 'tuneW', 'tuneX', 'tuneY'] as const;

export function loadLayout(): SstvLayout {
  try {
    const raw = JSON.parse(window.localStorage.getItem(LAYOUT_KEY) ?? '{}') as Record<string, unknown>;
    const out: SstvLayout = {};
    for (const k of KEYS) {
      const v = raw[k];
      if (typeof v === 'number' && Number.isFinite(v)) out[k] = v;
    }
    return out;
  } catch {
    return {};
  }
}

export function saveLayout(l: SstvLayout): void {
  try {
    // anche vuota si scrive (non si toglie la chiave): le preferenze si copiano sul server solo se cambiano per scrittura
    window.localStorage.setItem(LAYOUT_KEY, JSON.stringify(l));
  } catch {
    // senza archivio la disposizione vale solo finche' la pagina e' aperta
  }
}

export function sameLayout(a: SstvLayout, b: SstvLayout): boolean {
  return KEYS.every((k) => a[k] === b[k]);
}

export interface Rect {
  x: number;
  y: number;
  w: number;
  h: number;
}

const EPS = 1;
export const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));
const usable = (r: Rect) => r.w > 0 && r.h > 0;

/** Il multiplo della griglia piu' vicino, contando da `origin`. */
export function snapToGrid(v: number, origin = 0, cell = GRID): number {
  return origin + Math.round((v - origin) / cell) * cell;
}

/** Due rettangoli si sovrappongono (toccarsi o sfiorarsi di un pixel non conta). */
export function overlaps(a: Rect, b: Rect): boolean {
  return a.x < b.x + b.w - EPS && b.x < a.x + a.w - EPS && a.y < b.y + b.h - EPS && b.y < a.y + a.h - EPS;
}

export function isInside(r: Rect, bounds: Rect): boolean {
  return r.x >= bounds.x - EPS && r.y >= bounds.y - EPS && r.x + r.w <= bounds.x + bounds.w + EPS && r.y + r.h <= bounds.y + bounds.h + EPS;
}

/** Riporta il rettangolo dentro l'area; se e' piu' grande dell'area sta con l'angolo in alto a sinistra. */
export function clampInto(r: Rect, bounds: Rect): Rect {
  const x = Math.max(bounds.x, Math.min(r.x, bounds.x + bounds.w - r.w));
  const y = Math.max(bounds.y, Math.min(r.y, bounds.y + bounds.h - r.h));
  return { ...r, x, y };
}

/** Il rettangolo e' un posto valido: dentro l'area e senza toccare gli ostacoli. */
export function isValidSpot(r: Rect, bounds: Rect, obstacles: Rect[]): boolean {
  return isInside(r, bounds) && !obstacles.some((o) => usable(o) && overlaps(r, o));
}

/** Uno spostamento su un asse: l'aggancio piu' vicino entro SNAP, altrimenti il passo di griglia. */
function snapAxis(pos: number, size: number, lo: number, hi: number, spans: Array<[number, number]>, gap: number): number {
  const end = pos + size;
  const deltas: number[] = [lo - pos, hi - end];
  for (const [a, b] of spans) {
    deltas.push(a - pos, b - end, b + gap - pos, a - gap - end, b - pos, a - end);
  }
  let best: number | null = null;
  for (const d of deltas) {
    if (Math.abs(d) <= SNAP && (best === null || Math.abs(d) < Math.abs(best))) best = d;
  }
  return pos + (best ?? snapToGrid(pos, lo) - pos);
}

/**
 * La posizione agganciata: ogni asse si allinea al bordo piu' vicino (dell'area, degli altri riquadri, del menu: stesso bordo, oppure accanto
 * a distanza `gap`) se entro SNAP, altrimenti va al passo di griglia. Il risultato e' sempre dentro l'area.
 */
export function snapPosition(r: Rect, targets: Rect[], bounds: Rect, gap: number): Rect {
  const live = targets.filter(usable);
  const x = snapAxis(r.x, r.w, bounds.x, bounds.x + bounds.w, live.map((t): [number, number] => [t.x, t.x + t.w]), gap);
  const y = snapAxis(r.y, r.h, bounds.y, bounds.y + bounds.h, live.map((t): [number, number] => [t.y, t.y + t.h]), gap);
  return clampInto({ ...r, x, y }, bounds);
}

export interface PlaceContext {
  bounds: Rect;
  /** Dove il riquadro non puo' stare (altri riquadri, riga di stato, scheda a destra, menu). */
  obstacles: Rect[];
  /** Bordi a cui agganciarsi (di solito gli stessi ostacoli). */
  targets: Rect[];
  gap: number;
  /** Dove tornare se non c'e' nessun posto libero. */
  fallback: Rect;
}

/**
 * Dove si ferma un riquadro lasciato in `desired`: agganciato alla griglia e ai vicini, dentro l'area; se cosi' sta sopra un ostacolo va nel posto
 * libero agganciato piu' vicino (a filo di un ostacolo, dell'area o del punto di rilascio); se non ce n'e' torna al `fallback`.
 * `ok` dice se il posto trovato e' valido (false = tornato al fallback e anche quello non e' valido).
 */
export function placeRect(desired: Rect, ctx: PlaceContext): { rect: Rect; ok: boolean } {
  const { bounds, obstacles, gap } = ctx;
  const snapped = snapPosition(desired, ctx.targets, bounds, gap);
  if (isValidSpot(snapped, bounds, obstacles)) return { rect: snapped, ok: true };
  const live = obstacles.filter(usable);
  const xs = new Set<number>([snapped.x, bounds.x, bounds.x + bounds.w - desired.w]);
  const ys = new Set<number>([snapped.y, bounds.y, bounds.y + bounds.h - desired.h]);
  for (const o of live) {
    xs.add(o.x + o.w + gap).add(o.x - desired.w - gap).add(o.x).add(o.x + o.w - desired.w);
    ys.add(o.y + o.h + gap).add(o.y - desired.h - gap).add(o.y).add(o.y + o.h - desired.h);
  }
  let best: Rect | null = null;
  let bestD = Infinity;
  for (const x of xs) {
    for (const y of ys) {
      const c = { ...desired, x, y };
      if (!isValidSpot(c, bounds, obstacles)) continue;
      const d = (x - desired.x) ** 2 + (y - desired.y) ** 2;
      if (d < bestD) {
        bestD = d;
        best = c;
      }
    }
  }
  if (best) return { rect: best, ok: true };
  return { rect: ctx.fallback, ok: isValidSpot(ctx.fallback, bounds, obstacles) };
}

/**
 * La larghezza che un riquadro prende trascinando il bordo destro: si aggancia alla stessa larghezza di un vicino o al suo bordo
 * (anche del bordo dell'area) se entro SNAP, altrimenti al passo di griglia; sempre tra MIN_W e `maxW`.
 */
export function snapWidth(rect: Rect, desiredW: number, targets: Rect[], bounds: Rect, gap: number, maxW: number): number {
  const right = rect.x + desiredW;
  const deltas: number[] = [bounds.x + bounds.w - right];
  for (const t of targets.filter(usable)) deltas.push(t.w - desiredW, t.x + t.w - right, t.x - gap - right, t.x - right);
  let best: number | null = null;
  for (const d of deltas) {
    if (Math.abs(d) <= SNAP && (best === null || Math.abs(d) < Math.abs(best))) best = d;
  }
  const w = best !== null ? desiredW + best : snapToGrid(desiredW);
  return Math.round(clamp(w, MIN_W, Math.max(MIN_W, maxW)));
}

/** Restringe la larghezza a passi di griglia finche' `valid` la accetta; se nessuna va torna `fallback`. */
export function fitWidth(w: number, valid: (w: number) => boolean, fallback: number): number {
  for (let v = w; v >= MIN_W; v -= GRID) {
    if (valid(v)) return v;
  }
  return fallback;
}

/** Quanto puo' essere larga l'immagine perche' resti dentro l'area la colonna intera (immagine + sintonia + riga di stato) e la scheda a destra. */
export function maxImageWidth(args: { bounds: Rect; gap: number; asideW: number; belowH: number; ratio: number }): number {
  const { bounds, gap, asideW, belowH, ratio } = args;
  const byWidth = bounds.w - asideW - gap;
  const byHeight = ratio > 0 ? (bounds.h - belowH) / ratio : MAX_W;
  return Math.floor(clamp(Math.min(byWidth, byHeight), MIN_W, MAX_W) / GRID) * GRID;
}

export interface GridItem {
  /** Dove sta ora (con lo spostamento applicato). */
  cur: Rect;
  /** Dove starebbe senza spostamento (posto naturale del flusso). */
  nat: Rect;
  /** Altezza / larghezza quando l'altezza segue la larghezza (immagine); manca = altezza fissa. */
  ratio?: number;
  /** Larghezza non regolabile (immagine a dimensione reale). */
  fixedSize?: boolean;
}

export interface GridGeo {
  bounds: Rect;
  gap: number;
  /** Cose che non si spostano: riga di stato, scheda e log a destra, menu. */
  fixed: Rect[];
  /** Altezza della sintonia e della riga di stato sotto l'immagine (per il tetto alla larghezza dell'immagine). */
  belowH: number;
  asideW: number;
  img?: GridItem;
  tune?: GridItem;
}

const PANELS: PanelId[] = ['img', 'tune'];
const key = (id: PanelId, c: 'W' | 'X' | 'Y') => `${id}${c}` as keyof SstvLayout;

/**
 * La disposizione da mostrare: quella salvata, «ripulita» (agganciata alla griglia, riportata dentro l'area, tolta dalle sovrapposizioni).
 * Non tocca quel che e' salvato: la restituisce soltanto, cosi' se la finestra torna larga la disposizione dell'utente torna com'era.
 * Un riquadro senza misure salvate non si tocca. Le larghezze fisse (dimensione reale) restano quelle del flusso.
 */
export function normalizeLayout(raw: SstvLayout, geo: GridGeo): SstvLayout {
  const out: SstvLayout = {};
  const placed: Partial<Record<PanelId, Rect>> = {};
  for (const id of PANELS) {
    const w0 = raw[key(id, 'W')];
    const x0 = raw[key(id, 'X')];
    const y0 = raw[key(id, 'Y')];
    if (w0 === undefined && x0 === undefined && y0 === undefined) continue;
    const it = geo[id];
    if (!it || !usable(it.cur) || !usable(geo.bounds)) {
      // niente misure (vista nascosta, prova senza layout): resta com'e'
      for (const c of ['W', 'X', 'Y'] as const) {
        const v = raw[key(id, c)];
        if (v !== undefined) out[key(id, c)] = v;
      }
      continue;
    }
    let w = it.nat.w;
    if (w0 !== undefined && !it.fixedSize) {
      const cap = id === 'img' && it.ratio ? maxImageWidth({ bounds: geo.bounds, gap: geo.gap, asideW: geo.asideW, belowH: geo.belowH, ratio: it.ratio }) : geo.bounds.w;
      w = Math.round(clamp(snapToGrid(w0), MIN_W, Math.max(MIN_W, Math.min(MAX_W, cap))));
      out[key(id, 'W')] = w;
    }
    const h = it.ratio ? w * it.ratio : it.nat.h;
    if (x0 !== undefined || y0 !== undefined) {
      const other = id === 'img' ? 'tune' : 'img';
      const o = placed[other] ?? geo[other]?.cur;
      const obstacles = [...geo.fixed, ...(o ? [o] : [])];
      const desired: Rect = { x: it.nat.x + (x0 ?? 0), y: it.nat.y + (y0 ?? 0), w, h };
      const res = placeRect(desired, { bounds: geo.bounds, obstacles, targets: obstacles, gap: geo.gap, fallback: { ...it.nat, w, h } });
      placed[id] = res.rect;
      out[key(id, 'X')] = Math.round(res.rect.x - it.nat.x);
      out[key(id, 'Y')] = Math.round(res.rect.y - it.nat.y);
    } else {
      placed[id] = { x: it.cur.x, y: it.cur.y, w, h };
    }
  }
  return out;
}

/** Tutti i riquadri stanno dentro l'area e nessuno ne tocca un altro o un ostacolo fisso. */
export function layoutValid(rects: Array<Rect | undefined>, bounds: Rect, fixed: Rect[]): boolean {
  const live = rects.filter((r): r is Rect => r !== undefined && usable(r));
  for (const [i, a] of live.entries()) {
    if (!isValidSpot(a, bounds, fixed)) return false;
    for (const b of live.slice(i + 1)) if (overlaps(a, b)) return false;
  }
  return true;
}
