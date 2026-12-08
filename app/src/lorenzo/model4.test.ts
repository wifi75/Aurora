import { describe, expect, it } from 'vitest';
import { DEFAULT_KEYS, bandActivity, busiestBands, defaultLorenzoPrefs, dtOut, expandMacro, keyAction, pushPopup, readLorenzoPrefs, validFreeText, type PopupAlert } from './model';

const key = (k: string, mod: Partial<{ ctrlKey: boolean; altKey: boolean; metaKey: boolean }> = {}) => ({ key: k, ctrlKey: false, altKey: false, metaKey: false, ...mod });

describe('tasti rapidi', () => {
  it('trova l’azione del tasto, senza distinguere maiuscole', () => {
    expect(keyAction(key('Enter'), DEFAULT_KEYS)).toBe('reply');
    expect(keyAction(key('I'), DEFAULT_KEYS)).toBe('ignore');
    expect(keyAction(key('v'), DEFAULT_KEYS)).toBe('view');
    expect(keyAction(key('x'), DEFAULT_KEYS)).toBeNull();
  });
  it('con Ctrl, Alt o Meta il tasto resta al sistema', () => {
    expect(keyAction(key('w', { ctrlKey: true }), DEFAULT_KEYS)).toBeNull();
    expect(keyAction(key('w', { altKey: true }), DEFAULT_KEYS)).toBeNull();
  });
  it('le preferenze tengono solo tasti validi', () => {
    const p = readLorenzoPrefs({ getItem: () => JSON.stringify({ keys: { reply: 'c', ignore: '', wanted: 42 }, dtMax: 9, macros: ['tnx 73', '', 7] }) });
    expect(p.keys).toEqual({ ...DEFAULT_KEYS, reply: 'c' });
    expect(p.dtMax).toBe(5);
    expect(p.macros).toEqual(['TNX 73']);
    expect(defaultLorenzoPrefs().popupWindow).toBe(true);
  });
});

describe('DT e testo libero', () => {
  it('dtOut confronta il valore assoluto', () => {
    expect(dtOut(1.2, 1)).toBe(true);
    expect(dtOut(-1.2, 1)).toBe(true);
    expect(dtOut(0.9, 1)).toBe(false);
    expect(dtOut(Number.NaN, 1)).toBe(false);
  });
  it('il testo libero rispetta le regole del motore', () => {
    expect(validFreeText('TNX QSL 73')).toBe(true);
    expect(validFreeText('IU3ABC 73')).toBe(true);
    expect(validFreeText('PSE QSL VIA BURO')).toBe(false);
    expect(validFreeText('tnx')).toBe(false);
    expect(validFreeText('TNX!')).toBe(false);
    expect(validFreeText('')).toBe(false);
  });
  it('expandMacro mette il nominativo', () => {
    expect(expandMacro('{call} 73', 'IU3ABC')).toBe('IU3ABC 73');
    expect(expandMacro('tnx  {CALL}', 'K1ABC')).toBe('TNX K1ABC');
  });
});

describe('attivita’ per banda', () => {
  const now = 10_000_000;
  it('conta stazioni diverse dai decode dell’ultima ora e dagli spot recenti', () => {
    const rows = [
      { ts_ms: now - 1000, band: '20m', call: 'JA1XYZ' },
      { ts_ms: now - 2000, band: '20m', call: 'ja1xyz' },
      { ts_ms: now - 3000, band: '20M', call: 'K1ABC' },
      { ts_ms: now - 4_000_000, band: '40m', call: 'DL2ABC' },
      { ts_ms: now - 1000, band: '20m', call: null },
    ];
    const spots = [
      { received_ms: now - 60_000, band: '40m', dx_call: 'VK3ZZ' },
      { received_ms: now - 2_000_000, band: '40m', dx_call: 'ZS6AA' },
    ];
    const a = bandActivity(rows, spots, now);
    expect(a.find((x) => x.band === '20m')).toEqual({ band: '20m', decoded: 2, spotted: 0 });
    expect(a.find((x) => x.band === '40m')).toEqual({ band: '40m', decoded: 0, spotted: 1 });
    expect(busiestBands(a).map((x) => x.band)).toEqual(['20m', '40m']);
    expect(busiestBands(bandActivity([], [], now))).toEqual([]);
  });
});

describe('finestrella degli avvisi', () => {
  const al = (call: string, at: number): PopupAlert => ({ call, kind: 'dxcc', country: null, snr: 0, band: '20m', at, decodeId: at });
  it('i nuovi in cima, senza doppioni, al massimo otto', () => {
    const list = pushPopup([al('A1A', 1), al('B1B', 2)], [al('B1B', 3), al('C1C', 4)]);
    expect(list.map((a) => [a.call, a.at])).toEqual([
      ['B1B', 3],
      ['C1C', 4],
      ['A1A', 1],
    ]);
    const many = pushPopup([], Array.from({ length: 12 }, (_, i) => al(`K${i}A`, i)));
    expect(many).toHaveLength(8);
  });
});
