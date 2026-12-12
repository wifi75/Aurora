import { beforeEach, describe, expect, it } from 'vitest';
import { applyAppearance, DEFAULT_APPEARANCE, readAppearance, saveAppearance } from './appearance';

describe('righe compatte', () => {
  beforeEach(() => {
    localStorage.clear();
    delete document.documentElement.dataset.compactRows;
  });

  it('di fabbrica sono spente e non mettono nessun attributo', () => {
    expect(DEFAULT_APPEARANCE.compactRows).toBe(false);
    expect(readAppearance().compactRows).toBe(false);
    applyAppearance(document.documentElement, readAppearance());
    expect(document.documentElement.dataset.compactRows).toBeUndefined();
  });

  it('accese mettono data-compact-rows sulla radice, spente lo tolgono', () => {
    applyAppearance(document.documentElement, { ...DEFAULT_APPEARANCE, compactRows: true });
    expect(document.documentElement.dataset.compactRows).toBe('1');
    applyAppearance(document.documentElement, { ...DEFAULT_APPEARANCE, compactRows: false });
    expect(document.documentElement.dataset.compactRows).toBeUndefined();
  });

  it('la scelta si salva e si rilegge; un valore non booleano conta come spento', () => {
    saveAppearance({ ...DEFAULT_APPEARANCE, compactRows: true });
    expect(readAppearance().compactRows).toBe(true);
    localStorage.setItem('aurora-appearance', JSON.stringify({ compactRows: 'si' }));
    expect(readAppearance().compactRows).toBe(false);
  });
});
