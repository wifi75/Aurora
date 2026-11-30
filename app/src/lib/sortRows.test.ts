import { describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { nextSort, readSort, saveSort, sortDecodes } from './sortRows';

const row = (id: number, o: Partial<DecodedMessage> = {}): DecodedMessage => ({ id, time_ms: id * 15_000, snr: -10, delta_time: 0.1, freq_hz: 1000, text: 'CQ K1ABC FN42', tag: null, ...o });

describe('sortRows', () => {
  it('il clic cicla crescente, decrescente, ordine di arrivo; un\'altra colonna riparte da crescente', () => {
    const a = nextSort(null, 'snr');
    expect(a).toEqual({ col: 'snr', dir: 'asc' });
    const b = nextSort(a, 'snr');
    expect(b).toEqual({ col: 'snr', dir: 'desc' });
    expect(nextSort(b, 'snr')).toBeNull();
    expect(nextSort(b, 'freq')).toEqual({ col: 'freq', dir: 'asc' });
  });

  it('senza ordine scelto la lista resta com\'e\' (ordine di arrivo)', () => {
    const list = [row(3), row(1), row(2)];
    expect(sortDecodes(list, null)).toBe(list);
  });

  it('ordina per SNR crescente e decrescente senza perdere righe', () => {
    const list = [row(1, { snr: -5 }), row(2, { snr: -20 }), row(3, { snr: 3 })];
    expect(sortDecodes(list, { col: 'snr', dir: 'asc' }).map((d) => d.id)).toEqual([2, 1, 3]);
    expect(sortDecodes(list, { col: 'snr', dir: 'desc' }).map((d) => d.id)).toEqual([3, 1, 2]);
    expect(sortDecodes(list, { col: 'snr', dir: 'asc' })).toHaveLength(3);
    expect(list.map((d) => d.id)).toEqual([1, 2, 3]);
  });

  it('a parita\' di chiave resta l\'ordine di arrivo', () => {
    const list = [row(1, { freq_hz: 1500 }), row(2, { freq_hz: 1500 }), row(3, { freq_hz: 900 })];
    expect(sortDecodes(list, { col: 'freq', dir: 'asc' }).map((d) => d.id)).toEqual([3, 1, 2]);
    expect(sortDecodes(list, { col: 'freq', dir: 'desc' }).map((d) => d.id)).toEqual([1, 2, 3]);
  });

  it('per nominativo usa chi trasmette e per paese mette in fondo i paesi sconosciuti', () => {
    const list = [row(1, { text: 'CQ W1AW FN31', country: 'United States' }), row(2, { text: 'IU3ABC K1ABC -10', country: null }), row(3, { text: 'CQ DL1XX JO40', country: 'Germany' })];
    expect(sortDecodes(list, { col: 'country', dir: 'asc' }).map((d) => d.id)).toEqual([3, 1, 2]);
    expect(sortDecodes(list, { col: 'country', dir: 'desc' }).map((d) => d.id)).toEqual([1, 3, 2]);
    expect(sortDecodes(list, { col: 'msg', dir: 'asc' }).map((d) => d.id)).toEqual([3, 2, 1]);
  });

  it('il nuovo arrivo trova il suo posto nell\'ordine scelto', () => {
    const state = { col: 'snr', dir: 'desc' } as const;
    const before = sortDecodes([row(1, { snr: -5 }), row(2, { snr: -20 })], state);
    const after = sortDecodes([...before, row(3, { snr: -1 })], state);
    expect(after.map((d) => d.id)).toEqual([3, 1, 2]);
  });

  it('l\'ordine si ricorda per finestra e un valore strano o un archivio rotto danno l\'ordine di arrivo', () => {
    const mem = new Map<string, string>();
    const storage = { getItem: (k: string) => mem.get(k) ?? null, setItem: (k: string, v: string) => void mem.set(k, v), removeItem: (k: string) => void mem.delete(k) };
    saveSort(storage, 'win.a', { col: 'dt', dir: 'desc' });
    expect(readSort(storage, 'win.a')).toEqual({ col: 'dt', dir: 'desc' });
    expect(readSort(storage, 'win.b')).toBeNull();
    saveSort(storage, 'win.a', null);
    expect(readSort(storage, 'win.a')).toBeNull();
    mem.set('win.c.sort', '{"col":"boh","dir":"up"}');
    expect(readSort(storage, 'win.c')).toBeNull();
    mem.set('win.d.sort', 'non json');
    expect(readSort(storage, 'win.d')).toBeNull();
    expect(readSort(null, 'x')).toBeNull();
    expect(() => saveSort({ setItem: () => { throw new Error('pieno'); }, removeItem: () => {} }, 'x', { col: 'snr', dir: 'asc' })).not.toThrow();
  });
});
