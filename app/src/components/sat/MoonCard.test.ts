import { describe, expect, it } from 'vitest';
import { emeModeOf, readMoonMode, usableGrid } from './MoonCard';

describe('scheda Luna', () => {
  it('calcola il DX solo con un locatore valido di 4 o 6 caratteri', () => {
    expect(usableGrid('IO91')).toBe(true);
    expect(usableGrid('io91wm')).toBe(true);
    expect(usableGrid('IO9')).toBe(false);
    expect(usableGrid('ZZ99')).toBe(false);
  });
  it('il menu del log riparte dall’ultimo modo da EME scelto, altrimenti Q65', () => {
    expect(readMoonMode('jt65')).toBe('JT65');
    expect(readMoonMode('FT8')).toBe('Q65');
    expect(readMoonMode(null)).toBe('Q65');
  });
  it('nella pagina EME il modo viene da quello in uso, sottomodi compresi', () => {
    expect(emeModeOf('Q65-60A')).toBe('Q65');
    expect(emeModeOf('JT65B')).toBe('JT65');
    expect(emeModeOf('JT4F')).toBe('JT4');
    expect(emeModeOf('MSK144')).toBe('MSK144');
    expect(emeModeOf('FT4')).toBeNull();
    expect(emeModeOf(undefined)).toBeNull();
  });
});
