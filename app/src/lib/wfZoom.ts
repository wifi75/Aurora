import { useRef } from 'react';

/** I livelli di zoom della cascata dei modi digitali (×1 = tutto il tratto di audio, come sempre; richiesta #139: «come ×2 di fldigi»). */
export const WF_ZOOMS = [1, 2, 4] as const;
export type WfZoom = (typeof WF_ZOOMS)[number];

/** Uno zoom valido: qualunque altro valore (viste salvate prima, numeri strani) vale ×1. */
export function normalizeZoom(value: unknown): WfZoom {
  return WF_ZOOMS.find((z) => z === value) ?? 1;
}

/** Il livello dopo `zoom` (×1 → ×2 → ×4 → ×1): il menu della cascata lo cambia con un clic. */
export function nextZoom(zoom: WfZoom): WfZoom {
  return WF_ZOOMS[(WF_ZOOMS.indexOf(zoom) + 1) % WF_ZOOMS.length] ?? 1;
}

/** Un passo di rotella: `dir` 1 = piu' zoom (×1 → ×2 → ×4), -1 = meno; agli estremi resta dov'e' (la rotella non gira in tondo). */
export function stepZoom(zoom: WfZoom, dir: 1 | -1): WfZoom {
  const i = Math.min(WF_ZOOMS.length - 1, Math.max(0, WF_ZOOMS.indexOf(zoom) + dir));
  return WF_ZOOMS[i] ?? 1;
}

/**
 * Il tratto di audio mostrato con lo zoom: largo `(max - min) / zoom`, sempre dentro `[min, max]`. Resta dov'e' (`prevLo` e' il suo inizio di
 * prima) finche' la frequenza di ricezione `rxHz` sta nel suo 80% centrale; se esce, o se non c'era, si ricentra su `rxHz`. Cosi' la cascata
 * non scorre a ogni clic e il cursore RX non esce mai dalla vista. Con ×1 e' tutto il tratto.
 */
export function zoomWindow(min: number, max: number, zoom: WfZoom, rxHz: number, prevLo: number | null): [number, number] {
  const width = (max - min) / zoom;
  if (zoom === 1) return [min, max];
  const clampLo = (lo: number) => Math.min(max - width, Math.max(min, lo));
  const margin = width * 0.1;
  if (prevLo !== null) {
    const lo = clampLo(prevLo);
    if (rxHz >= lo + margin && rxHz <= lo + width - margin) return [lo, lo + width];
  }
  const lo = clampLo(rxHz - width / 2);
  return [lo, lo + width];
}

/** `zoomWindow` che ricorda dove si trova la finestra tra un disegno e l'altro. */
export function useZoomWindow(min: number, max: number, zoom: WfZoom, rxHz: number): [number, number] {
  const last = useRef<number | null>(null);
  const range = zoomWindow(min, max, zoom, rxHz, zoom === 1 ? null : last.current);
  last.current = zoom === 1 ? null : range[0];
  return range;
}
