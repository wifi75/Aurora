/** Sequenza RX/TX dell'EME: il ciclo dura due periodi, la stazione a est trasmette nel primo e quella a ovest nel secondo. */

export type MoonSide = 'east' | 'west';

export interface MoonSequence {
  /** Si trasmette in questo periodo. */
  tx: boolean;
  /** 0 = primo periodo del ciclo, 1 = secondo. */
  index: 0 | 1;
  /** Secondi (interi, da 1 a `periodS`) al prossimo cambio TX/RX. */
  secondsLeft: number;
  /** Secondi (interi) alla fine del ciclo di due periodi. */
  cycleLeft: number;
}

/** Lo stato della sequenza all'istante `nowMs` (ms Unix, orologio UTC): `periodS` e' la durata di un periodo (60 s di base). */
export function moonSequence(nowMs: number, side: MoonSide, periodS = 60): MoonSequence {
  const period = Math.max(1, Math.round(periodS)) * 1000;
  const pos = ((nowMs % (2 * period)) + 2 * period) % (2 * period);
  const index = pos < period ? 0 : 1;
  const intoPeriod = pos - index * period;
  const secondsLeft = Math.ceil((period - intoPeriod) / 1000);
  const cycleLeft = Math.ceil((2 * period - pos) / 1000);
  return { tx: (index === 0) === (side === 'east'), index, secondsLeft, cycleLeft };
}

/** Da che parte siamo rispetto al corrispondente: chi sta piu' a est (la differenza di longitudine, riportata fra -180 e 180, e' positiva). */
export function sideAgainst(myLonDeg: number, dxLonDeg: number): MoonSide {
  const d = ((myLonDeg - dxLonDeg + 540) % 360) - 180;
  return d >= 0 ? 'east' : 'west';
}

/** m:ss del tempo che manca. */
export function mmss(seconds: number): string {
  const s = Math.max(0, Math.round(seconds));
  return `${Math.floor(s / 60)}:${String(s % 60).padStart(2, '0')}`;
}
