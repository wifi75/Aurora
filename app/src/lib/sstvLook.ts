/**
 * Luminosita' e contrasto del visore SSTV in ricezione (#218): solo un aggiustamento di come si guarda l'immagine
 * (filtro CSS sul canvas). Non cambia la decodifica ne' il file salvato. Si ricordano tra una sessione e l'altra.
 */
export interface SstvLook {
  brightness: number;
  contrast: number;
}

export const LOOK_MIN = 0.5;
export const LOOK_MAX = 1.5;
/** I valori di fabbrica: 115 % per entrambi, l'immagine somiglia a quella degli altri programmi SSTV (#218, Luc). */
export const DEFAULT_BRIGHTNESS = 1.15;
export const DEFAULT_CONTRAST = 1.15;
export const DEFAULT_LOOK: SstvLook = { brightness: DEFAULT_BRIGHTNESS, contrast: DEFAULT_CONTRAST };

const KEY_BRIGHT = 'aurora-sstv-brightness';
const KEY_CONTRAST = 'aurora-sstv-contrast';

export function clampLook(v: number): number {
  if (!Number.isFinite(v)) return 1;
  return Math.min(LOOK_MAX, Math.max(LOOK_MIN, Math.round(v * 100) / 100));
}

/** Il filtro CSS da mettere sul canvas; solo con 100 % e 100 % nessun filtro (i valori di fabbrica, 115 %, lo applicano). */
export function lookFilter(look: SstvLook): string | undefined {
  if (look.brightness === 1 && look.contrast === 1) return undefined;
  return `brightness(${look.brightness}) contrast(${look.contrast})`;
}

function readOne(key: string, fallback: number): number {
  try {
    const raw = window.localStorage.getItem(key);
    const v = raw === null ? Number.NaN : Number(raw);
    return Number.isFinite(v) ? clampLook(v) : fallback;
  } catch {
    return fallback;
  }
}

/** Chi aveva salvato un valore lo ritrova; senza niente di salvato si parte dai valori di fabbrica. */
export function loadLook(): SstvLook {
  return { brightness: readOne(KEY_BRIGHT, DEFAULT_BRIGHTNESS), contrast: readOne(KEY_CONTRAST, DEFAULT_CONTRAST) };
}

export function saveLook(look: SstvLook): void {
  try {
    // si salva solo cio' che e' diverso dai valori di fabbrica (100 % scelto a mano resta salvato)
    if (look.brightness === DEFAULT_BRIGHTNESS) window.localStorage.removeItem(KEY_BRIGHT);
    else window.localStorage.setItem(KEY_BRIGHT, String(look.brightness));
    if (look.contrast === DEFAULT_CONTRAST) window.localStorage.removeItem(KEY_CONTRAST);
    else window.localStorage.setItem(KEY_CONTRAST, String(look.contrast));
  } catch {
    // senza archivio i valori non si ricordano, ma il visore cambia lo stesso
  }
}
