import { describe, expect, it } from 'vitest';
import { defaultDxccPrefs, matrixOptions, readDxccPrefs } from './dxccPrefs';
import { dxccQueryString } from './dxccCard';
import { sampleMatrix, sampleStationCells } from './dxccSample';

const stored = (value: unknown) => ({ getItem: () => JSON.stringify(value) });

describe('dxccPrefs: righe CW e DIG fuso (richiesta #132)', () => {
  it('di fabbrica CW e DIG fuso sono spenti e la richiesta non cambia', () => {
    const p = defaultDxccPrefs();
    expect(p.rows.CW).toBe(false);
    expect(p.digAll).toBe(false);
    expect(p.cells.CW).toEqual({});
    expect(matrixOptions(p)).toEqual({});
  });

  it('le preferenze salvate prima delle opzioni nuove continuano a valere', () => {
    const old = { rows: { FT8: false, FT4: true, DIG: true }, cells: { FT8: { worked: '#112233' } }, compact: true };
    const p = readDxccPrefs(stored(old));
    expect(p.rows).toEqual({ FT8: false, FT4: true, DIG: true, CW: false });
    expect(p.digAll).toBe(false);
    expect(p.cells.FT8.worked).toBe('#112233');
    expect(p.cells.CW).toEqual({});
    expect(p.compact).toBe(true);
    expect(matrixOptions(p)).toEqual({});
  });

  it('legge digAll e la riga CW salvate', () => {
    const p = readDxccPrefs(stored({ rows: { FT8: true, FT4: false, DIG: true, CW: true }, digAll: true }));
    expect(p.rows.CW).toBe(true);
    expect(p.digAll).toBe(true);
  });

  it('DIG fuso solo con le righe FT8/FT4 nascoste e DIG mostrata; CW quando la riga e mostrata', () => {
    const base = defaultDxccPrefs();
    expect(matrixOptions({ ...base, digAll: true, rows: { FT8: false, FT4: false, DIG: true, CW: false } })).toEqual({ dig_ft8: true, dig_ft4: true });
    expect(matrixOptions({ ...base, digAll: true, rows: { FT8: true, FT4: false, DIG: true, CW: false } })).toEqual({ dig_ft4: true });
    expect(matrixOptions({ ...base, digAll: true, rows: { FT8: true, FT4: true, DIG: true, CW: false } })).toEqual({});
    expect(matrixOptions({ ...base, digAll: false, rows: { FT8: false, FT4: false, DIG: true, CW: true } })).toEqual({ cw: true });
    expect(matrixOptions({ ...base, digAll: true, rows: { FT8: false, FT4: false, DIG: false, CW: true } })).toEqual({ cw: true });
  });

  it('i parametri arrivano nella richiesta al core', () => {
    expect(dxccQueryString({ dig_ft8: true, dig_ft4: true, cw: true })).toBe('?dig_ft8=1&dig_ft4=1&cw=1');
    expect(dxccQueryString({ dig_ft8: false })).toBe('');
  });

  it("l'anteprima mostra la riga CW e il DIG fuso", () => {
    expect(sampleMatrix().rows).toEqual(['FT8', 'FT4', 'DIG']);
    expect(sampleMatrix({ cw: true }).rows).toEqual(['FT8', 'FT4', 'DIG', 'CW']);
    const fused = sampleStationCells({ dig_ft8: true });
    expect(fused.DIG!['40m']).toBe('worked');
    expect(fused.DIG!['20m']).toBe('worked');
    expect(sampleStationCells().DIG!['40m']).toBeUndefined();
  });
});
