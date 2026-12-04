import { describe, expect, it } from 'vitest';
import { mmss, moonSequence, sideAgainst } from './moonSequence';

describe('sequenza EME', () => {
  it('a est si trasmette nel primo minuto del ciclo di due, a ovest nel secondo', () => {
    expect(moonSequence(0, 'east').tx).toBe(true);
    expect(moonSequence(0, 'west').tx).toBe(false);
    expect(moonSequence(60_000, 'east').tx).toBe(false);
    expect(moonSequence(60_000, 'west').tx).toBe(true);
    expect(moonSequence(120_000, 'east').tx).toBe(true);
  });
  it('conta i secondi al cambio e alla fine del ciclo', () => {
    expect(moonSequence(45_000, 'east')).toEqual({ tx: true, index: 0, secondsLeft: 15, cycleLeft: 75 });
    expect(moonSequence(60_000, 'east').secondsLeft).toBe(60);
    expect(moonSequence(119_500, 'west').secondsLeft).toBe(1);
  });
  it('un periodo di 30 s dimezza il ciclo', () => {
    expect(moonSequence(30_000, 'east', 30).tx).toBe(false);
    expect(moonSequence(10_000, 'east', 30).cycleLeft).toBe(50);
  });
  it('chi e a est ha la longitudine maggiore, anche attraverso la linea del cambio di data', () => {
    expect(sideAgainst(12, 9)).toBe('east');
    expect(sideAgainst(9, 12)).toBe('west');
    expect(sideAgainst(-179, 179)).toBe('east');
    expect(sideAgainst(179, -179)).toBe('west');
  });
  it('formatta m:ss', () => {
    expect(mmss(75)).toBe('1:15');
    expect(mmss(5)).toBe('0:05');
    expect(mmss(-3)).toBe('0:00');
  });
});
