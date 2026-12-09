import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { Canvas2dWaterfall, colorsBySum, columnTaps, ringRowAt } from './canvas2d';
import { sharedRing } from './ring';
import { WATERFALL_HEIGHT, WATERFALL_WIDTH } from './webgl2';

/** Un contesto 2D finto: ImageData vere (array di byte) e un contatore dei disegni. */
function fakeContext() {
  const puts: ImageData[] = [];
  const ctx = {
    createImageData: (w: number, h: number) => ({ width: w, height: h, data: new Uint8ClampedArray(w * h * 4) }) as unknown as ImageData,
    putImageData: (img: ImageData) => puts.push(img),
  };
  const canvas = { width: 0, height: 0, getContext: vi.fn(() => ctx) } as unknown as HTMLCanvasElement;
  return { canvas, puts };
}

let frames: Array<() => void> = [];
beforeEach(() => {
  frames = [];
  vi.stubGlobal('requestAnimationFrame', (cb: () => void) => frames.push(cb));
  vi.stubGlobal('cancelAnimationFrame', () => {});
});
afterEach(() => vi.unstubAllGlobals());

function pixel(img: ImageData, x: number, y: number): number[] {
  const i = (y * img.width + x) * 4;
  return Array.from(img.data.slice(i, i + 4));
}

describe('canvas2d helpers', () => {
  it('samples four texture columns per pixel like the shader', () => {
    const taps = columnTaps(1024, 4096);
    expect(Array.from(taps.slice(0, 4))).toEqual([0, 1, 2, 3]);
    expect(Math.max(...taps)).toBe(4095);
  });

  it('maps pixel rows to ring rows, newest at the top', () => {
    expect(ringRowAt(0, 10, 0, 1, 1024)).toBe(9);
    expect(ringRowAt(1, 10, 0, 1, 1024)).toBe(8);
    expect(ringRowAt(20, 10, 0, 1, 1024)).toBe(1013);
    // a meta' scorrimento la riga in cima resta la piu' recente
    expect(ringRowAt(0, 10, 0.9, 1, 1024)).toBe(9);
  });

  it('turns the summed level into the palette index of the shader', () => {
    const lut = new Uint8Array(256 * 4);
    for (let i = 0; i < 256; i++) lut[i * 4] = i;
    const colors = colorsBySum(lut, [10, 40]);
    // byte 96 = y 0: indice 40
    expect(colors[96 * 4]! & 0xff).toBe(40);
    expect(colors[0]! & 0xff).toBe(0);
    expect(colors[1020]! & 0xff).toBe(254);
    expect(colors[0]! >>> 24).toBe(255);
  });
});

describe('Canvas2dWaterfall', () => {
  it('draws rows, period flags and stops when nothing changes', async () => {
    const { canvas, puts } = fakeContext();
    const wf = new Canvas2dWaterfall();
    await wf.init(canvas);
    wf.resize(64, 16);
    const ring = sharedRing(WATERFALL_WIDTH, WATERFALL_HEIGHT);
    wf.pushRow(new Uint8Array(1), 2);
    wf.pushRow(new Uint8Array(WATERFALL_WIDTH).fill(200));
    // l'ultima riga e' scorsa del tutto: un disegno e poi nessun altro fotogramma
    vi.spyOn(performance, 'now').mockReturnValue(1e9);
    frames.splice(0).forEach((f) => f());
    expect(puts.length).toBe(1);
    expect(frames.length).toBe(0);
    const img = puts[0]!;
    expect(img.width).toBe(64);
    expect(ring.head).toBeGreaterThan(0);
    // in cima la riga di dati (scesa di una riga: occupa i pixel 0 e 1), sotto la riga gialla della trasmissione
    expect(pixel(img, 10, 0)).not.toEqual([255, 255, 0, 255]);
    expect(pixel(img, 10, 1)).toEqual(pixel(img, 10, 0));
    expect(pixel(img, 10, 2)).toEqual([255, 255, 0, 255]);
    // un altro fotogramma senza novita' non ridisegna
    wf.draw();
    expect(puts.length).toBe(1);
    // il tono cambia: si ridisegna
    wf.setTone(20, 5);
    frames.splice(0).forEach((f) => f());
    expect(puts.length).toBe(2);
    wf.destroy();
    vi.restoreAllMocks();
  });

  it('keeps a 1000x300 frame fast enough for the CPU path', async () => {
    const { canvas } = fakeContext();
    const wf = new Canvas2dWaterfall();
    await wf.init(canvas);
    wf.resize(1000, 300);
    const row = new Uint8Array(WATERFALL_WIDTH).map((_, i) => i & 255);
    const t0 = performance.now();
    for (let i = 0; i < 20; i++) {
      wf.pushRow(row);
      wf.draw();
    }
    const perFrame = (performance.now() - t0) / 20;
    console.info(`cascata 2D: ${perFrame.toFixed(2)} ms per fotogramma 1000x300`);
    expect(perFrame).toBeLessThan(50);
    wf.destroy();
  });
});
