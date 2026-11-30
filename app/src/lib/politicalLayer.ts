/**
 * Livello Leaflet della carta politica: un solo canvas nel pannello delle tessere (`tilePane`), cosi' vale anche la regolazione di
 * luminosita' che l'interfaccia applica a quel pannello. I dati (Natural Earth, pacchetto `world-atlas`) si caricano a richiesta con
 * `import()` dinamici (pezzi separati del programma, nessuna chiamata di rete): prima quelli a 1:50 milioni, poi, da zoom 5, quelli a
 * 1:10 milioni; lo scambio avviene quando sono pronti, con gli stessi colori (vedi `prepareWorld`), quindi senza scatti.
 *
 * Prestazioni: il canvas e' piu' grande della vista (15% in piu' per lato, come i renderer di Leaflet); mentre si trascina
 * la mappa si sposta con il pannello e non si ridisegna niente. Si ridisegna solo a fine movimento, al cambio di zoom (al massimo
 * una volta per fotogramma) e al ridimensionamento. A ogni disegno si scartano i paesi e le linee fuori vista (riquadri) e i punti
 * piu' vicini di mezzo pixel al precedente, cosi' anche i dati a 1:10 milioni restano leggeri.
 */
import * as L from 'leaflet';
import type { Topology } from 'topojson-specification';
import { HIRES_ZOOM, LABEL_MIN_ZOOM, type LabelCandidate, type PreparedLine, type PreparedWorld, estimateTextWidth, lineWidths, politicalPalette, prepareWorld, selectLabels } from './politicalMap';

const COLORS = 8;
/** Canvas un po' piu' grande della vista (15% per lato, come i renderer di Leaflet): trascinando non si vede subito il bordo. */
const PAD = 0.15;
const FONT = 'system-ui, "Segoe UI", Roboto, Arial, sans-serif';

let low: Promise<PreparedWorld> | null = null;
let high: Promise<PreparedWorld> | null = null;

/** Carta a 1:50 milioni, preparata una volta sola per tutte le mappe aperte. */
function loadLow(): Promise<PreparedWorld> {
  low ??= import('world-atlas/countries-50m.json').then((m) => prepareWorld(m.default as unknown as Topology, COLORS));
  return low;
}

/** Carta a 1:10 milioni, con i colori presi dalla 1:50 milioni per nome (cosi' i paesi non cambiano colore allo scambio). */
function loadHigh(): Promise<PreparedWorld> {
  high ??= Promise.all([loadLow(), import('world-atlas/countries-10m.json')]).then(([lo, m]) => {
    const preset = new Map(lo.countries.map((c) => [c.name, c.color]));
    const topo = m.default as unknown as Topology;
    return prepareWorld(topo, COLORS, preset);
  });
  return high;
}

export interface PoliticalLayerOptions extends L.LayerOptions {
  dark?: boolean;
  /** Ripete il mondo ai lati (mappe che si spostano oltre ±180°); senza, il mondo si disegna una volta sola. */
  wrap?: boolean;
}

export class PoliticalLayer extends L.Layer {
  declare options: PoliticalLayerOptions;
  private canvas: HTMLCanvasElement | null = null;
  private lo: PreparedWorld | null = null;
  private hi: PreparedWorld | null = null;
  private raf = 0;

  constructor(options: PoliticalLayerOptions = {}) {
    // nel pannello delle tessere (L.Layer andrebbe in `overlayPane`, sopra la notte e i quadrati, e la luminosita' non varrebbe)
    const opts = { ...options, pane: 'tilePane' };
    super(opts);
    L.setOptions(this, opts);
  }

  override getEvents(): Record<string, L.LeafletEventHandlerFn> {
    return { moveend: this.schedule, zoom: this.schedule, viewreset: this.schedule, resize: this.schedule };
  }

  override onAdd(map: L.Map): this {
    const canvas = L.DomUtil.create('canvas', 'leaflet-political-layer');
    canvas.style.position = 'absolute';
    canvas.style.pointerEvents = 'none';
    this.getPane()?.appendChild(canvas);
    this.canvas = canvas;
    void loadLow().then((w) => {
      this.lo = w;
      this.schedule();
    });
    this.maybeHigh(map.getZoom());
    this.draw();
    return this;
  }

  override onRemove(): this {
    if (this.raf) window.cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.canvas?.remove();
    this.canvas = null;
    return this;
  }

  /** Ridisegno al prossimo fotogramma (piu' richieste nello stesso fotogramma valgono una). */
  private schedule = (): void => {
    if (this.raf || !this.canvas) return;
    this.raf = window.requestAnimationFrame(() => {
      this.raf = 0;
      this.draw();
    });
  };

  /** I dati fini si chiedono gia' da zoom 4, cosi' a zoom 5 sono di solito pronti. */
  private maybeHigh(zoom: number): void {
    if (this.hi || zoom < HIRES_ZOOM - 1) return;
    void loadHigh().then((w) => {
      this.hi = w;
      this.schedule();
    });
  }

  private draw(): void {
    const map = this._map as L.Map | undefined;
    const canvas = this.canvas;
    if (!map || !canvas) return;
    const zoom = map.getZoom();
    this.maybeHigh(zoom);
    const size = map.getSize();
    // schermi ad alta densita': fino a 2 pixel veri per pixel, oltre il canvas diventerebbe troppo grande da riempire a ogni fotogramma
    const ratio = Math.min(2, window.devicePixelRatio || 1);
    const w = Math.round(size.x * (1 + 2 * PAD));
    const h = Math.round(size.y * (1 + 2 * PAD));
    // angolo del canvas in coordinate del livello, come L.Renderer
    const topLeft = map.containerPointToLayerPoint([-size.x * PAD, -size.y * PAD]).round();
    L.DomUtil.setPosition(canvas, topLeft);
    if (canvas.width !== Math.round(w * ratio) || canvas.height !== Math.round(h * ratio)) {
      canvas.width = Math.round(w * ratio);
      canvas.height = Math.round(h * ratio);
      canvas.style.width = `${w}px`;
      canvas.style.height = `${h}px`;
    }
    const ctx = canvas.getContext('2d');
    if (!ctx) return;
    const pal = politicalPalette(!!this.options.dark);
    ctx.setTransform(ratio, 0, 0, ratio, 0, 0);
    ctx.clearRect(0, 0, w, h);

    // pixel del mondo: x = u·S, con S = 256·2^zoom (la scala di EPSG:3857 in Leaflet); sul canvas si toglie l'origine dei pixel
    // della mappa e l'angolo del canvas
    const S = map.options.crs?.scale(zoom) ?? 256 * 2 ** zoom;
    const origin = map.getPixelOrigin();
    const ox = -origin.x - topLeft.x;
    const oy = -origin.y - topLeft.y;
    // copie del mondo: una sola senza `wrap`, altrimenti quelle che cadono nel canvas
    const copies: number[] = [];
    if (this.options.wrap) {
      const k0 = Math.floor(-ox / S);
      const k1 = Math.floor((w - ox) / S);
      for (let k = k0; k <= k1; k++) copies.push(k);
    } else copies.push(0);

    // mare: solo dentro il mondo (fuori resta il colore di fondo della mappa)
    ctx.fillStyle = pal.ocean;
    for (const k of copies) ctx.fillRect(ox + k * S, oy, S, S);

    const world = (zoom >= HIRES_ZOOM && this.hi) || this.lo;
    if (!world) return;
    const lw = lineWidths(zoom);
    // mezzo pixel: i punti piu' vicini al precedente non cambiano il disegno
    const minStep = 0.5 / S;
    const candidates: LabelCandidate[] = [];
    for (const k of copies) {
      const dx = ox + k * S;
      // vista in coordinate normalizzate, per scartare cio' che e' fuori
      const vx0 = -dx / S;
      const vx1 = (w - dx) / S;
      const vy0 = -oy / S;
      const vy1 = (h - oy) / S;
      const visible = (b: readonly number[]) => b[2]! >= vx0 && b[0]! <= vx1 && b[3]! >= vy0 && b[1]! <= vy1;

      // riquadri dei paesi, un percorso per colore (8 riempimenti in tutto)
      const paths = Array.from({ length: COLORS }, () => new Path2D());
      for (const c of world.countries) {
        if (!visible(c.bbox)) continue;
        const p = paths[c.color % COLORS]!;
        for (const r of c.rings) traceRing(p, r, S, dx, oy, minStep);
        if (zoom >= LABEL_MIN_ZOOM) candidates.push({ name: c.name, x: c.labelX * S + dx, y: c.labelY * S + oy, w: c.labelW * S, h: c.labelH * S });
      }
      paths.forEach((p, i) => {
        ctx.fillStyle = pal.lands[i]!;
        ctx.fill(p, 'evenodd');
      });
      ctx.lineJoin = 'round';
      ctx.lineCap = 'round';
      strokeLines(ctx, world.borders, visible, S, dx, oy, minStep, pal.border, lw.border);
      strokeLines(ctx, world.coast, visible, S, dx, oy, minStep, pal.coast, lw.coast);
    }

    // nomi: solo quelli con il punto dentro la vista vera (non nel margine del canvas), i piu' grandi prima, senza sovrapporsi
    if (candidates.length) {
      const sx0 = size.x * PAD;
      const sy0 = size.y * PAD;
      const inView = candidates.filter((c) => c.x >= sx0 && c.x <= sx0 + size.x && c.y >= sy0 && c.y <= sy0 + size.y);
      const measure = (text: string, px: number) => {
        ctx.font = `600 ${px}px ${FONT}`;
        const m = ctx.measureText(text).width;
        return m > 0 ? m : estimateTextWidth(text, px);
      };
      const labels = selectLabels(inView, zoom, measure);
      ctx.textAlign = 'center';
      ctx.textBaseline = 'middle';
      ctx.lineJoin = 'round';
      for (const l of labels) {
        ctx.font = `600 ${l.size}px ${FONT}`;
        ctx.lineWidth = 3;
        ctx.strokeStyle = pal.halo;
        ctx.strokeText(l.name, l.x, l.y);
        ctx.fillStyle = pal.text;
        ctx.fillText(l.name, l.x, l.y);
      }
    }
  }
}

/** Un anello nel percorso, in pixel del canvas, saltando i punti piu' vicini di `minStep` (in unita' normalizzate) al precedente. */
function traceRing(p: Path2D, r: Float64Array, S: number, dx: number, dy: number, minStep: number): void {
  let lx = r[0]!;
  let ly = r[1]!;
  p.moveTo(lx * S + dx, ly * S + dy);
  const n = r.length;
  for (let k = 2; k < n; k += 2) {
    const x = r[k]!;
    const y = r[k + 1]!;
    if (k < n - 2 && Math.abs(x - lx) < minStep && Math.abs(y - ly) < minStep) continue;
    p.lineTo(x * S + dx, y * S + dy);
    lx = x;
    ly = y;
  }
  p.closePath();
}

function strokeLines(ctx: CanvasRenderingContext2D, lines: readonly PreparedLine[], visible: (b: readonly number[]) => boolean, S: number, dx: number, dy: number, minStep: number, color: string, width: number): void {
  ctx.beginPath();
  for (const line of lines) {
    if (!visible(line.bbox)) continue;
    const r = line.points;
    let lx = r[0]!;
    let ly = r[1]!;
    ctx.moveTo(lx * S + dx, ly * S + dy);
    const n = r.length;
    for (let k = 2; k < n; k += 2) {
      const x = r[k]!;
      const y = r[k + 1]!;
      if (k < n - 2 && Math.abs(x - lx) < minStep && Math.abs(y - ly) < minStep) continue;
      ctx.lineTo(x * S + dx, y * S + dy);
      lx = x;
      ly = y;
    }
  }
  ctx.strokeStyle = color;
  ctx.lineWidth = width;
  ctx.stroke();
}
