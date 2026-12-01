import { describe, expect, it } from 'vitest';
import { WORLD_SHIFTS, darker, shiftPath } from './worldCopies';
import { LIGHT_PALETTE, contrastRatio } from './politicalMap';

describe('copie del mondo', () => {
  it('tre copie: a sinistra, al centro e a destra', () => {
    expect(WORLD_SHIFTS).toEqual([-360, 0, 360]);
  });

  it('sposta solo la longitudine', () => {
    expect(shiftPath([[10, 170], [20, -175]], 360)).toEqual([[10, 530], [20, 185]]);
  });
});

describe('bordo dei quadrati sulle carte chiare', () => {
  it('scurisce il colore e lascia stare cio\' che non e\' #rrggbb', () => {
    expect(darker('#ffe14a')).toBe('#807125');
    expect(darker('#ffffff', 0)).toBe('#ffffff');
    expect(darker('var(--x)')).toBe('var(--x)');
  });

  it('il bordo giallo si distingue da ogni paese e dal mare della carta chiara', () => {
    for (const bg of [...LIGHT_PALETTE.lands, LIGHT_PALETTE.ocean]) expect(contrastRatio(darker('#ffe14a'), bg), bg).toBeGreaterThan(3);
  });
});
