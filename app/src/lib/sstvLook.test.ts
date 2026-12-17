import { beforeEach, describe, expect, it } from 'vitest';
import { clampLook, DEFAULT_LOOK, loadLook, LOOK_MAX, LOOK_MIN, lookFilter, saveLook } from './sstvLook';

describe('luminosita\' e contrasto del visore SSTV', () => {
  beforeEach(() => window.localStorage.clear());

  it('di fabbrica 115 % per entrambi, con il filtro applicato', () => {
    expect(DEFAULT_LOOK).toEqual({ brightness: 1.15, contrast: 1.15 });
    expect(loadLook()).toEqual(DEFAULT_LOOK);
    expect(lookFilter(DEFAULT_LOOK)).toBe('brightness(1.15) contrast(1.15)');
    // 115 % sta dentro i limiti, lontano dal bordo, e si torna a 100 % a mano
    expect(DEFAULT_LOOK.brightness).toBeLessThan(LOOK_MAX - 0.3);
    expect(DEFAULT_LOOK.brightness).toBeGreaterThan(LOOK_MIN);
  });

  it('solo 100 % e 100 % non mettono filtri', () => {
    expect(lookFilter({ brightness: 1, contrast: 1 })).toBeUndefined();
    expect(lookFilter({ brightness: 1.3, contrast: 1 })).toBe('brightness(1.3) contrast(1)');
    expect(lookFilter({ brightness: 1, contrast: 0.7 })).toBe('brightness(1) contrast(0.7)');
  });

  it('i valori si ricordano, 100 % scelto a mano compreso, e Ripristina torna a 115 %', () => {
    saveLook({ brightness: 1.2, contrast: 0.8 });
    expect(loadLook()).toEqual({ brightness: 1.2, contrast: 0.8 });
    saveLook({ brightness: 1, contrast: 1 });
    expect(loadLook()).toEqual({ brightness: 1, contrast: 1 });
    saveLook(DEFAULT_LOOK);
    expect(window.localStorage.getItem('aurora-sstv-brightness')).toBeNull();
    expect(loadLook()).toEqual(DEFAULT_LOOK);
  });

  it('chi aveva gia\' salvato un valore lo conserva', () => {
    window.localStorage.setItem('aurora-sstv-brightness', '0.9');
    expect(loadLook()).toEqual({ brightness: 0.9, contrast: 1.15 });
  });

  it('valori fuori misura o rovinati restano nei limiti', () => {
    expect(clampLook(3)).toBe(1.5);
    expect(clampLook(0.1)).toBe(0.5);
    window.localStorage.setItem('aurora-sstv-contrast', 'abc');
    expect(loadLook().contrast).toBe(1.15);
  });
});
