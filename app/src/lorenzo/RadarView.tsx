import { useEffect, useRef, useState } from 'react';
import { bearingDeg, distanceKm, type Point } from '../lib/geo';
import type { AlertItem, AlertKind } from './model';

interface Props {
  items: readonly AlertItem[];
  where: ReadonlyMap<string, Point>;
  home: Point | null;
  colors: Record<AlertKind, string>;
  animate: boolean;
  selected: string | null;
  onPick(call: string): void;
}

const MAX_KM = 20_000;

/** Raggio sulla scala logaritmica delle distanze: i vicini non restano schiacciati al centro. */
export function radius(km: number, r: number): number {
  return (Math.log10(1 + km / 300) / Math.log10(1 + MAX_KM / 300)) * r;
}

/**
 * Il radar del fascio: la vista dalla propria stazione, direzione = azimut e raggio = distanza, cioe' dove puntare l'antenna. Un fascio ruota
 * e fa «accendere» ogni stazione quando la sfiora; le rare restano accese. Con le animazioni spente il fascio sta fermo.
 */
export function RadarView({ items, where, home, colors, animate, selected, onPick }: Props) {
  const box = useRef<HTMLDivElement>(null);
  const cv = useRef<HTMLCanvasElement>(null);
  const probe = useRef<HTMLSpanElement>(null);
  const [size, setSize] = useState({ w: 0, h: 0 });
  const placed = useRef<Array<{ call: string; x: number; y: number }>>([]);

  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const ro = new ResizeObserver(() => setSize({ w: el.clientWidth, h: el.clientHeight }));
    ro.observe(el);
    setSize({ w: el.clientWidth, h: el.clientHeight });
    return () => ro.disconnect();
  }, []);

  useEffect(() => {
    const c = cv.current;
    const pr = probe.current;
    if (!c || !pr || size.w < 10) return;
    const dpr = Math.min(2, window.devicePixelRatio || 1);
    c.width = Math.round(size.w * dpr);
    c.height = Math.round(size.h * dpr);
    const ctx = c.getContext('2d');
    if (!ctx) return;
    const col = (v: string) => {
      pr.style.color = v;
      return getComputedStyle(pr).color;
    };
    const accent = col('var(--accent)');
    const grid = col('var(--border)');
    const text = col('var(--text)');
    const muted = col('var(--text-muted)');
    const panel = col('var(--panel)');
    const cx = size.w / 2;
    const cy = size.h / 2;
    const R = Math.max(20, Math.min(cx, cy) - 28);
    const pts = home
      ? items.flatMap((a) => {
          const p = where.get(a.call);
          if (!p) return [];
          const az = bearingDeg(home, p);
          const r = radius(distanceKm(home, p), R);
          const ang = ((az - 90) * Math.PI) / 180;
          return [{ a, az, x: cx + Math.cos(ang) * r, y: cy + Math.sin(ang) * r, color: col(colors[a.top]) }];
        })
      : [];
    placed.current = pts.map((p) => ({ call: p.a.call, x: p.x, y: p.y }));
    const lastHit = new Map<string, number>();
    const t0 = performance.now();
    let raf = 0;
    const draw = (now: number) => {
      ctx.setTransform(dpr, 0, 0, dpr, 0, 0);
      ctx.clearRect(0, 0, size.w, size.h);
      ctx.strokeStyle = grid;
      ctx.lineWidth = 1;
      ctx.font = '10px "JetBrains Mono", monospace';
      ctx.fillStyle = muted;
      for (const km of [1000, 3000, 6000, 10000, 18000]) {
        ctx.globalAlpha = 0.6;
        ctx.beginPath();
        ctx.arc(cx, cy, radius(km, R), 0, Math.PI * 2);
        ctx.stroke();
        ctx.globalAlpha = 1;
        ctx.fillText(`${km / 1000}k km`, cx + 4, cy - radius(km, R) - 3);
      }
      for (let d = 0; d < 360; d += 30) {
        const a = ((d - 90) * Math.PI) / 180;
        ctx.globalAlpha = 0.4;
        ctx.beginPath();
        ctx.moveTo(cx, cy);
        ctx.lineTo(cx + Math.cos(a) * R, cy + Math.sin(a) * R);
        ctx.stroke();
        ctx.globalAlpha = 1;
        ctx.fillText(d === 0 ? 'N' : d === 90 ? 'E' : d === 180 ? 'S' : d === 270 ? 'W' : `${d}°`, cx + Math.cos(a) * (R + 14) - 8, cy + Math.sin(a) * (R + 14) + 4);
      }
      // il fascio (un giro ogni 6 secondi) con la scia; fermo con le animazioni spente
      const sweep = animate ? (((now - t0) / 6000) * 360) % 360 : 0;
      const sa = ((sweep - 90) * Math.PI) / 180;
      if (animate) {
        for (let i = 0; i < 24; i++) {
          const a0 = sa - (i + 1) * 0.03;
          ctx.globalAlpha = 0.22 * (1 - i / 24);
          ctx.fillStyle = accent;
          ctx.beginPath();
          ctx.moveTo(cx, cy);
          ctx.arc(cx, cy, R, a0, a0 + 0.031);
          ctx.closePath();
          ctx.fill();
        }
      }
      ctx.globalAlpha = 0.9;
      ctx.strokeStyle = accent;
      ctx.lineWidth = 2;
      ctx.beginPath();
      ctx.moveTo(cx, cy);
      ctx.lineTo(cx + Math.cos(sa) * R, cy + Math.sin(sa) * R);
      ctx.stroke();
      ctx.globalAlpha = 1;
      for (const p of pts) {
        const diff = (sweep - p.az + 360) % 360;
        if (diff < 4) lastHit.set(p.a.call, now);
        const since = (now - (lastHit.get(p.a.call) ?? -1e9)) / 1000;
        const glow = animate ? Math.max(0, 1 - since / 3) : 0;
        const rare = p.a.top === 'wanted' || p.a.top === 'dxcc' || p.a.top === 'dxccBand';
        const sel = p.a.call === selected;
        if (glow > 0) {
          ctx.globalAlpha = glow * 0.7;
          ctx.strokeStyle = p.color;
          ctx.lineWidth = 2;
          ctx.beginPath();
          ctx.arc(p.x, p.y, 5 + (1 - glow) * 18, 0, Math.PI * 2);
          ctx.stroke();
        }
        ctx.globalAlpha = 0.5 + 0.5 * Math.max(glow, rare || sel ? 1 : 0.3);
        ctx.fillStyle = p.color;
        ctx.shadowColor = p.color;
        ctx.shadowBlur = 6 + glow * 14;
        ctx.beginPath();
        ctx.arc(p.x, p.y, rare || sel ? 5 : 3.5, 0, Math.PI * 2);
        ctx.fill();
        ctx.shadowBlur = 0;
        if (sel) {
          ctx.strokeStyle = text;
          ctx.lineWidth = 1.5;
          ctx.beginPath();
          ctx.arc(p.x, p.y, 9, 0, Math.PI * 2);
          ctx.stroke();
        }
        if (rare || sel || glow > 0.3) {
          ctx.globalAlpha = Math.max(0.6, glow);
          ctx.font = '500 11px "JetBrains Mono", monospace';
          const w = ctx.measureText(p.a.call).width;
          ctx.fillStyle = panel;
          ctx.fillRect(p.x + 7, p.y - 8, w + 8, 15);
          ctx.fillStyle = text;
          ctx.fillText(p.a.call, p.x + 11, p.y + 3);
        }
        ctx.globalAlpha = 1;
      }
      ctx.fillStyle = accent;
      ctx.beginPath();
      ctx.arc(cx, cy, 4, 0, Math.PI * 2);
      ctx.fill();
      if (animate) raf = requestAnimationFrame(draw);
    };
    draw(performance.now());
    return () => cancelAnimationFrame(raf);
  }, [size, items, where, home, colors, animate, selected]);

  const pick = (e: React.MouseEvent<HTMLCanvasElement>) => {
    const r = e.currentTarget.getBoundingClientRect();
    const mx = e.clientX - r.left;
    const my = e.clientY - r.top;
    let best: string | null = null;
    let bestD = 14 * 14;
    for (const p of placed.current) {
      const d = (p.x - mx) ** 2 + (p.y - my) ** 2;
      if (d < bestD) {
        bestD = d;
        best = p.call;
      }
    }
    if (best) onPick(best);
  };

  return (
    <div ref={box} className="lor-scope">
      <span ref={probe} aria-hidden="true" style={{ display: 'none' }} />
      <canvas ref={cv} className="lor-canvas" style={{ width: size.w, height: size.h }} onClick={pick} />
    </div>
  );
}
