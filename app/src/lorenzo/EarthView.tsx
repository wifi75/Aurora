import { useEffect, useRef, useState } from 'react';
import type { AlertItem, AlertKind } from './model';
import { centerOf, coverWorld, fromScreen, moonPosition, nightMask, project, terminatorLine, toScreen, LAT_BOT, LAT_TOP, ZOOM_OUT_MIN_FACTOR, type World } from './geometry';
import { sunPosition } from '../lib/terminator';
import { greatCircle, type Point } from '../lib/geo';
import { terraUrls } from '../lib/satMapChoice';

const MASK_W = 720;
const MASK_H = 360;
const ZOOM_MAX = 8;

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
  /** Griglia ogni 30° (equatore piu' marcato). */
  grid: boolean;
  /** Testo del pulsante che rimette la mappa intera. */
  fitLabel: string;
  onPick(call: string): void;
  /** Coordinate del puntatore e ora UTC, per la barra di stato della finestra. */
  onStatus?(coord: string, utc: string): void;
}

interface Spot {
  item: AlertItem;
  at: Point;
}

const startView = (home: Point | null) => ({ zoom: 1, lon: home?.lon ?? 0, lat: (LAT_TOP + LAT_BOT) / 2 });

/**
 * La Terra della NASA a riempimento (nessuna banda vuota, zoom con la rotella e spostamento trascinando): giorno saturo, notte come area scura
 * con le luci delle citta' e bordo pulito, la linea luminosa del terminatore, Sole e Luna, la griglia ogni 30°, la propria stazione e le
 * stazioni in avviso (punto nel colore del tipo, impulso sulle rare, arco sul cerchio massimo per quelle appena arrivate). Tutto sulla stessa
 * trasformazione; l'animazione gira solo se `animate`, altrimenti un disegno fermo. Il fondo si rifa' una volta al minuto.
 */
export function EarthView({ items, fresh, where, home, selected, colors, animate, noGridLabel, grid, fitLabel, onPick, onStatus }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const canvas = useRef<HTMLCanvasElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const [imgs, setImgs] = useState<{ day: HTMLImageElement; night: HTMLImageElement } | null>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const [minute, setMinute] = useState(() => Math.floor(Date.now() / 60_000));
  const spotsRef = useRef<Spot[]>([]);
  const [view, setView] = useState(() => startView(home));
  // mappa toccata (zoom o spostamento): finche' no, segue la propria longitudine appena arriva
  const [touched, setTouched] = useState(false);
  useEffect(() => {
    if (!touched) setView(startView(home));
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [home?.lon]);
  const drag = useRef<{ x: number; y: number; moved: boolean } | null>(null);
  const world: World = coverWorld(size.w, size.h, view.zoom, view.lon, view.lat);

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

  // la linea giorno/notte si sposta: una volta al minuto, e non a finestra nascosta
  useEffect(() => {
    const tick = () => {
      if (!document.hidden) setMinute(Math.floor(Date.now() / 60_000));
    };
    const id = window.setInterval(tick, 60_000);
    document.addEventListener('visibilitychange', tick);
    return () => {
      window.clearInterval(id);
      document.removeEventListener('visibilitychange', tick);
    };
  }, []);

  // la maschera della notte (360° × 180°): una volta al minuto
  const maskCanvas = useRef<HTMLCanvasElement | null>(null);
  const [maskMinute, setMaskMinute] = useState(-1);
  useEffect(() => {
    const mask = nightMask(new Date(minute * 60_000), MASK_W, MASK_H);
    const m = maskCanvas.current ?? document.createElement('canvas');
    maskCanvas.current = m;
    m.width = MASK_W;
    m.height = MASK_H;
    const mctx = m.getContext('2d');
    if (!mctx) return;
    const data = mctx.createImageData(MASK_W, MASK_H);
    for (let i = 0; i < mask.length; i++) data.data[i * 4 + 3] = mask[i]!;
    mctx.putImageData(data, 0, 0);
    setMaskMinute(minute);
  }, [minute]);

  // il fondo: per misura, minuto, zoom e spostamento
  const base = useRef<HTMLCanvasElement | null>(null);
  const [baseVer, setBaseVer] = useState(0);
  useEffect(() => {
    const pr = probe.current;
    const mask = maskCanvas.current;
    if (!imgs || !pr || !mask || maskMinute < 0 || size.w < 10 || size.h < 10) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    const bw = Math.round(size.w * dpr);
    const bh = Math.round(size.h * dpr);
    const c = base.current ?? document.createElement('canvas');
    base.current = c;
    c.width = bw;
    c.height = bh;
    const ctx = c.getContext('2d');
    const n = document.createElement('canvas');
    n.width = bw;
    n.height = bh;
    const nctx = n.getContext('2d');
    if (!ctx || !nctx) return;
    // la mappa si ripete in orizzontale: le copie che servono a coprire il riquadro (due, o piu' se la mappa e' rimpicciolita)
    const offsets: number[] = [];
    for (let k = 0; world.x + k * world.w < size.w + world.w && k < 12; k++) offsets.push(k * world.w);
    const wrapped = (g: CanvasRenderingContext2D, img: CanvasImageSource) => {
      for (const ox of offsets) g.drawImage(img, (world.x + ox) * dpr, world.y * dpr, world.w * dpr, world.h * dpr);
    };
    ctx.imageSmoothingEnabled = true;
    ctx.filter = 'saturate(1.3) brightness(1.06)';
    wrapped(ctx, imgs.day);
    ctx.filter = 'none';
    // la notte: velo scuro del tema (circa 72%) e sopra le luci delle citta', solo dove la maschera dice notte (bordo stretto e pulito)
    nctx.fillStyle = cssColor(pr, 'var(--lor-night)');
    nctx.globalAlpha = 0.72;
    nctx.fillRect(0, 0, bw, bh);
    nctx.globalAlpha = 1;
    nctx.globalCompositeOperation = 'lighter';
    wrapped(nctx, imgs.night);
    // la maschera si stende prima su un foglio intero (le due copie), poi ritaglia la notte in un colpo solo: con «destination-in» la
    // seconda copia cancellerebbe la prima
    const full = document.createElement('canvas');
    full.width = bw;
    full.height = bh;
    const fctx = full.getContext('2d');
    if (!fctx) return;
    fctx.imageSmoothingEnabled = true;
    wrapped(fctx, mask);
    nctx.globalCompositeOperation = 'destination-in';
    nctx.drawImage(full, 0, 0);
    ctx.drawImage(n, 0, 0);
    ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
    const date = new Date(maskMinute * 60_000);
    if (grid) {
      ctx.strokeStyle = cssColor(pr, 'var(--lor-grid)');
      for (let lat = -60; lat <= 60; lat += 30) {
        const y = toScreen(world, lat, 0).y;
        ctx.globalAlpha = lat === 0 ? 0.5 : 0.22;
        ctx.lineWidth = lat === 0 ? 1.2 : 0.8;
        ctx.beginPath();
        ctx.moveTo(0, y);
        ctx.lineTo(size.w, y);
        ctx.stroke();
      }
      ctx.globalAlpha = 0.22;
      ctx.lineWidth = 0.8;
      for (let lon = -180; lon < 180; lon += 30) {
        const x = toScreen(world, 0, lon).x;
        for (const xx of offsets.map((o) => x + o - world.w)) {
          if (xx < 0 || xx > size.w) continue;
          ctx.beginPath();
          ctx.moveTo(xx, 0);
          ctx.lineTo(xx, size.h);
          ctx.stroke();
        }
      }
      ctx.globalAlpha = 1;
    }
    // il terminatore: alone dell'atmosfera e linea sottile luminosa, per colonna di longitudine, sulle due copie
    const line = terminatorLine(date, 1);
    const glow = cssColor(pr, 'var(--lor-terminator)');
    const stroke = (width: number, alpha: number, blur: number) => {
      ctx.strokeStyle = glow;
      ctx.lineWidth = width;
      ctx.globalAlpha = alpha;
      ctx.shadowColor = glow;
      ctx.shadowBlur = blur;
      for (const ox of offsets) {
        ctx.beginPath();
        line.forEach((p, k) => {
          const q = project(p.lat, p.lon, world.w, world.h);
          const x = world.x + ox + q.x;
          const y = world.y + q.y;
          if (k === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        });
        ctx.stroke();
      }
      ctx.shadowBlur = 0;
      ctx.globalAlpha = 1;
    };
    stroke(8, 0.1, 12);
    stroke(1.1, 0.85, 4);
    const ring = cssColor(pr, 'var(--lor-night)');
    const dot = (p: { lat: number; lon: number }, r: number, fill: string) => {
      const q = toScreen(world, p.lat, p.lon);
      ctx.fillStyle = fill;
      ctx.shadowColor = fill;
      ctx.shadowBlur = 10;
      ctx.beginPath();
      ctx.arc(q.x, q.y, r, 0, Math.PI * 2);
      ctx.fill();
      ctx.shadowBlur = 0;
      ctx.strokeStyle = ring;
      ctx.lineWidth = 1;
      ctx.stroke();
    };
    dot(sunPosition(date), 6, cssColor(pr, 'var(--lor-sun)'));
    dot(moonPosition(date), 4, cssColor(pr, 'var(--lor-moon)'));
    setBaseVer((v) => v + 1);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [imgs, size, maskMinute, world.x, world.y, world.w, grid]);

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
    const palette = Object.fromEntries(Object.entries(colors).map(([k, v]) => [k, cssColor(pr, v)])) as Record<AlertKind, string>;
    const panel = cssColor(pr, 'var(--panel)');
    const text = cssColor(pr, 'var(--text)');
    const accent = cssColor(pr, 'var(--accent)');
    const xy = (p: Point) => toScreen(world, p.lat, p.lon);
    const arcs = new Map<string, Point[]>();
    if (home) for (const s of spotsRef.current) if (fresh.has(s.item.call) || s.item.top === 'wanted' || s.item.top === 'dxcc') arcs.set(s.item.call, greatCircle(home, s.at, 64));
    const born = performance.now();

    let raf = 0;
    const draw = (now: number) => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size.w, size.h);
      if (base.current) ctx.drawImage(base.current, 0, 0, size.w, size.h);
      const tsec = (now - born) / 1000;
      // archi: la scia scorre dalla propria stazione verso il DX
      for (const s of spotsRef.current) {
        const pts = arcs.get(s.item.call);
        if (!pts) continue;
        const col = palette[s.item.top];
        ctx.lineWidth = 1.6;
        ctx.strokeStyle = col;
        ctx.globalAlpha = 0.7;
        ctx.beginPath();
        let prev: { x: number; y: number } | null = null;
        for (const p of pts) {
          const q = xy(p);
          if (!prev || Math.abs(q.x - prev.x) > world.w / 2) ctx.moveTo(q.x, q.y);
          else ctx.lineTo(q.x, q.y);
          prev = q;
        }
        ctx.stroke();
        if (animate) {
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
        // la stazione: piccola croce e punto nel colore del tipo
        ctx.strokeStyle = col;
        ctx.lineWidth = 1.2;
        ctx.beginPath();
        ctx.moveTo(q.x - 6, q.y);
        ctx.lineTo(q.x + 6, q.y);
        ctx.moveTo(q.x, q.y - 6);
        ctx.lineTo(q.x, q.y + 6);
        ctx.stroke();
        ctx.fillStyle = col;
        ctx.shadowColor = col;
        ctx.shadowBlur = loud ? 10 : 4;
        ctx.beginPath();
        ctx.arc(q.x, q.y, loud ? 3.6 : 2.6, 0, Math.PI * 2);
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
          ctx.globalAlpha = 0.85;
          ctx.fillStyle = panel;
          ctx.fillRect(q.x + 8, q.y - 8, tw + 8, 15);
          ctx.globalAlpha = 1;
          ctx.strokeStyle = col;
          ctx.lineWidth = 1;
          ctx.strokeRect(q.x + 8, q.y - 8, tw + 8, 15);
          ctx.fillStyle = text;
          ctx.fillText(s.item.call, q.x + 12, q.y + 3);
        }
      }
      if (animate) raf = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => cancelAnimationFrame(raf);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [size, items, fresh, animate, baseVer, home, where, selected, colors]);

  const utc = new Date(minute * 60_000).toISOString().slice(0, 16).replace('T', ' ');
  useEffect(() => onStatus?.('', utc), [utc, onStatus]);

  const local = (e: { clientX: number; clientY: number; currentTarget: Element }) => {
    const r = e.currentTarget.getBoundingClientRect();
    return { x: e.clientX - r.left, y: e.clientY - r.top };
  };
  const pick = (mx: number, my: number) => {
    let best: Spot | null = null;
    let bestD = 14 * 14;
    for (const s of spotsRef.current) {
      const q = toScreen(world, s.at.lat, s.at.lon);
      const d = (q.x - mx) ** 2 + (q.y - my) ** 2;
      if (d < bestD) {
        bestD = d;
        best = s;
      }
    }
    if (best) onPick(best.item.call);
  };
  // rotella: zoom attorno al puntatore; trascinamento: sposta la mappa
  const onWheel = (e: React.WheelEvent<HTMLCanvasElement>) => {
    const { x, y } = local(e);
    const at = fromScreen(world, x, y);
    const zoom = Math.min(ZOOM_MAX, Math.max(ZOOM_OUT_MIN_FACTOR, view.zoom * (e.deltaY < 0 ? 1.25 : 0.8)));
    const next = coverWorld(size.w, size.h, zoom, 0, 0);
    const lon = at.lon - ((x - size.w / 2) / next.w) * 360;
    const lat = at.lat + ((y - size.h / 2) / next.h) * 180;
    const fixed = centerOf(coverWorld(size.w, size.h, zoom, lon, lat), size.w, size.h);
    setView({ zoom, lon: fixed.lon, lat: fixed.lat });
    setTouched(zoom !== 1);
  };
  const onDown = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { x, y } = local(e);
    drag.current = { x, y, moved: false };
    e.currentTarget.setPointerCapture(e.pointerId);
  };
  const onMove = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const { x, y } = local(e);
    if (onStatus) {
      const p = fromScreen(world, x, y);
      onStatus(`${Math.abs(p.lat).toFixed(1)}°${p.lat >= 0 ? 'N' : 'S'} ${Math.abs(p.lon).toFixed(1)}°${p.lon >= 0 ? 'E' : 'W'}`, utc);
    }
    const d = drag.current;
    if (!d) return;
    if (!d.moved && Math.abs(x - d.x) + Math.abs(y - d.y) < 4) return;
    d.moved = true;
    setTouched(true);
    const c = centerOf(world, size.w, size.h);
    const lon = c.lon - ((x - d.x) / world.w) * 360;
    const lat = c.lat + ((y - d.y) / world.h) * 180;
    const fixed = centerOf(coverWorld(size.w, size.h, view.zoom, lon, lat), size.w, size.h);
    d.x = x;
    d.y = y;
    setView((v) => ({ ...v, lon: fixed.lon, lat: fixed.lat }));
  };
  const onUp = (e: React.PointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    drag.current = null;
    if (d && !d.moved) {
      const { x, y } = local(e);
      pick(x, y);
    }
  };

  return (
    <div ref={box} className="lor-map">
      <span ref={probe} aria-hidden="true" style={{ display: 'none' }} />
      <canvas
        ref={canvas}
        className="lor-canvas"
        style={{ width: size.w, height: size.h }}
        onWheel={onWheel}
        onPointerDown={onDown}
        onPointerMove={onMove}
        onPointerUp={onUp}
        onPointerLeave={() => onStatus?.('', utc)}
      />
      {missing > 0 ? <span className="lor-map-note">{missing} {noGridLabel}</span> : null}
      {touched ? (
        <button
          type="button"
          className="lor-map-fit"
          onClick={() => {
            setView(startView(home));
            setTouched(false);
          }}
        >
          {fitLabel}
        </button>
      ) : null}
    </div>
  );
}
