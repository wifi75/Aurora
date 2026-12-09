import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { digitSteps, parseTypedFrequency, WheelAccumulator, MAX_TUNE_HZ } from './frequencyTuning';

describe('digitSteps', () => {
  it('gives each digit of the display its own step (tens precision)', () => {
    expect(digitSteps('21.074.00')).toEqual([10_000_000, 1_000_000, null, 100_000, 10_000, 1000, null, 100, 10]);
  });
  it('ends at 1 Hz with three digits after the last dot', () => {
    expect(digitSteps('7.074.000')).toEqual([1_000_000, null, 100_000, 10_000, 1000, null, 100, 10, 1]);
  });
  it('has no step on dashes', () => {
    expect(digitSteps('--.---.--').every((s) => s === null)).toBe(true);
  });
});

describe('parseTypedFrequency', () => {
  it.each([
    ['14.074', 14_074_000],
    ['14,074', 14_074_000],
    ['14074', 14_074_000],
    ['7074,5', 7_074_500],
    ['144', 144_000_000],
    ['14.074.00', 14_074_000],
    ['21.074.150', 21_074_150],
    ['136k', 136_000],
    ['475 kHz', 475_000],
    ['1296 MHz', 1_296_000_000],
  ])('reads %s', (text, hz) => {
    expect(parseTypedFrequency(text)).toEqual({ ok: true, hz });
  });
  it.each([
    ['', 'empty'],
    ['abc', 'format'],
    ['14..074', 'format'],
    ['0.05', 'range'],
    ['2000 MHz', 'range'],
    ['50k', 'range'],
  ])('rejects %j', (text, error) => {
    expect(parseTypedFrequency(text)).toEqual({ ok: false, error });
  });
});

describe('WheelAccumulator', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('adds up the ticks and sends one command after the pause', () => {
    const send = vi.fn();
    const acc = new WheelAccumulator(send, () => {}, 300);
    acc.tick(14_074_000, 1000, 1);
    acc.tick(14_074_000, 1000, 1);
    acc.tick(14_074_000, 100, -1);
    expect(acc.pending()).toBe(14_075_900);
    vi.advanceTimersByTime(299);
    expect(send).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(send).toHaveBeenCalledTimes(1);
    expect(send).toHaveBeenCalledWith(14_075_900);
    expect(acc.pending()).toBeNull();
  });

  it('keeps within the limits', () => {
    const send = vi.fn();
    const acc = new WheelAccumulator(send, () => {}, 300);
    acc.tick(MAX_TUNE_HZ - 10, 1_000_000, 1);
    vi.runAllTimers();
    expect(send).toHaveBeenCalledWith(MAX_TUNE_HZ);
  });

  it('sends nothing when cancelled', () => {
    const send = vi.fn();
    const acc = new WheelAccumulator(send, () => {}, 300);
    acc.tick(7_074_000, 10, 1);
    acc.cancel();
    vi.runAllTimers();
    expect(send).not.toHaveBeenCalled();
  });
});
