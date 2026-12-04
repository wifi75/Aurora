import { describe, expect, it } from 'vitest';
import { autoScale } from './uiScale';

describe('autoScale', () => {
  it('sul telefono (sotto i 768 punti) la pagina compatta non si rimpicciolisce', () => {
    expect(autoScale(360)).toBe(1);
    expect(autoScale(390)).toBe(1);
    expect(autoScale(430)).toBe(1);
    expect(autoScale(767)).toBe(1);
  });

  it('sugli schermi di un portatile si parte piu\' piccoli come prima', () => {
    expect(autoScale(1000)).toBe(0.65);
    expect(autoScale(1280)).toBe(0.8);
    expect(autoScale(1920)).toBe(1);
  });
});
