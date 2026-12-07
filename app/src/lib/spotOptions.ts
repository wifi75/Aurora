import { browserStorage } from './theme';

const KEY = 'aurora.spot.openPage';

/**
 * «Apri la pagina del modo»: con la scelta accesa un clic su uno spot del DX Cluster porta alla pagina di quel modo (CW, RTTY e PSK nella pagina
 * dei modi testuali, FT8 e FT4 in quella principale) e non solo alla sua frequenza. Spenta di base: come prima, la pagina in cui si e' resta.
 */
export function readOpenModePage(): boolean {
  try {
    return browserStorage()?.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

export function writeOpenModePage(on: boolean): void {
  try {
    browserStorage()?.setItem(KEY, on ? '1' : '0');
  } catch {
    // senza archivio la scelta non si ricorda, ma il cluster funziona lo stesso
  }
}

/** Dove porta uno spot con «Apri la pagina del modo» acceso: `text` (pagina dei modi testuali), `main` (pagina principale), `none` (resta dov'e'). */
export function pageForSpot(textMode: string | null, spotMode: string | null | undefined): 'text' | 'main' | 'none' {
  if (textMode !== null) return 'text';
  const m = (spotMode ?? '').toUpperCase();
  return m === 'FT8' || m === 'FT4' ? 'main' : 'none';
}

const RADIO_MODE_KEY = 'aurora.spot.radioMode';

/** I collegamenti CAT che sanno scrivere il modo di uno spot (#175): Hamlib, Cat4OM, OmniRig e TCI. FT-991(A) Link e Ham Radio Deluxe no. */
export function writesSpotRadioMode(backend: string | null | undefined): boolean {
  return backend === 'hamlib' || backend === 'cat4om' || backend === 'omnirig' || backend === 'tci';
}

/**
 * «Al clic su uno spot imposta anche il modo della radio» (#175): con la scelta accesa un clic su uno spot SSB, CW, FM o AM porta la radio
 * anche nel modo dello spot, oltre che sulla sua frequenza. Spenta di fabbrica: Aurora non cambia da sola lo stato della radio. Resta su
 * questo dispositivo (il telefono la ha spenta).
 */
export function readSpotRadioMode(): boolean {
  try {
    return browserStorage()?.getItem(RADIO_MODE_KEY) === '1';
  } catch {
    return false;
  }
}

export function writeSpotRadioMode(on: boolean): void {
  try {
    browserStorage()?.setItem(RADIO_MODE_KEY, on ? '1' : '0');
  } catch {
    // senza archivio la scelta non si ricorda: resta spenta
  }
}

/** I 60 m (5,25-5,45 MHz): si lavorano in USB anche se sono sotto i 10 MHz. */
function isSixtyMetres(hz: number): boolean {
  return hz >= 5_250_000 && hz <= 5_450_000;
}

/**
 * Il modo della radio per uno spot (#175): SSB in LSB sotto i 10 MHz (60 m in USB) e in USB da 10 MHz in su, CW, FM e AM come sono.
 * `null` per tutti gli altri modi (FT8, FT4, RTTY, PSK...) e per gli spot senza modo: li' vale il comportamento di sempre e «Modo scritto
 * nella radio».
 */
export function radioModeForSpot(spotMode: string | null | undefined, hz: number): 'USB' | 'LSB' | 'CW' | 'FM' | 'AM' | null {
  const m = (spotMode ?? '').trim().toUpperCase();
  if (m === 'SSB' || m === 'PH' || m === 'PHONE') return hz < 10_000_000 && !isSixtyMetres(hz) ? 'LSB' : 'USB';
  if (m === 'USB' || m === 'LSB' || m === 'CW' || m === 'FM' || m === 'AM') return m;
  return null;
}
