import type { WaterfallBackend } from './backend';
import { LUT_SIZE, jtdxPaletteLut } from './colormap';
import { sharedRing } from './ring';
import { Y_MIN, Y_PER_DB } from './jtdxRow';
import { JTDX_PALETTES, DEFAULT_PALETTE } from './wfPalettes';
import { RowClock } from './smooth';
import { WATERFALL_HEIGHT, WATERFALL_WIDTH, rowsPerPixel, toneUniform } from './webgl2';

/** Verde e giallo delle righe di periodo, gia' impacchettati come pixel RGBA (ordine dei byte little-endian). */
const GREEN = 0xff00ff00;
const YELLOW = 0xff00ffff;

/**
 * Per ogni colonna del canvas i quattro canali della texture da mediare: gli stessi punti del frammento di `webgl2.ts`
 * (u - 0,375 w ... u + 0,375 w), con filtro NEAREST e bordo bloccato.
 */
export function columnTaps(widthPx: number, textureWidth = WATERFALL_WIDTH): Int32Array {
  const taps = new Int32Array(widthPx * 4);
  const w = 1 / widthPx;
  const offsets = [-0.375, -0.125, 0.125, 0.375];
  for (let x = 0; x < widthPx; x++) {
    const u = (x + 0.5) / widthPx;
    for (let k = 0; k < 4; k++) {
      const t = Math.floor((u + offsets[k]! * w) * textureWidth);
      taps[x * 4 + k] = Math.min(textureWidth - 1, Math.max(0, t));
    }
  }
  return taps;
}

/**
 * Il colore per ogni somma dei quattro byte (0...1020), come lo shader: livello `y` medio, `indice = a * y + b` tenuto in
 * 0-254, colore della tavolozza da 256 voci.
 */
export function colorsBySum(lut: Uint8Array, tone: [number, number]): Uint32Array {
  const out = new Uint32Array(4 * 255 + 1);
  for (let sum = 0; sum < out.length; sum++) {
    const y = sum / (4 * Y_PER_DB) + Y_MIN;
    const idx = Math.min(254, Math.max(0, Math.trunc(tone[0] * y + tone[1])));
    const r = lut[idx * 4] ?? 0;
    const g = lut[idx * 4 + 1] ?? 0;
    const b = lut[idx * 4 + 2] ?? 0;
    out[sum] = ((255 << 24) | (b << 16) | (g << 8) | r) >>> 0;
  }
  return out;
}

/** Riga dell'anello mostrata dalla riga di pixel `y` (centro del pixel), come `coord` e `fract(coord / u_h)` dello shader. */
export function ringRowAt(y: number, head: number, frac: number, rpp: number, ringHeight = WATERFALL_HEIGHT): number {
  const coord = Math.min(head - (y + 0.5) * rpp + frac, head - 0.5);
  const r = Math.floor(coord) % ringHeight;
  return r < 0 ? r + ringHeight : r;
}

/**
 * Renderer di ripiego senza scheda grafica (Canvas 2D): la stessa cascata di WebGL2, calcolata dal processore. Si usa quando
 * WebGPU e WebGL2 non ci sono o il driver perde il contesto di continuo (#182: processo grafico di WebView2 in lista nera).
 * L'immagine si ricalcola solo quando cambia quale riga dell'anello cade su ogni riga di pixel (con una riga per pixel una o
 * due volte per riga arrivata), o quando cambiano dati, tavolozza, tono o misura; da ferma non lavora.
 */
export class Canvas2dWaterfall implements WaterfallBackend {
  readonly kind = 'canvas2d' as const;
  private canvas!: HTMLCanvasElement;
  private ctx: CanvasRenderingContext2D | null = null;
  private image: ImageData | null = null;
  private pixels: Uint32Array | null = null;
  private taps: Int32Array = new Int32Array(0);
  private rowMap: Int32Array = new Int32Array(0);
  private lut: Uint8Array = jtdxPaletteLut(JTDX_PALETTES[DEFAULT_PALETTE]!);
  private tone: [number, number] = toneUniform(0, 0);
  private colors: Uint32Array = colorsBySum(this.lut, this.tone);
  private dirty = true;
  private readonly clock = new RowClock();
  private raf = 0;
  private readonly ring = sharedRing(WATERFALL_WIDTH, WATERFALL_HEIGHT);

  async init(canvas: HTMLCanvasElement): Promise<void> {
    const ctx = canvas.getContext('2d', { alpha: false });
    if (!ctx) throw new Error('Canvas 2D non disponibile');
    this.canvas = canvas;
    this.ctx = ctx;
    this.allocate();
    this.schedule();
  }

  pushRow(row: Uint8Array, flag: 0 | 1 | 2 = 0): void {
    if (this.ring.push(row, flag) < 0 || !this.ctx) return;
    this.clock.push(performance.now());
    this.dirty = true;
    this.schedule();
  }

  setTone(gain: number, zero: number): void {
    this.tone = toneUniform(gain, zero);
    this.colors = colorsBySum(this.lut, this.tone);
    this.dirty = true;
    this.schedule();
  }

  setPalette(lut: Uint8Array): void {
    this.lut = lut.slice(0, LUT_SIZE * 4);
    this.colors = colorsBySum(this.lut, this.tone);
    this.dirty = true;
    this.schedule();
  }

  resize(widthPx: number, heightPx: number): void {
    if (!this.ctx) return;
    this.canvas.width = Math.max(1, Math.floor(widthPx));
    this.canvas.height = Math.max(1, Math.floor(heightPx));
    this.allocate();
    this.schedule();
  }

  destroy(): void {
    if (this.raf) cancelAnimationFrame(this.raf);
    this.raf = 0;
    this.ctx = null;
    this.image = null;
    this.pixels = null;
  }

  private allocate(): void {
    const ctx = this.ctx;
    if (!ctx) return;
    const w = this.canvas.width;
    const h = this.canvas.height;
    this.image = ctx.createImageData(w, h);
    this.pixels = new Uint32Array(this.image.data.buffer, this.image.data.byteOffset, w * h);
    this.taps = columnTaps(w);
    this.rowMap = new Int32Array(h).fill(-1);
    this.dirty = true;
  }

  private schedule(): void {
    if (this.raf || !this.ctx) return;
    this.raf = requestAnimationFrame(() => {
      this.raf = 0;
      this.draw();
    });
  }

  /** Disegna un fotogramma; esposto per le prove. */
  draw(): void {
    const ctx = this.ctx;
    const image = this.image;
    const pixels = this.pixels;
    if (!ctx || !image || !pixels) return;
    const w = image.width;
    const h = image.height;
    const frac = this.clock.fraction(performance.now());
    const rpp = rowsPerPixel(h);
    const head = this.ring.head;
    const map = this.rowMap;
    let changed = this.dirty;
    if (!changed) {
      for (let y = 0; y < h; y++) {
        if (map[y] !== ringRowAt(y, head, frac, rpp)) {
          changed = true;
          break;
        }
      }
    }
    if (changed) {
      const data = this.ring.data;
      const flags = this.ring.flags;
      const colors = this.colors;
      const taps = this.taps;
      let prev = -1;
      for (let y = 0; y < h; y++) {
        const r = ringRowAt(y, head, frac, rpp);
        map[y] = r;
        const line = y * w;
        if (r === prev) {
          // stessa riga dell'anello della riga di pixel sopra: si ricopia
          pixels.copyWithin(line, line - w, line);
          continue;
        }
        prev = r;
        const flagColor = flags[r * 2 + 1] ? YELLOW : flags[r * 2] ? GREEN : 0;
        if (flagColor) {
          pixels.fill(flagColor, line, line + w);
          continue;
        }
        const base = r * WATERFALL_WIDTH;
        for (let x = 0, t = 0; x < w; x++, t += 4) {
          const sum = data[base + taps[t]!]! + data[base + taps[t + 1]!]! + data[base + taps[t + 2]!]! + data[base + taps[t + 3]!]!;
          pixels[line + x] = colors[sum]!;
        }
      }
      ctx.putImageData(image, 0, 0);
      this.dirty = false;
    }
    // come WebGL2: si continua finche' l'ultima riga non e' scorsa tutta, poi ci si ferma
    if (frac < 1) this.schedule();
  }
}
