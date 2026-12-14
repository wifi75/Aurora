import { describe, expect, it } from 'vitest';
import { buildCq, cleanLabel, CQ_MODIFIER_KEY, DEFAULT_PRESETS, isValidCqModifier, normalizeCqModifier, readCqModifier, saveCqModifier } from './cqModifier';

const mem = (init: Record<string, string> = {}) => {
  const data = { ...init };
  return { getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => void (data[k] = v), data };
};

describe('modificatore del CQ', () => {
  it('normalizza: maiuscolo e senza spazi', () => {
    expect(normalizeCqModifier(' p o t a ')).toBe('POTA');
  });

  it('ammette vuoto, 1-4 lettere o 3 cifre', () => {
    for (const ok of ['', 'S', 'DX', 'POTA', '000']) expect(isValidCqModifier(ok)).toBe(true);
    for (const bad of ['POTAX', '12', '1234', 'A1', 'D-X', 'ÀB']) expect(isValidCqModifier(bad)).toBe(false);
  });

  it('le scelte di fabbrica di una volta salvate passano a DX, IOTA, POTA', () => {
    const s = mem({ [CQ_MODIFIER_KEY]: JSON.stringify({ last: '', presets: ['POTA', 'DX', 'SOTA'], labels: ['', '', ''] }) });
    expect(readCqModifier(s).presets).toEqual(['DX', 'IOTA', 'POTA']);
    // chi le ha cambiate le tiene
    const own = mem({ [CQ_MODIFIER_KEY]: JSON.stringify({ last: '', presets: ['POTA', 'DX', 'WWFF'], labels: ['', '', ''] }) });
    expect(readCqModifier(own).presets).toEqual(['POTA', 'DX', 'WWFF']);
  });

  it('compone il CQ standard con il modificatore', () => {
    expect(buildCq('pota', 'IU3ABC', 'IO91wm')).toEqual({ ok: true, text: 'CQ POTA IU3ABC IO91' });
    expect(buildCq('', 'IU3ABC', 'IO91wm')).toEqual({ ok: true, text: '' });
    expect(buildCq('POTAX', 'IU3ABC', 'IO91wm')).toEqual({ ok: false, reason: 'invalid' });
    expect(buildCq('POTA', 'PJ4/IU3ABC', 'IO91wm')).toEqual({ ok: false, reason: 'nonstandard' });
  });

  it('ricorda ultimo valore e scelte, e riconvalida quando rilegge', () => {
    const s = mem();
    expect(readCqModifier(s)).toEqual({ last: '', presets: DEFAULT_PRESETS, labels: ['', '', ''] });
    saveCqModifier(s, { last: 'WWFF', presets: ['POTA', '', '001'], labels: ['', '', ''] });
    expect(readCqModifier(s)).toEqual({ last: 'WWFF', presets: ['POTA', '', '001'], labels: ['', '', ''] });
    const broken = mem({ [CQ_MODIFIER_KEY]: JSON.stringify({ last: 'TROPPO', presets: ['ok', 'x-y', 7] }) });
    expect(readCqModifier(broken)).toEqual({ last: '', presets: ['OK', '', ''], labels: ['', '', ''] });
    expect(readCqModifier(mem({ [CQ_MODIFIER_KEY]: '{rotto' }))).toEqual({ last: '', presets: DEFAULT_PRESETS, labels: ['', '', ''] });
  });

  it('l’etichetta del tastino è libera (8 caratteri) e il testo resta validato', () => {
    const s = mem();
    saveCqModifier(s, { last: '', presets: ['POTA', 'DX', 'SOTA'], labels: ['Parco', '', 'x'.repeat(20)] });
    expect(readCqModifier(s).labels).toEqual(['Parco', '', 'xxxxxxxx']);
    expect(cleanLabel('  a   b ')).toBe('a b');
  });
});
