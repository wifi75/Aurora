import { describe, expect, it, vi } from 'vitest';
import { ALERT_OUTPUT_KEY, applyAlertOutput, canChooseAlertOutput, cleanOutputLabel, readAlertOutput, sameDeviceName, writeAlertOutput } from './alertOutput';

function memory(initial: Record<string, string> = {}) {
  const data = { ...initial };
  return {
    getItem: (k: string) => data[k] ?? null,
    setItem: (k: string, v: string) => void (data[k] = v),
    removeItem: (k: string) => void delete data[k],
    data,
  };
}

describe('scheda degli avvisi: scelta salvata', () => {
  it('senza niente salvato, o con un valore rovinato, vale la predefinita', () => {
    expect(readAlertOutput(memory())).toBeNull();
    expect(readAlertOutput(memory({ [ALERT_OUTPUT_KEY]: 'non json' }))).toBeNull();
    expect(readAlertOutput(memory({ [ALERT_OUTPUT_KEY]: '{"id":"default","label":"x"}' }))).toBeNull();
    expect(readAlertOutput(memory({ [ALERT_OUTPUT_KEY]: '{"id":""}' }))).toBeNull();
  });

  it('salva e rilegge la scheda scelta; null toglie la scelta', () => {
    const m = memory();
    writeAlertOutput({ id: 'abc', label: 'Altoparlanti (Realtek)' }, m);
    expect(readAlertOutput(m)).toEqual({ id: 'abc', label: 'Altoparlanti (Realtek)' });
    writeAlertOutput(null, m);
    expect(readAlertOutput(m)).toBeNull();
  });
});

describe('scheda degli avvisi: applicazione', () => {
  it('manda l\'audio sulla scheda scelta, e sulla predefinita con null', async () => {
    const setSinkId = vi.fn().mockResolvedValue(undefined);
    const ctx = { setSinkId } as unknown as AudioContext;
    expect(await applyAlertOutput(ctx, { id: 'abc', label: 'x' })).toBe(true);
    expect(setSinkId).toHaveBeenLastCalledWith('abc');
    expect(await applyAlertOutput(ctx, null)).toBe(true);
    expect(setSinkId).toHaveBeenLastCalledWith('');
  });

  it('se la scheda non c\'e\' piu\' torna alla predefinita e lo dice', async () => {
    const setSinkId = vi.fn().mockRejectedValueOnce(new Error('NotFoundError')).mockResolvedValue(undefined);
    const ok = await applyAlertOutput({ setSinkId } as unknown as AudioContext, { id: 'sparita', label: 'x' });
    expect(ok).toBe(false);
    expect(setSinkId).toHaveBeenLastCalledWith('');
  });

  it('dove il browser non sa scegliere, niente errore: vale solo la predefinita', async () => {
    expect(canChooseAlertOutput({})).toBe(false);
    expect(canChooseAlertOutput({ setSinkId: () => Promise.resolve() })).toBe(true);
    expect(await applyAlertOutput({} as AudioContext, null)).toBe(true);
    expect(await applyAlertOutput({} as AudioContext, { id: 'abc', label: 'x' })).toBe(false);
    expect(await applyAlertOutput(null, null)).toBe(true);
  });
});

describe('scheda degli avvisi: nomi', () => {
  it('toglie il prefisso della voce predefinita', () => {
    expect(cleanOutputLabel('Default - Haut-parleurs (Realtek(R) Audio)')).toBe('Haut-parleurs (Realtek(R) Audio)');
    expect(cleanOutputLabel('Predefinito - Altoparlanti (Realtek)')).toBe('Altoparlanti (Realtek)');
    expect(cleanOutputLabel('Speakers (USB Audio CODEC)')).toBe('Speakers (USB Audio CODEC)');
  });

  it('riconosce la stessa scheda anche se il motore e il browser la scrivono un po\' diverso', () => {
    expect(sameDeviceName('Default - Speakers (USB Audio CODEC )', 'Speakers (USB Audio CODEC )')).toBe(true);
    expect(sameDeviceName('Speakers (3- USB Audio CODEC)', 'Speakers (3- USB Audio CODEC) ')).toBe(true);
    expect(sameDeviceName('Haut-parleurs (Realtek(R) Audio)', 'Haut-parleurs (2- USB Audio Device)')).toBe(false);
    expect(sameDeviceName('', 'Speakers')).toBe(false);
  });
});
