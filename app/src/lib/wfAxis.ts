/**
 * Cascata orizzontale dei modi meteor scatter (#202): il tempo scorre in orizzontale (le righe nuove entrano da destra) e la frequenza
 * sta sull'asse verticale (le basse in basso), come il grafico veloce di WSJT-X in MSK144. Qui le mappature pure fra frequenza, tempo e
 * posizione, usate dalla cascata, dalle barre Rx/Tx e dalla scala.
 */

/** I modi per meteor scatter in cui la cascata orizzontale vale (se l'opzione e' accesa). FSK441 non c'e' ancora in Aurora. */
export const METEOR_MODES: ReadonlySet<string> = new Set(['MSK144', 'FSK441']);

/** La cascata e' orizzontale: opzione accesa e modo per meteor scatter. Gli altri modi restano sempre come prima. */
export function isHorizontalWaterfall(mode: string | undefined, option: boolean): boolean {
  return option && METEOR_MODES.has((mode ?? '').toUpperCase());
}

/** Posizione (0-100) dall'alto di una frequenza sull'asse verticale: le frequenze alte in alto. */
export function topPercent(hz: number, fMinHz: number, fMaxHz: number): number {
  if (!(fMaxHz > fMinHz)) return 100;
  const frac = Math.min(1, Math.max(0, (hz - fMinHz) / (fMaxHz - fMinHz)));
  return (1 - frac) * 100;
}

/** Frequenza (Hz interi) a una posizione 0-1 dall'alto dell'asse verticale. */
export function hzAtTop(fractionFromTop: number, fMinHz: number, fMaxHz: number): number {
  const frac = Math.min(1, Math.max(0, fractionFromTop));
  return Math.round(fMaxHz - frac * (fMaxHz - fMinHz));
}

/**
 * Secondi mostrati sulla larghezza: una riga per pixel del canvas (meno se piu' largo dell'anello, `rowsPerPixel`), ciascuna lunga
 * `rowSecs` (durata di una riga con N Avg 1) per N Avg.
 */
export function visibleSecs(widthDevicePx: number, rowsPerPx: number, rowSecs: number, navg: number): number {
  if (!(widthDevicePx > 0) || !(rowsPerPx > 0) || !(rowSecs > 0)) return 0;
  return widthDevicePx * rowsPerPx * rowSecs * Math.max(1, navg);
}

/** Posizione (0-100) da sinistra di un istante `agoSecs` secondi fa: adesso e' il bordo destro. */
export function leftPercentAgo(agoSecs: number, spanSecs: number): number {
  if (!(spanSecs > 0)) return 100;
  return Math.min(1, Math.max(0, 1 - agoSecs / spanSecs)) * 100;
}

/** Le tacche del tempo: una ogni `stepSecs` secondi a ritroso da adesso, finche' stanno nella larghezza. */
export function timeTicks(spanSecs: number, stepSecs: number): Array<{ secs: number; left: number }> {
  if (!(spanSecs > 0) || !(stepSecs > 0)) return [];
  const ticks: Array<{ secs: number; left: number }> = [];
  for (let s = stepSecs; s <= spanSecs; s += stepSecs) ticks.push({ secs: s, left: leftPercentAgo(s, spanSecs) });
  return ticks;
}

/** Il passo delle tacche del tempo: circa 6-10 tacche sulla larghezza, a numeri tondi (1, 2, 5, 10, 15, 30, 60 s). */
export function timeStep(spanSecs: number): number {
  for (const step of [1, 2, 5, 10, 15, 30, 60, 120, 300]) if (spanSecs / step <= 10) return step;
  return 600;
}
