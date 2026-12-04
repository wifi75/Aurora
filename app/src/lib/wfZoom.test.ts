import { describe, expect, it } from 'vitest';
import { nextZoom, normalizeZoom, stepZoom, zoomWindow } from './wfZoom';

describe('wfZoom', () => {
  it('×1 is the whole stretch and an unknown level is ×1', () => {
    expect(zoomWindow(0, 3500, 1, 1500, 700)).toEqual([0, 3500]);
    expect(normalizeZoom(3)).toBe(1);
    expect(normalizeZoom('2')).toBe(1);
    expect(normalizeZoom(4)).toBe(4);
  });

  it('cycles ×1, ×2, ×4 and back', () => {
    expect([1, 2, 4].map((z) => nextZoom(z as 1 | 2 | 4))).toEqual([2, 4, 1]);
  });

  it('the wheel steps one level and stops at the ends', () => {
    expect(stepZoom(1, 1)).toBe(2);
    expect(stepZoom(2, 1)).toBe(4);
    expect(stepZoom(4, 1)).toBe(4);
    expect(stepZoom(4, -1)).toBe(2);
    expect(stepZoom(1, -1)).toBe(1);
  });

  it('centres the window on the RX frequency and keeps it inside the stretch', () => {
    expect(zoomWindow(0, 3500, 2, 1750, null)).toEqual([875, 2625]);
    expect(zoomWindow(0, 3500, 2, 100, null)).toEqual([0, 1750]);
    expect(zoomWindow(0, 3500, 4, 3400, null)).toEqual([2625, 3500]);
  });

  it('does not scroll while the RX frequency stays in the middle of the window, and re-centres when it leaves', () => {
    expect(zoomWindow(0, 3500, 2, 1800, 875)).toEqual([875, 2625]);
    expect(zoomWindow(0, 3500, 2, 2600, 875)).toEqual([1725, 3475]);
    expect(zoomWindow(0, 3500, 4, 500, 875)[0]).toBe(62.5);
  });
});
