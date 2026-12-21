import { describe, expect, it } from 'vitest';
import { markToneOnly, takeToneOnly } from './sstvBus';

describe('sstvBus: solo il tono', () => {
  it('senza segno, la trasmissione finita non era il solo tono', () => {
    expect(takeToneOnly()).toBe(false);
  });
  it('segnato, si legge una volta sola', () => {
    markToneOnly(1_000);
    expect(takeToneOnly(2_000)).toBe(true);
    expect(takeToneOnly(2_100)).toBe(false);
  });
  it('un segno vecchio (richiesta fallita, fine mai arrivata) non vale per una trasmissione dopo', () => {
    markToneOnly(1_000);
    expect(takeToneOnly(1_000 + 31_000)).toBe(false);
  });
});
