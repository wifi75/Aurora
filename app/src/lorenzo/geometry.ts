import { sunPosition } from '../lib/terminator';

/** Proiezione equirettangolare (la stessa delle foto NASA, 360° × 180°): da latitudine e longitudine al punto nel riquadro. */
export function project(lat: number, lon: number, w: number, h: number): { x: number; y: number } {
  const l = ((((lon + 180) % 360) + 360) % 360) - 180;
  return { x: ((l + 180) / 360) * w, y: ((90 - lat) / 180) * h };
}

const RAD = Math.PI / 180;

/**
 * La maschera della notte su una griglia piccola (`w` × `h`, un punto per cella): 0 di giorno, 1 a notte piena, con il crepuscolo morbido
 * fra il Sole all'orizzonte e 12° sotto (crepuscolo nautico). Ingrandita sulla mappa, da' una linea giorno/notte sfumata.
 */
export function nightMask(date: Date, w: number, h: number): Uint8ClampedArray {
  const sun = sunPosition(date);
  const sinDec = Math.sin(sun.lat * RAD);
  const cosDec = Math.cos(sun.lat * RAD);
  const out = new Uint8ClampedArray(w * h);
  for (let j = 0; j < h; j++) {
    const lat = 90 - ((j + 0.5) / h) * 180;
    const sl = Math.sin(lat * RAD);
    const cl = Math.cos(lat * RAD);
    for (let i = 0; i < w; i++) {
      const lon = ((i + 0.5) / w) * 360 - 180;
      const alt = Math.asin(sl * sinDec + cl * cosDec * Math.cos((lon - sun.lon) * RAD)) / RAD;
      const f = Math.min(1, Math.max(0, -alt / 12));
      out[j * w + i] = Math.round(f * 255);
    }
  }
  return out;
}

/** Le misure del riquadro 2:1 piu' grande che sta in `boxW` × `boxH`, centrato. */
export function fitWorld(boxW: number, boxH: number): { x: number; y: number; w: number; h: number } {
  const w = Math.min(boxW, boxH * 2);
  const h = w / 2;
  return { x: (boxW - w) / 2, y: (boxH - h) / 2, w, h };
}
