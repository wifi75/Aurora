import { act, render } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import type { SpectrumListener } from '../lib/spectrumFeed';

// il renderer vero (WebGPU/WebGL2) non c'e' nei test: un sostituto che conta le righe
const pushRow = vi.fn();
const created = vi.fn();
const destroyed = vi.fn();
let lost: ((reason: string) => void) | null = null;
/** I renderer che non partono (null), per provare la sequenza WebGPU, WebGL2, Canvas 2D. */
let failing = new Set<string>();
vi.mock('../render/backend', () => ({
  createBackend: (_canvas: unknown, forced?: string) => {
    created(forced);
    if (failing.has(forced ?? 'auto')) return Promise.resolve(null);
    return Promise.resolve({
      kind: forced ?? 'prova',
      setPalette: () => {},
      setTone: () => {},
      resize: () => {},
      pushRow: (...args: unknown[]) => pushRow(...args),
      onLost: (cb: (reason: string) => void) => {
        lost = cb;
      },
      destroy: () => destroyed(),
    });
  },
}));
import { Waterfall } from './Waterfall';

/** Conta le letture delle misure degli elementi (quelle che possono forzare il ricalcolo dell'impaginazione). */
function countLayoutReads() {
  let reads = 0;
  const spies = [
    vi.spyOn(HTMLElement.prototype, 'getBoundingClientRect').mockImplementation(() => {
      reads++;
      return { x: 0, y: 0, top: 0, left: 0, right: 800, bottom: 200, width: 800, height: 200, toJSON: () => ({}) } as DOMRect;
    }),
    ...(['offsetTop', 'offsetHeight', 'offsetWidth', 'clientHeight', 'clientWidth'] as const).map((name) =>
      vi.spyOn(HTMLElement.prototype, name, 'get').mockImplementation(() => {
        reads++;
        return 200;
      }),
    ),
  ];
  return { reads: () => reads, restore: () => spies.forEach((s) => s.mockRestore()) };
}

let observed: Array<() => void> = [];
beforeEach(() => {
  pushRow.mockClear();
  created.mockClear();
  destroyed.mockClear();
  lost = null;
  failing = new Set();
  observed = [];
  vi.stubGlobal(
    'ResizeObserver',
    class {
      constructor(private readonly cb: () => void) {
        observed.push(() => this.cb());
      }
      observe() {}
      disconnect() {}
    },
  );
});
afterEach(() => vi.unstubAllGlobals());

describe('Waterfall', () => {
  it('does not read the layout for every row: the sizes come from the resize observer', async () => {
    let push: SpectrumListener | null = null;
    const register = (l: SpectrumListener) => {
      push = l;
      return () => {};
    };
    const counter = countLayoutReads();
    render(<Waterfall register={register} mode="FT8" />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(push).not.toBeNull();
    const before = counter.reads();
    const bins = new Uint8Array(4096).fill(120);
    act(() => {
      for (let i = 0; i < 600; i++) push!(bins, 0, 3000);
    });
    const rows = pushRow.mock.calls.length;
    const perRow = (counter.reads() - before) / Math.max(1, rows);
    expect(rows).toBeGreaterThan(5);
    console.info(`cascata: ${rows} righe, ${(counter.reads() - before)} letture delle misure (${perRow.toFixed(2)} per riga)`);
    expect(perRow).toBe(0);
    // un ridimensionamento rilegge le misure una volta, non a ogni riga
    const atResize = counter.reads();
    act(() => observed.forEach((cb) => cb()));
    expect(counter.reads()).toBeGreaterThan(atResize);
    counter.restore();
  });

  it('recreates the renderer when the graphics context is lost (#166: white waterfall after the window blinks)', async () => {
    const listeners: SpectrumListener[] = [];
    const register = (l: SpectrumListener) => {
      listeners.push(l);
      return () => {
        listeners.splice(listeners.indexOf(l), 1);
      };
    };
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { container } = render(<Waterfall register={register} mode="FT8" />);
    await act(async () => {
      await Promise.resolve();
    });
    expect(created).toHaveBeenCalledTimes(1);
    const firstCanvas = container.querySelector('canvas.wf-main');
    expect(lost).not.toBeNull();
    await act(async () => {
      lost!('webgpu: unknown GPU process restarted');
      await Promise.resolve();
      await Promise.resolve();
    });
    // renderer nuovo su un canvas nuovo, il vecchio distrutto, un solo ricevitore di righe attivo
    expect(created).toHaveBeenCalledTimes(2);
    expect(destroyed).toHaveBeenCalledTimes(1);
    expect(container.querySelector('canvas.wf-main')).not.toBe(firstCanvas);
    expect(listeners).toHaveLength(1);
    expect(error.mock.calls.some((c) => String(c[0]).includes('contesto grafico perso'))).toBe(true);
    // e le righe tornano a scorrere
    pushRow.mockClear();
    act(() => {
      for (let i = 0; i < 200; i++) listeners[0]!(new Uint8Array(4096).fill(120), 0, 3000);
    });
    expect(pushRow.mock.calls.length).toBeGreaterThan(0);
    error.mockRestore();
  });

  it('switches to the 2D renderer when the GPU keeps losing the context, and tries the GPU again later (#182)', async () => {
    vi.useFakeTimers();
    const error = vi.spyOn(console, 'error').mockImplementation(() => {});
    const { container } = render(<Waterfall register={() => () => {}} mode="FT8" />);
    await act(async () => {
      await Promise.resolve();
    });
    for (let i = 0; i < 6; i++) {
      await act(async () => {
        lost!('webgl2: context lost');
        await Promise.resolve();
        await Promise.resolve();
      });
    }
    // niente «non supportato»: la cascata resta, disegnata senza scheda grafica, con la nota discreta
    expect(created).toHaveBeenLastCalledWith('canvas2d');
    expect(container.querySelector('.waterfall-note')).toBeNull();
    expect(container.querySelector('.waterfall-compat')).not.toBeNull();
    expect(container.querySelector('.waterfall')?.getAttribute('data-backend')).toBe('canvas2d');
    // dopo un minuto riprova la GPU; se riparte la nota sparisce
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_100);
    });
    expect(created).toHaveBeenLastCalledWith(undefined);
    expect(container.querySelector('.waterfall-compat')).toBeNull();
    error.mockRestore();
    vi.useRealTimers();
  });

  it('falls back WebGPU, WebGL2, then Canvas 2D, and back to 2D when the GPU retry fails', async () => {
    vi.useFakeTimers();
    failing = new Set(['auto', 'webgl2']);
    const { container } = render(<Waterfall register={() => () => {}} mode="FT8" />);
    for (let i = 0; i < 4; i++) {
      await act(async () => {
        await Promise.resolve();
      });
    }
    expect(created.mock.calls.map((c) => c[0])).toEqual([undefined, 'webgl2', 'canvas2d']);
    expect(container.querySelector('.waterfall-compat')).not.toBeNull();
    created.mockClear();
    await act(async () => {
      await vi.advanceTimersByTimeAsync(60_100);
    });
    for (let i = 0; i < 4; i++) {
      await act(async () => {
        await Promise.resolve();
      });
    }
    expect(created.mock.calls.map((c) => c[0])).toEqual([undefined, 'webgl2', 'canvas2d']);
    expect(container.querySelector('.waterfall-compat')).not.toBeNull();
    vi.useRealTimers();
  });

  it('shows the unsupported note only when even the 2D renderer fails, and retries by itself (#182)', async () => {
    vi.useFakeTimers();
    failing = new Set(['auto', 'webgl2', 'canvas2d']);
    const { container } = render(<Waterfall register={() => () => {}} mode="FT8" />);
    for (let i = 0; i < 4; i++) {
      await act(async () => {
        await Promise.resolve();
      });
    }
    expect(container.querySelector('.waterfall-note')).not.toBeNull();
    failing = new Set();
    const before = created.mock.calls.length;
    await act(async () => {
      await vi.advanceTimersByTimeAsync(15_100);
    });
    expect(created.mock.calls.length).toBeGreaterThan(before);
    expect(container.querySelector('.waterfall-note')).toBeNull();
    vi.useRealTimers();
  });
});
