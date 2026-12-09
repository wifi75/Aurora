/**
 * Sintonia dal display della frequenza (#173): rotellina del mouse sulle cifre (il passo e' quello della cifra sotto il puntatore, come
 * sui display delle radio) e frequenza scritta a mano. Qui solo la logica, senza React: il display la usa in RadioDisplayHeader.
 */

/** Limiti accettati dal display: da 0,1 a 1500 MHz. */
export const MIN_TUNE_HZ = 100_000;
export const MAX_TUNE_HZ = 1_500_000_000;

/** Attesa dopo l'ultimo scatto della rotella prima di mandare il comando alla radio (gli scatti si sommano). */
export const WHEEL_SEND_MS = 300;

/** Attributo delle cifre del display che si possono girare: il valore e' il passo in Hz della cifra. */
export const TUNE_STEP_ATTR = 'data-tune-step';
/** Attributo del contenitore del display in testata: fuori (anteprime delle Impostazioni) le cifre non sintonizzano. */
export const TUNE_ROOT_ATTR = 'data-tune-root';

export function clampTuneHz(hz: number): number {
  return Math.min(MAX_TUNE_HZ, Math.max(MIN_TUNE_HZ, Math.round(hz)));
}

/**
 * Il passo in Hz di ogni carattere di una frequenza scritta come sul display (`21.074.00` o `21.074.000`); null per punti e trattini.
 * Con due cifre dopo l'ultimo punto l'ultima cifra vale 10 Hz, con tre vale 1 Hz.
 */
export function digitSteps(text: string): (number | null)[] {
  const chars = [...text];
  const lastDot = text.lastIndexOf('.');
  const tail = lastDot >= 0 ? text.length - lastDot - 1 : 0;
  let step = tail === 2 ? 10 : 1;
  const out: (number | null)[] = new Array(chars.length).fill(null);
  for (let i = chars.length - 1; i >= 0; i--) {
    if (!/[0-9]/.test(chars[i] ?? '')) continue;
    out[i] = step;
    step *= 10;
  }
  return out;
}

export type ParsedFrequency = { ok: true; hz: number } | { ok: false; error: 'empty' | 'format' | 'range' };

/**
 * La frequenza scritta a mano. Regole:
 * - virgola e punto valgono uguale; `14.074.00` (come sul display, con due punti) e' in MHz;
 * - con `k`/`khz` o `m`/`mhz` in fondo vale l'unita' scritta;
 * - senza unita': fino a 1500 sono MHz (`14.074`, `144`), oltre sono kHz (`14074`, `7074,5`); per 136 kHz o 475 kHz si scrive `136k`.
 */
export function parseTypedFrequency(input: string): ParsedFrequency {
  let s = input.trim().toLowerCase().replace(/\s+/g, '').replace(/,/g, '.');
  if (!s) return { ok: false, error: 'empty' };
  let unit: 'k' | 'm' | null = null;
  const suffix = /(khz|k|mhz|m)$/.exec(s);
  if (suffix) {
    const word = suffix[1] ?? '';
    unit = word.startsWith('k') ? 'k' : 'm';
    s = s.slice(0, -word.length);
  }
  const dots = (s.match(/\./g) ?? []).length;
  if (dots === 2 && /^\d+\.\d{3}\.\d{1,3}$/.test(s)) {
    // formato del display: MHz.kHz.resto
    const [mhz = '', khz = '', rest = ''] = s.split('.');
    const hz = Number(mhz) * 1_000_000 + Number(khz) * 1000 + Number(rest.padEnd(3, '0'));
    if (unit === 'k') return { ok: false, error: 'format' };
    return hz >= MIN_TUNE_HZ && hz <= MAX_TUNE_HZ ? { ok: true, hz } : { ok: false, error: 'range' };
  }
  if (!/^\d+(\.\d+)?$|^\.\d+$/.test(s)) return { ok: false, error: 'format' };
  const value = Number(s);
  if (!Number.isFinite(value)) return { ok: false, error: 'format' };
  const mhz = unit === 'm' || (unit === null && value <= 1500);
  const hz = Math.round(mhz ? value * 1_000_000 : value * 1000);
  return hz >= MIN_TUNE_HZ && hz <= MAX_TUNE_HZ ? { ok: true, hz } : { ok: false, error: 'range' };
}

/**
 * Somma gli scatti della rotella e manda una sola frequenza dopo una breve pausa. `pending()` e' la frequenza che si vedra' (per il display
 * mentre si gira), `null` quando non c'e' niente in attesa.
 */
export class WheelAccumulator {
  private target: number | null = null;
  private timer: ReturnType<typeof setTimeout> | undefined;

  constructor(
    private readonly send: (hz: number) => void,
    private readonly onChange: (pending: number | null) => void = () => {},
    private readonly delayMs = WHEEL_SEND_MS,
  ) {}

  /** Uno scatto: `direction` +1 sale, -1 scende, del passo della cifra; parte dalla frequenza in attesa o da quella attuale. */
  tick(currentHz: number, stepHz: number, direction: 1 | -1): void {
    const base = this.target ?? currentHz;
    // la cifra sotto il puntatore sale o scende: le cifre piu' basse restano com'erano (come la manopola di una radio)
    this.target = clampTuneHz(base + direction * stepHz);
    this.onChange(this.target);
    clearTimeout(this.timer);
    this.timer = setTimeout(() => this.flush(), this.delayMs);
  }

  pending(): number | null {
    return this.target;
  }

  flush(): void {
    clearTimeout(this.timer);
    const hz = this.target;
    this.target = null;
    this.onChange(null);
    if (hz !== null) this.send(hz);
  }

  cancel(): void {
    clearTimeout(this.timer);
    this.target = null;
    this.onChange(null);
  }
}
