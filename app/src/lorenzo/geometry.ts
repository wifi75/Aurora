import { sunPosition, terminatorLat, type SunPoint } from '../lib/terminator';

/** Proiezione equirettangolare (la stessa delle foto NASA, 360° × 180°): da latitudine e longitudine al punto nel riquadro. */
export function project(lat: number, lon: number, w: number, h: number): { x: number; y: number } {
  const l = ((((lon + 180) % 360) + 360) % 360) - 180;
  return { x: ((l + 180) / 360) * w, y: ((90 - lat) / 180) * h };
}

const RAD = Math.PI / 180;

/** Altezza del Sole (gradi) in un punto. */
function sunAltitude(lat: number, lon: number, sun: SunPoint): number {
  return Math.asin(Math.sin(lat * RAD) * Math.sin(sun.lat * RAD) + Math.cos(lat * RAD) * Math.cos(sun.lat * RAD) * Math.cos((lon - sun.lon) * RAD)) / RAD;
}

/**
 * Oscuramento della notte (0 giorno, 1 notte piena) per l'altezza del Sole: penombra stretta in tre fasce (crepuscolo civile, nautico e
 * astronomico compressi in 6°), cosi' l'ombra ha un bordo pulito e quasi netto ma non a gradino.
 */
export function nightShade(alt: number): number {
  if (alt >= 0) return 0;
  if (alt > -2) return 0.55 * (-alt / 2);
  if (alt > -4) return 0.55 + 0.25 * ((-alt - 2) / 2);
  if (alt > -6) return 0.8 + 0.2 * ((-alt - 4) / 2);
  return 1;
}

/** La maschera della notte su una griglia (`w` × `h`, una cella per punto, 360° × 180°): 0 di giorno, 255 a notte piena. */
export function nightMask(date: Date, w: number, h: number): Uint8ClampedArray {
  const sun = sunPosition(date);
  const out = new Uint8ClampedArray(w * h);
  for (let j = 0; j < h; j++) {
    const lat = 90 - ((j + 0.5) / h) * 180;
    for (let i = 0; i < w; i++) {
      const lon = ((i + 0.5) / w) * 360 - 180;
      out[j * w + i] = Math.round(nightShade(sunAltitude(lat, lon, sun)) * 255);
    }
  }
  return out;
}

/** La linea del terminatore tracciata per colonna di longitudine, da -180 a 180 (nessuna spezzatura ai poli o al cambio di data). */
export function terminatorLine(date: Date, step = 2): { lat: number; lon: number }[] {
  const sun = sunPosition(date);
  const out: { lat: number; lon: number }[] = [];
  for (let lon = -180; lon <= 180; lon += step) out.push({ lat: terminatorLat(lon, sun), lon });
  return out;
}

/** Il punto sotto la Luna (formule semplici, errore di circa un grado: basta per il pallino sulla mappa). */
export function moonPosition(date: Date): SunPoint {
  const d = date.getTime() / 86_400_000 + 2_440_587.5 - 2_451_545.0;
  const L = (218.316 + 13.176396 * d) * RAD;
  const M = (134.963 + 13.064993 * d) * RAD;
  const F = (93.272 + 13.22935 * d) * RAD;
  const lonEcl = L + 6.289 * RAD * Math.sin(M);
  const latEcl = 5.128 * RAD * Math.sin(F);
  const eps = 23.439 * RAD;
  const ra = Math.atan2(Math.sin(lonEcl) * Math.cos(eps) - Math.tan(latEcl) * Math.sin(eps), Math.cos(lonEcl));
  const dec = Math.asin(Math.sin(latEcl) * Math.cos(eps) + Math.cos(latEcl) * Math.sin(eps) * Math.sin(lonEcl));
  const gmst = (280.46061837 + 360.98564736629 * d) % 360;
  let lon = (ra / RAD - gmst) % 360;
  if (lon > 180) lon -= 360;
  if (lon < -180) lon += 360;
  return { lat: dec / RAD, lon };
}

/** Le misure del riquadro 2:1 piu' grande che sta in `boxW` × `boxH`, centrato. */
export function fitWorld(boxW: number, boxH: number): { x: number; y: number; w: number; h: number } {
  const w = Math.min(boxW, boxH * 2);
  const h = w / 2;
  return { x: (boxW - w) / 2, y: (boxH - h) / 2, w, h };
}

/** La fascia utile della mappa a schermo pieno: dalle terre artiche abitate all'estremo sud del Sudamerica. */
export const LAT_TOP = 75;
export const LAT_BOT = -60;

export interface World {
  /** Origine (bordo sinistro, polo nord) della mappa intera di 360° × 180°, in pixel del riquadro; `x` sta in (-w, 0]. */
  x: number;
  y: number;
  w: number;
  h: number;
}

/**
 * La mappa che RIEMPIE il riquadro (nessuna banda vuota): la fascia utile copre almeno l'altezza, la larghezza si ripete in orizzontale;
 * `zoom` ≥ 1 ingrandisce attorno al centro (`cLon`, `cLat`). La latitudine si ferma in modo che non escano mai i bordi della foto.
 */
/** Quanto si puo' rimpicciolire la mappa rispetto a quella che riempie il riquadro (1 = riempie). */
export const ZOOM_OUT_MIN_FACTOR = 0.35;
const ZOOM_OUT_MIN_FACTOR_MAX = 64;

export function coverWorld(boxW: number, boxH: number, zoom = 1, cLon = 0, cLat = (LAT_TOP + LAT_BOT) / 2): World {
  const span = (LAT_TOP - LAT_BOT) / 180;
  const h = Math.max(boxH / span, boxW / 2) * Math.min(ZOOM_OUT_MIN_FACTOR_MAX, Math.max(ZOOM_OUT_MIN_FACTOR, zoom));
  const w = 2 * h;
  let y = boxH / 2 - ((90 - cLat) / 180) * h;
  const yMax = -((90 - LAT_TOP) / 180) * h;
  const yMin = boxH - ((90 - LAT_BOT) / 180) * h;
  // mappa piu' bassa del riquadro (zoom indietro): resta al centro, con il fondo scuro sopra e sotto
  y = yMin > yMax ? (yMin + yMax) / 2 : Math.min(yMax, Math.max(yMin, y));
  let x = boxW / 2 - ((cLon + 180) / 360) * w;
  x = (((x % w) + w) % w) - w;
  if (x <= -w) x += w;
  return { x, y, w, h };
}

/** Da latitudine e longitudine al punto nel riquadro, con la ripetizione orizzontale della mappa. */
export function toScreen(world: World, lat: number, lon: number): { x: number; y: number } {
  const q = project(lat, lon, world.w, world.h);
  let x = world.x + q.x;
  if (x < 0) x += world.w;
  return { x, y: world.y + q.y };
}

/** Dal punto nel riquadro a latitudine e longitudine. */
export function fromScreen(world: World, x: number, y: number): { lat: number; lon: number } {
  let lon = ((x - world.x) / world.w) * 360 - 180;
  lon = ((((lon + 180) % 360) + 360) % 360) - 180;
  return { lat: 90 - ((y - world.y) / world.h) * 180, lon };
}

/** Il centro (latitudine e longitudine) del riquadro con quella mappa: per ripartire da li' dopo uno zoom o uno spostamento. */
export function centerOf(world: World, boxW: number, boxH: number): { lat: number; lon: number } {
  return fromScreen(world, boxW / 2, boxH / 2);
}
