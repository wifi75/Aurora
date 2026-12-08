import { act, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvSnapshot } from '../../api/client';
import { emitSstv } from '../../lib/sstvBus';
import { DigitalTuning, alignment, levelAt, xOfHz } from './DigitalTuning';

const snap = (digital: Record<string, unknown> | null) =>
  ({
    settings: { family: 'digital' },
    digital_rx_available: true,
    rx: { listening: true, receiving: !!digital, mode: null, width: 320, height: 240, rows: 0, sync: 0, offset_hz: 0, level_db: -30, last_image: null, digital },
  }) as unknown as SstvSnapshot;

const spec = (offset?: number) => ({
  type: 'sstv' as const,
  kind: 'rx_dspec',
  spectrum: new Array(256).fill(10),
  spectrum_step_hz: 11.71875,
  pilots_hz: [725, 1475, 1850],
  ...(offset === undefined ? {} : { offset_hz: offset }),
});

beforeEach(() => {
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});

describe('DigitalTuning', () => {
  it('says green on the marker, amber when off, nothing without lock', () => {
    expect(alignment(null).kind).toBe('none');
    expect(alignment(Number.NaN).kind).toBe('none');
    expect(alignment(4)).toEqual({ kind: 'ok', hz: 4 });
    expect(alignment(-23.4)).toEqual({ kind: 'move', hz: -23 });
    expect(xOfHz(200)).toBe(0);
    expect(xOfHz(2900)).toBe(1);
    const s = { levels: [0, 100, 200], step: 10, pilots: [], offset: null };
    expect(levelAt(s, 15)).toBe(150);
  });

  it('shows the offset of the locked receiver and the quality bar', () => {
    render(<DigitalTuning snap={snap({ locked: true, quality: 0.75, received: 1, total: 4, fac_ok: true, msc_ok: true })} />);
    expect(screen.getByTestId('sstv-digital-tuning')).toBeInTheDocument();
    act(() => emitSstv(spec(31)));
    expect(screen.getByRole('status')).toHaveClass('sstv-dtune-align--move');
    expect(screen.getByRole('status').textContent).toContain('31');
    expect(screen.getByRole('meter')).toHaveAttribute('aria-valuenow', '75');
    act(() => emitSstv(spec(-2)));
    expect(screen.getByRole('status')).toHaveClass('sstv-dtune-align--ok');
    expect(screen.getByTestId('sstv-digital-tuning').getAttribute('title')).toContain('725, 1475, 1850');
  });

  it('without lock asks to line up the lines by eye', () => {
    render(<DigitalTuning snap={snap(null)} />);
    act(() => emitSstv(spec()));
    expect(screen.getByRole('status')).toHaveClass('sstv-dtune-align--none');
    expect(screen.getByRole('meter')).toHaveAttribute('aria-valuenow', '0');
  });
});
