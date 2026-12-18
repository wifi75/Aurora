import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvRxStatus } from '../../api/client';

vi.mock('../../api/client', () => ({ sstvTune: vi.fn(() => Promise.resolve()) }));
import { sstvTune } from '../../api/client';
import { SstvTuning, boostSync, curveAt, findPeak, hzToLevel, levelToHz, smoothHist, stepsForSyncAt, tuneMarks } from './SstvTuning';

const RX: SstvRxStatus = { listening: true, receiving: true, mode: 'm1', width: 320, height: 256, rows: 20, sync: 1, offset_hz: 0, level_db: -30, last_image: null, tune_hz: 0, hist: [] };

beforeEach(() => {
  vi.mocked(sstvTune).mockClear();
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});

describe('SstvTuning', () => {
  it('maps levels to frequencies like the receiver: 1900 Hz is level 128, 6.25 Hz per level', () => {
    expect(levelToHz(128)).toBe(1900);
    expect(levelToHz(16)).toBe(1200);
    expect(hzToLevel(1500)).toBe(64);
    expect(hzToLevel(2300)).toBe(192);
    expect(tuneMarks(100).map((m) => m.hz)).toEqual([1300, 1600, 2400]);
    expect(stepsForSyncAt(1300)).toBe(16);
    expect(stepsForSyncAt(3000)).toBe(32);
  });

  it('smooths lightly, interpolates between levels and finds the peak next to a mark', () => {
    const h = new Array(256).fill(0);
    h[16] = 40;
    const sm = smoothHist(h);
    expect(sm[16]).toBe(20);
    expect(sm[15]).toBe(10);
    expect(curveAt(sm, 16)).toBe(20);
    expect(curveAt(sm, 15.5)).toBeGreaterThan(10);
    expect(curveAt(sm, 15.5)).toBeLessThan(20);
    expect(findPeak(sm, 20)).toEqual({ level: 16, v: 20 });
    expect(findPeak(sm, 60)).toBeNull();
    expect(findPeak(new Array(256).fill(1), 16)).toBeNull();
  });

  it('moves in 6.25 Hz steps with the slider, the wheel and back to 0 with a double click', () => {
    render(<SstvTuning rx={RX} />);
    const slider = screen.getByRole('slider');
    expect(screen.getByText('Auto (AFC)')).toBeInTheDocument();
    fireEvent.change(slider, { target: { value: '16' } });
    expect(sstvTune).toHaveBeenLastCalledWith(16);
    expect(screen.getByText('+100 Hz')).toBeInTheDocument();
    fireEvent.wheel(screen.getByTestId('sstv-tuning'), { deltaY: -100 });
    expect(sstvTune).toHaveBeenLastCalledWith(17);
    expect(screen.getByText('+106.25 Hz')).toBeInTheDocument();
    fireEvent.doubleClick(slider);
    expect(sstvTune).toHaveBeenLastCalledWith(0);
  });

  it('puts the sync where the histogram is clicked', () => {
    render(<SstvTuning rx={RX} />);
    const canvas = screen.getByRole('img', { name: 'Istogramma dei livelli del segnale' });
    vi.spyOn(canvas, 'getBoundingClientRect').mockReturnValue({ left: 0, top: 0, width: 256, height: 28, right: 256, bottom: 28, x: 0, y: 0, toJSON: () => ({}) });
    // livello 32 = 1300 Hz: il sincronismo a +100 Hz
    fireEvent.click(canvas, { clientX: 32.5 });
    expect(sstvTune).toHaveBeenLastCalledWith(16);
  });
});

describe('boostSync (#218)', () => {
  // spettro realistico: sincronismo ~2 % del tempo a 1200 Hz, toni dell'immagine 1500-2300 Hz molto piu' presenti
  const spectrum = (sync: number) => {
    const v = new Array<number>(256).fill(0.3);
    for (let i = 0; i < 256; i += 1) {
      const hz = levelToHz(i);
      if (hz >= 1500 && hz <= 2300) v[i] = 40 + 20 * Math.sin(i / 7);
      v[i] = (v[i] ?? 0) + sync * Math.exp(-(((hz - 1200) / 20) ** 2));
    }
    return smoothHist(v);
  };

  it('raises a real sync peak to a readable height, still below the image tones, and keeps its position', () => {
    const s = spectrum(4);
    const c = hzToLevel(1200);
    const b = boostSync(s, c);
    expect(b.found).toBe(true);
    expect(b.gain).toBeGreaterThan(1);
    const top = Math.max(...s);
    const pk = findPeak(b.vals, c);
    expect(pk?.level).toBe(findPeak(s.map((v, i) => (Math.abs(i - c) <= 16 ? v : 0)), c)?.level);
    expect(pk!.v).toBeGreaterThan(0.4 * top);
    expect(pk!.v).toBeLessThanOrEqual(top);
  });

  it('does not invent a sync peak from noise and leaves the rest of the curve untouched', () => {
    const s = spectrum(0);
    const b = boostSync(s, hzToLevel(1200));
    expect(b.found).toBe(false);
    expect(b.vals).toEqual(s);
    const withSync = boostSync(spectrum(4), hzToLevel(1200));
    expect(withSync.vals.slice(60)).toEqual(spectrum(4).slice(60));
    expect(findPeak(withSync.vals, hzToLevel(1500))?.level).toBe(findPeak(spectrum(4), hzToLevel(1500))?.level);
  });

  it('limits the gain on a very weak sync', () => {
    const b = boostSync(spectrum(2.2), hzToLevel(1200));
    expect(b.gain).toBeLessThanOrEqual(12);
  });
});
