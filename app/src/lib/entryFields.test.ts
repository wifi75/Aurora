import { describe, expect, it } from 'vitest';
import { DEFAULT_ENTRY_FIELDS, ENTRY_FIELDS_KEY, isDoubleEsc, formatEntryFreq, formatEntryStart, readEntryFields, toggleEntryField, writeEntryFields } from './entryFields';

const store = (v: string | null) => ({ getItem: () => v });

describe('campi extra dell\'inserimento QSO', () => {
  it('senza scelta salvata vale il predefinito sobrio', () => {
    expect(readEntryFields(store(null))).toEqual(['grid', 'freq', 'mode', 'comment']);
    expect(readEntryFields(null)).toEqual([...DEFAULT_ENTRY_FIELDS]);
  });
  it('un valore rovinato torna al predefinito, una scelta vuota resta vuota', () => {
    expect(readEntryFields(store('{non json'))).toEqual([...DEFAULT_ENTRY_FIELDS]);
    expect(readEntryFields(store('"grid"'))).toEqual([...DEFAULT_ENTRY_FIELDS]);
    expect(readEntryFields(store('[]'))).toEqual([]);
  });
  it('scarta gli id sconosciuti e rimette l\'ordine della zona', () => {
    expect(readEntryFields(store('["comment","boh","grid"]'))).toEqual(['grid', 'comment']);
  });
  it('accende e spegne mantenendo l\'ordine', () => {
    expect(toggleEntryField(['grid', 'comment'], 'state', true)).toEqual(['grid', 'state', 'comment']);
    expect(toggleEntryField(['grid', 'state', 'comment'], 'grid', false)).toEqual(['state', 'comment']);
  });
  it('salva e rilegge', () => {
    const m = new Map<string, string>();
    writeEntryFields({ setItem: (k, v) => void m.set(k, v) }, ['state', 'comment']);
    expect(readEntryFields({ getItem: (k) => m.get(k) ?? null })).toEqual(['state', 'comment']);
    expect(m.has(ENTRY_FIELDS_KEY)).toBe(true);
  });
  it('formatta frequenza e inizio', () => {
    expect(formatEntryFreq(14_074_500)).toBe('14.0745');
    expect(formatEntryFreq(0)).toBe('—');
    expect(formatEntryStart(new Date('2026-12-08T14:32:59Z'))).toBe('2026-12-08 14:32');
  });
});

describe('doppio Esc', () => {
  it('vale solo entro la finestra', () => {
    expect(isDoubleEsc(null, 1000)).toBe(false);
    expect(isDoubleEsc(1000, 1400)).toBe(true);
    expect(isDoubleEsc(1000, 1501)).toBe(false);
    expect(isDoubleEsc(1000, 900)).toBe(false);
  });
});
