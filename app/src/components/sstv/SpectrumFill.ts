/**
 * Disegno dello spettro «pieno»: la silhouette riempita dal basso con una sfumatura, il bordo che brilla e un tratto netto sulle punte.
 * Indipendente dal resto (solo un canvas e i colori): lo usa chiunque abbia una funzione che da' il livello 0..1 di ogni colonna.
 */
export interface SpectrumFillColors {
  /** Colore delle punte (in alto). */
  top: string;
  /** Colore a meta' altezza (facoltativo). */
  mid?: string;
  /** Colore del piede (in basso). */
  bottom: string;
  /** Bordo luminoso. */
  line: string;
}

/**
 * Disegna nel rettangolo (0, `y0`)-(`w`, `y1`) una colonna per pixel: `level(x)` va da 0 (fondo) a 1 (massimo).
 * `dpr` serve per lo spessore del bordo e dell'alone.
 */
export function paintSpectrumFill(ctx: CanvasRenderingContext2D, w: number, y0: number, y1: number, dpr: number, level: (x: number) => number, c: SpectrumFillColors): void {
  const span = Math.max(1, y1 - y0);
  const ys: number[] = [];
  for (let x = 0; x <= w; x += 1) ys.push(y1 - Math.max(0, Math.min(1, level(x))) * span);
  const grad = ctx.createLinearGradient(0, y0, 0, y1);
  grad.addColorStop(0, c.top);
  if (c.mid) grad.addColorStop(0.45, c.mid);
  grad.addColorStop(1, c.bottom);
  ctx.save();
  ctx.globalAlpha = 0.9;
  ctx.fillStyle = grad;
  ctx.beginPath();
  ctx.moveTo(0, y1);
  ys.forEach((y, x) => ctx.lineTo(x, y));
  ctx.lineTo(w, y1);
  ctx.closePath();
  ctx.fill();
  ctx.globalAlpha = 1;
  ctx.lineWidth = Math.max(1.5, 1.6 * dpr);
  ctx.lineJoin = 'round';
  ctx.strokeStyle = c.line;
  ctx.shadowColor = c.line;
  ctx.shadowBlur = 6 * dpr;
  ctx.beginPath();
  ys.forEach((y, x) => (x === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
  ctx.stroke();
  ctx.restore();
}
