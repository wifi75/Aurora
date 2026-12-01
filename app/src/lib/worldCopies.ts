/**
 * Copie del mondo nella Mappa DX. La mappa si sposta oltre ±180° e lo sfondo (tessere, carta politica, notte) si ripete ai lati:
 * anche i dati (quadrati, stazioni, linee, Sole, Luna, casa) vanno ripetuti, altrimenti nelle copie laterali mancano e la nuvola dei
 * quadrati finisce di netto sul meridiano 180, come un blocco rettangolare. Tre copie bastano: lo spostamento e' limitato a ±540°.
 */
export const WORLD_SHIFTS: readonly number[] = [-360, 0, 360];

/** Un percorso [lat, lon] spostato di `dx` gradi in longitudine. */
export function shiftPath(path: readonly (readonly [number, number])[], dx: number): Array<[number, number]> {
  return path.map(([lat, lon]) => [lat, lon + dx]);
}

/**
 * Bordo di un quadrato sulle carte chiare: lo stesso colore scurito (meta' strada verso il nero), cosi' un quadrato giallo si legge
 * anche sopra un paese giallino o il mare azzurro chiaro. Un colore che non e' `#rrggbb` (es. una variabile CSS non risolta) resta com'e'.
 */
export function darker(hex: string, amount = 0.5): string {
  const m = /^#?([0-9a-f]{6})$/i.exec(hex.trim());
  if (!m) return hex;
  const n = parseInt(m[1]!, 16);
  const k = 1 - Math.max(0, Math.min(1, amount));
  const c = (v: number) => Math.round(v * k).toString(16).padStart(2, '0');
  return `#${c((n >> 16) & 255)}${c((n >> 8) & 255)}${c(n & 255)}`;
}
