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
export const NEUTRAL_LOOK: SstvLook = { brightness: 1, contrast: 1 };

const KEY_BRIGHT = 'aurora-sstv-brightness';
const KEY_CONTRAST = 'aurora-sstv-contrast';

export function clampLook(v: number): number {
  if (!Number.isFinite(v)) return 1;
  return Math.min(LOOK_MAX, Math.max(LOOK_MIN, Math.round(v * 100) / 100));
}

/** Il filtro CSS da mettere sul canvas; con i valori di fabbrica nessun filtro. */
export function lookFilter(look: SstvLook): string | undefined {
  if (look.brightness === 1 && look.contrast === 1) return undefined;
  return `brightness(${look.brightness}) contrast(${look.contrast})`;
}

function readOne(key: string): number {
  try {
    const raw = window.localStorage.getItem(key);
    return raw === null ? 1 : clampLook(Number(raw));
  } catch {
    return 1;
  }
}

export function loadLook(): SstvLook {
  return { brightness: readOne(KEY_BRIGHT), contrast: readOne(KEY_CONTRAST) };
}

export function saveLook(look: SstvLook): void {
  try {
    if (look.brightness === 1) window.localStorage.removeItem(KEY_BRIGHT);
    else window.localStorage.setItem(KEY_BRIGHT, String(look.brightness));
    if (look.contrast === 1) window.localStorage.removeItem(KEY_CONTRAST);
    else window.localStorage.setItem(KEY_CONTRAST, String(look.contrast));
  } catch {
    // senza archivio i valori non si ricordano, ma il visore cambia lo stesso
  }
}
