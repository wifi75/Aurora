import { describe, expect, it } from 'vitest';
import { hzAtTop, isHorizontalWaterfall, leftPercentAgo, timeStep, timeTicks, topPercent, visibleSecs } from './wfAxis';
import { readWfPrefs } from './wfPrefs';

describe('cascata orizzontale (#202)', () => {
  it('vale solo nei modi meteor scatter e con l opzione accesa', () => {
    expect(isHorizontalWaterfall('MSK144', true)).toBe(true);
    expect(isHorizontalWaterfall('FSK441', true)).toBe(true);
    expect(isHorizontalWaterfall('msk144', true)).toBe(true);
    expect(isHorizontalWaterfall('MSK144', false)).toBe(false);
    for (const mode of ['FT8', 'FT4', 'Q65-30A', 'JT65', 'WSPR', undefined]) expect(isHorizontalWaterfall(mode, true)).toBe(false);
  });

  it('e accesa di fabbrica e si ricorda spenta', () => {
    expect(readWfPrefs(null).meteorHorizontal).toBe(true);
    const stored = { getItem: () => JSON.stringify({ styleApplied: true, spectrumLive: true, meteorHorizontal: false }) };
    expect(readWfPrefs(stored).meteorHorizontal).toBe(false);
  });

  it('mette le frequenze alte in alto e torna indietro dal punto', () => {
    expect(topPercent(200, 200, 4200)).toBe(100);
    expect(topPercent(4200, 200, 4200)).toBe(0);
    expect(topPercent(1200, 200, 4200)).toBe(75);
    expect(topPercent(99999, 200, 4200)).toBe(0);
    expect(hzAtTop(0, 200, 4200)).toBe(4200);
    expect(hzAtTop(1, 200, 4200)).toBe(200);
    expect(hzAtTop(0.75, 200, 4200)).toBe(1200);
    for (const hz of [300, 1500, 2777]) expect(hzAtTop(topPercent(hz, 200, 4200) / 100, 200, 4200)).toBe(hz);
  });

  it('mette adesso a destra e il passato verso sinistra', () => {
    const span = visibleSecs(1000, 1, 0.288, 1);
    expect(span).toBeCloseTo(288);
    expect(visibleSecs(1000, 0.5, 0.288, 2)).toBeCloseTo(288);
    expect(leftPercentAgo(0, span)).toBe(100);
    expect(leftPercentAgo(span / 2, span)).toBeCloseTo(50);
    expect(leftPercentAgo(span * 2, span)).toBe(0);
    const step = timeStep(span);
    expect(step).toBe(30);
    const ticks = timeTicks(span, step);
    expect(ticks[0]).toEqual({ secs: 30, left: expect.closeTo(100 - (30 / 288) * 100, 5) });
    expect(ticks.every((t) => t.left >= 0 && t.left < 100)).toBe(true);
    expect(timeTicks(0, 5)).toEqual([]);
  });
});
