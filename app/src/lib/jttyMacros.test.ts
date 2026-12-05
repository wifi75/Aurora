import { describe, expect, it } from 'vitest';
import { DEFAULT_JTTY_OPTIONS, JTTY_SETS, JTTY_STYLES, currentStyle, readJttyOptions, writeJttyOptions } from './jttyMacros';

describe('JTTY: insiemi di macro e opzioni', () => {
  it('ogni insieme ha F1-F8 e si riconosce', () => {
    for (const s of JTTY_STYLES) {
      expect(JTTY_SETS[s].map((x) => x.name)).toEqual(['F1', 'F2', 'F3', 'F4', 'F5', 'F6', 'F7', 'F8']);
      expect(currentStyle(JTTY_SETS[s])).toBe(s);
    }
    expect(currentStyle(undefined)).toBeNull();
    expect(currentStyle([{ name: 'F1', label: 'x', text: 'y', color: null }])).toBeNull();
  });
  it('le macro iniziano con TX e finiscono con RX', () => {
    for (const s of JTTY_STYLES) for (const x of JTTY_SETS[s]) expect(x.text.startsWith('<TX>') && x.text.endsWith('<RX>')).toBe(true);
  });
  it('le opzioni si salvano e si rileggono, con i valori di base', () => {
    const mem: Record<string, string> = {};
    const st = { getItem: (k: string) => mem[k] ?? null, setItem: (k: string, v: string) => void (mem[k] = v) };
    expect(readJttyOptions(st)).toEqual(DEFAULT_JTTY_OPTIONS);
    writeJttyOptions(st, { chatPrefix: false, clickSetsTx: true });
    expect(readJttyOptions(st)).toEqual({ chatPrefix: false, clickSetsTx: true });
  });
});
