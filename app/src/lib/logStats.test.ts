import { describe, expect, it } from 'vitest';
import { heatLevel, monthNames, percent, sortBands, weekdayNames } from './logStats';

describe('logStats', () => {
  it('sorts the bands from the longest and keeps the unknown ones at the end', () => {
    expect(sortBands(['20m', '2m', '160m', 'xyz', '40m', '70cm'])).toEqual(['160m', '40m', '20m', '2m', '70cm', 'xyz']);
  });

  it('computes whole percentages and never divides by zero', () => {
    expect(percent(1, 3)).toBe(33);
    expect(percent(5, 0)).toBe(0);
  });

  it('maps the counts to four heat levels', () => {
    expect(heatLevel(0, 10)).toBe(0);
    expect(heatLevel(1, 10)).toBe(1);
    expect(heatLevel(5, 10)).toBe(2);
    expect(heatLevel(10, 10)).toBe(4);
    expect(heatLevel(3, 0)).toBe(0);
  });

  it('names twelve months and seven days starting on Monday', () => {
    expect(monthNames('en')).toHaveLength(12);
    expect(monthNames('en')[0]).toBe('Jan');
    const days = weekdayNames('en');
    expect(days).toHaveLength(7);
    expect(days[0]).toBe('Mon');
    expect(days[6]).toBe('Sun');
  });
});
