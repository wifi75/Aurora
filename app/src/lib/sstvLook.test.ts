import { beforeEach, describe, expect, it } from 'vitest';
import { clampLook, loadLook, lookFilter, NEUTRAL_LOOK, saveLook } from './sstvLook';

describe('luminosita\' e contrasto del visore SSTV', () => {
  beforeEach(() => window.localStorage.clear());

  it('di fabbrica nessun filtro', () => {
    expect(loadLook()).toEqual(NEUTRAL_LOOK);
    expect(lookFilter(NEUTRAL_LOOK)).toBeUndefined();
  });

  it('un valore cambiato applica il filtro', () => {
    expect(lookFilter({ brightness: 1.3, contrast: 1 })).toBe('brightness(1.3) contrast(1)');
    expect(lookFilter({ brightness: 1, contrast: 0.7 })).toBe('brightness(1) contrast(0.7)');
  });

  it('i valori si ricordano e Ripristina li toglie', () => {
    saveLook({ brightness: 1.2, contrast: 0.8 });
    expect(loadLook()).toEqual({ brightness: 1.2, contrast: 0.8 });
    saveLook(NEUTRAL_LOOK);
    expect(window.localStorage.getItem('aurora-sstv-brightness')).toBeNull();
    expect(loadLook()).toEqual(NEUTRAL_LOOK);
  });

  it('valori fuori misura o rovinati restano nei limiti', () => {
    expect(clampLook(3)).toBe(1.5);
    expect(clampLook(0.1)).toBe(0.5);
    window.localStorage.setItem('aurora-sstv-contrast', 'abc');
    expect(loadLook().contrast).toBe(1);
  });
});
