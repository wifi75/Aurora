import { describe, expect, it } from 'vitest';
import { defaultMoonMode, usableGrid } from './MoonCard';

describe('scheda Luna', () => {
  it('calcola il DX solo con un locatore valido di 4 o 6 caratteri', () => {
    expect(usableGrid('IO91')).toBe(true);
    expect(usableGrid('io91wm')).toBe(true);
    expect(usableGrid('IO9')).toBe(false);
    expect(usableGrid('ZZ99')).toBe(false);
  });
  it('il modo del log parte da quello attivo se e’ nel menu', () => {
    expect(defaultMoonMode('q65')).toBe('Q65');
    expect(defaultMoonMode('FT4')).toBe('Q65');
    expect(defaultMoonMode(undefined)).toBe('Q65');
  });
});
