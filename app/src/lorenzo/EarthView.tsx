import { useEffect, useRef, useState } from 'react';
import type { AlertItem, AlertKind } from './model';
import { fitWorld, nightMask, project } from './geometry';
import { greatCircle, type Point } from '../lib/geo';
import { terraUrls } from '../lib/satMapChoice';

const MASK_W = 180;
const MASK_H = 90;

function loadImage(src: string): Promise<HTMLImageElement> {
  return new Promise((resolve, reject) => {
    const img = new Image();
    img.decoding = 'async';
    img.onload = () => resolve(img);
    img.onerror = () => reject(new Error(src));
    img.src = src;
  });
}

/** Il colore calcolato di un valore CSS (anche `var(...)`), per disegnarlo sul canvas con i colori del tema. */
function cssColor(probe: HTMLElement, value: string): string {
  probe.style.color = value;
  return getComputedStyle(probe).color || 'currentColor';
}

interface Props {
  items: readonly AlertItem[];
  fresh: ReadonlySet<string>;
  /** Dove sta ogni stazione (locatore o, senza, il centro del paese). */
  where: ReadonlyMap<string, Point>;
  home: Point | null;
  selected: string | null;
  colors: Record<AlertKind, string>;
  /** Animazioni accese (opzione, finestra visibile, niente «riduci movimento»). */
  animate: boolean;
  noGridLabel: string;
  onPick(call: string): void;
}

interface Spot {
  item: AlertItem;
  at: Point;
}

/**
 * La Terra della NASA (Blue Marble di giorno, luci delle citta' di notte) con la linea giorno/notte sfumata, la propria stazione e le stazioni
 * in avviso: un punto per stazione nel colore del suo tipo, un impulso che si allarga sulle piu' rare e, per quelle appena arrivate, un arco
 * luminoso sul cerchio massimo dalla propria stazione. Tutto su un canvas; l'animazione gira solo se `animate`, altrimenti un disegno fermo.
 */
export function EarthView({ items, fresh, where, home, selected, colors, animate, noGridLabel, onPick }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const [imgs, setImgs] = useState<{ day: HTMLImageElement; night: HTMLImageElement } | null>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [minute, setMinute] = useState(() => Math.floor(Date.now() / 60_000));
  const spotsRef = useRef<Spot[]>([]);

  useEffect(() => {
    let alive = true;
    const urls = terraUrls('base');
    void Promise.all([loadImage(urls.day), loadImage(urls.night)])
      .then(([day, night]) => alive && setImgs({ day, night }))
      .catch(() => undefined);
    return () => {
      alive = false;
    };
  }, []);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  // la linea giorno/notte si sposta: si ricalcola ogni minuto
  useEffect(() => {
    const id = window.setInterval(() => setMinute(Math.floor(Date.now() / 60_000)), 60_000);
    return () => window.clearInterval(id);
  }, []);

  // il fondo (foto del giorno + notte con le luci, sfumata sulla maschera) si prepara una volta per misura e minuto
  const base = useRef<HTMLCanvasElement | null>(null);
  useEffect(() => {
    if (!imgs || size.w < 10 || size.h < 10) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const world = fitWorld(size.w, size.h);
    const bw = Math.round(world.w * dpr);
    const bh = Math.round(world.h * dpr);
    const c = base.current ?? document.createElement('canvas');
    base.current = c;
    c.width = bw;
    c.height = bh;
    const ctx = c.getContext('2d');
    if (!ctx) return;
    ctx.drawImage(imgs.day, 0, 0, bw, bh);
    const mask = nightMask(new Date(minute * 60_000), MASK_W, MASK_H);
    const m = document.createElement('canvas');
    m.width = MASK_W;
    m.height = MASK_H;
    const mctx = m.getContext('2d');
    const n = document.createElement('canvas');
    n.width = bw;
    n.height = bh;
    const nctx = n.getContext('2d');
    if (!mctx || !nctx) return;
    const data = mctx.createImageData(MASK_W, MASK_H);
    for (let i = 0; i < mask.length; i++) data.data[i * 4 + 3] = mask[i]!;
    mctx.putImageData(data, 0, 0);
    // la notte: la foto delle luci sopra un velo scuro, solo dove la maschera dice notte
    nctx.drawImage(imgs.night, 0, 0, bw, bh);
    nctx.globalCompositeOperation = 'destination-in';
    nctx.imageSmoothingEnabled = true;
    nctx.drawImage(m, 0, 0, bw, bh);
    ctx.globalAlpha = 0.92;
    ctx.drawImage(n, 0, 0);
    ctx.globalAlpha = 1;
  }, [imgs, size, minute]);

  // le stazioni con un locatore (le altre restano solo in elenco)
  const spots: Spot[] = [];
  let missing = 0;
  for (const item of items) {
    const at = where.get(item.call) ?? null;
    if (at) spots.push({ item, at });
    else missing += 1;
  }
  spotsRef.current = spots;

  useEffect(() => {
    const cv = canvas.current;
    const pr = probe.current;
    if (!cv || !pr || size.w < 10) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    cv.width = Math.round(size.w * dpr);
    cv.height = Math.round(size.h * dpr);
    const ctx = cv.getContext('2d');
    if (!ctx) return;
    const world = fitWorld(size.w, size.h);
    const palette = Object.fromEntries(Object.entries(colors).map(([k, v]) => [k, cssColor(pr, v)])) as Record<AlertKind, string>;
    const panel = cssColor(pr, 'var(--panel)');
    const text = cssColor(pr, 'var(--text)');
    const accent = cssColor(pr, 'var(--accent)');
    const xy = (p: Point) => {
      const q = project(p.lat, p.lon, world.w, world.h);
      return { x: world.x + q.x, y: world.y + q.y };
    };
    const arcs = new Map<string, Point[]>();
    if (home) for (const s of spotsRef.current) if (fresh.has(s.item.call) || s.item.top === 'wanted' || s.item.top === 'dxcc') arcs.set(s.item.call, greatCircle(home, s.at, 64));
    const born = performance.now();

    let raf = 0;
    const draw = (now: number) => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size.w, size.h);
      if (base.current) ctx.drawImage(base.current, world.x, world.y, world.w, world.h);
      const tsec = (now - born) / 1000;
      // archi: la scia scorre dalla propria stazione verso il DX
      for (const s of spotsRef.current) {
        const pts = arcs.get(s.item.call);
        if (!pts) continue;
        const col = palette[s.item.top];
        ctx.lineWidth = 1.6;
        ctx.strokeStyle = col;
        ctx.globalAlpha = 0.55;
        ctx.beginPath();
        let prev: { x: number; y: number } | null = null;
        for (const p of pts) {
          const q = xy(p);
          if (prev && Math.abs(q.x - prev.x) > world.w / 2) ctx.moveTo(q.x, q.y);
          else if (prev) ctx.lineTo(q.x, q.y);
          else ctx.moveTo(q.x, q.y);
          prev = q;
        }
        ctx.stroke();
        if (animate) {
          // la cometa: un punto luminoso che percorre l'arco
          const f = (tsec * 0.35) % 1;
          const q = xy(pts[Math.min(pts.length - 1, Math.floor(f * pts.length))]!);
          ctx.globalAlpha = 1;
          ctx.fillStyle = col;
          ctx.shadowColor = col;
          ctx.shadowBlur = 12;
          ctx.beginPath();
          ctx.arc(q.x, q.y, 2.6, 0, Math.PI * 2);
          ctx.fill();
          ctx.shadowBlur = 0;
        }
      }
      ctx.globalAlpha = 1;
      // la propria stazione
      if (home) {
        const q = xy(home);
        ctx.strokeStyle = accent;
        ctx.lineWidth = 2;
        ctx.beginPath();
        ctx.arc(q.x, q.y, 6, 0, Math.PI * 2);
        ctx.stroke();
        ctx.fillStyle = accent;
        ctx.beginPath();
        ctx.arc(q.x, q.y, 2.5, 0, Math.PI * 2);
        ctx.fill();
      }
      // le stazioni: impulso (radar) sulle rare e sulle appena arrivate, punto e nome
      for (const s of spotsRef.current) {
        const q = xy(s.at);
        const col = palette[s.item.top];
        const loud = fresh.has(s.item.call) || s.item.top === 'wanted' || s.item.top === 'dxcc' || s.item.top === 'dxccBand';
        if (loud && animate) {
          for (let r = 0; r < 2; r++) {
            const ph = (tsec * 0.6 + r * 0.5) % 1;
            ctx.globalAlpha = (1 - ph) * 0.8;
            ctx.strokeStyle = col;
            ctx.lineWidth = 2;
            ctx.beginPath();
            ctx.arc(q.x, q.y, 4 + ph * 22, 0, Math.PI * 2);
            ctx.stroke();
          }
          ctx.globalAlpha = 1;
        }
        ctx.fillStyle = col;
        ctx.shadowColor = col;
        ctx.shadowBlur = loud ? 10 : 4;
        ctx.beginPath();
        ctx.arc(q.x, q.y, loud ? 4.5 : 3.2, 0, Math.PI * 2);
        ctx.fill();
        ctx.shadowBlur = 0;
        if (s.item.call === selected) {
          ctx.strokeStyle = text;
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          ctx.arc(q.x, q.y, 9, 0, Math.PI * 2);
          ctx.stroke();
        }
        if (loud || s.item.call === selected) {
          ctx.font = '500 11px "JetBrains Mono", monospace';
          const tw = ctx.measureText(s.item.call).width;
          ctx.globalAlpha = 0.88;
          ctx.fillStyle = panel;
          ctx.fillRect(q.x + 7, q.y - 8, tw + 8, 15);
          ctx.globalAlpha = 1;
          ctx.strokeStyle = col;
          ctx.lineWidth = 1;
          ctx.strokeRect(q.x + 7, q.y - 8, tw + 8, 15);
          ctx.fillStyle = text;
          ctx.fillText(s.item.call, q.x + 11, q.y + 3);
        }
      }
      if (animate) raf = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [size, items, fresh, animate, imgs, minute, home, where, selected, colors]);

  const pick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const world = fitWorld(size.w, size.h);
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;
    let best: Spot | null = null;
    let bestD = 14 * 14;
    for (const s of spotsRef.current) {
      const q = project(s.at.lat, s.at.lon, world.w, world.h);
      const d = (q.x + world.x - mx) ** 2 + (q.y + world.y - my) ** 2;
      if (d < bestD) {
        bestD = d;
        best = s;
      }
    }
    if (best) onPick(best.item.call);
  };

  return (
    <div ref={box} className="lor-map">
      <span ref={probe} aria-hidden="true" style={{ display: 'none' }} />
      <canvas ref={canvas} className="lor-canvas" style={{ width: size.w, height: size.h }} onClick={pick} />
      {missing > 0 ? <span className="lor-map-note">{missing} {noGridLabel}</span> : null}
      <span className="lor-map-credit">NASA Blue Marble · Black Marble</span>
    </div>
  );
}
