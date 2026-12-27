import { useEffect, useRef, useState } from 'react';
import { getSdrSpectrum } from '../../api/client';
import { useT } from '../../i18n';
import { bandLabel, heatColor, rangeOf } from '../../lib/rfSpectrum';

/** Ogni quanto si chiede una nuova immagine (ms); il motore ne prepara una ogni 100 ms. */
const POLL_MS = 200;
/** Parte dell'altezza data alla curva; il resto e' la cascata. */
const CURVE_PART = 0.4;

type Shown = { centerHz: number; rate: number };

/**
 * Lo spettro radio largo della chiavetta RTL-SDR (#191): la banda attorno alla frequenza sintonizzata, prima del demodulatore, con
 * la curva sopra e la cascata sotto. Si vede il segnale del satellite e come si sposta con il Doppler. Solo da guardare. Il motore lo
 * calcola solo mentre questa vista chiede le immagini.
 */
export function SatRfSpectrum() {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const range = useRef<{ lo: number; hi: number } | null>(null);
  const lastSeq = useRef(-1);
  const [shown, setShown] = useState<Shown | null>(null);
  const [problem, setProblem] = useState<'none' | 'idle' | 'error'>('idle');

  useEffect(() => {
    let stopped = false;
    let busy = false;
    const paint = (bins: number[]) => {
      const c = canvas.current;
      const ctx = c?.getContext('2d');
      if (!c || !ctx || bins.length === 0) return;
      const dpr = window.devicePixelRatio || 1;
      const w = Math.max(1, Math.round(c.clientWidth * dpr));
      const h = Math.max(2, Math.round(c.clientHeight * dpr));
      if (c.width !== w || c.height !== h) {
        c.width = w;
        c.height = h;
        ctx.fillStyle = '#0b1018';
        ctx.fillRect(0, 0, w, h);
      }
      const curveH = Math.round(h * CURVE_PART);
      const wfH = h - curveH;
      const target = rangeOf(bins);
      const prev = range.current;
      range.current = prev ? { lo: prev.lo + (target.lo - prev.lo) * 0.15, hi: prev.hi + (target.hi - prev.hi) * 0.15 } : target;
      const { lo, hi } = range.current;
      const norm = (v: number) => Math.min(1, Math.max(0, (v - lo) / (hi - lo)));
      const at = (x: number) => bins[Math.min(bins.length - 1, Math.floor((x / w) * bins.length))] ?? lo;
      // la cascata scorre in basso di una riga, la nuova entra in alto
      if (wfH > 1) {
        ctx.drawImage(c, 0, curveH, w, wfH - 1, 0, curveH + 1, w, wfH - 1);
        const row = ctx.createImageData(w, 1);
        for (let x = 0; x < w; x++) {
          const [r, g, b] = heatColor(norm(at(x)));
          row.data[x * 4] = r;
          row.data[x * 4 + 1] = g;
          row.data[x * 4 + 2] = b;
          row.data[x * 4 + 3] = 255;
        }
        ctx.putImageData(row, 0, curveH);
      }
      // la curva
      ctx.fillStyle = '#0b1018';
      ctx.fillRect(0, 0, w, curveH);
      ctx.strokeStyle = '#3b82f6';
      ctx.lineWidth = Math.max(1, dpr);
      ctx.beginPath();
      for (let x = 0; x < w; x++) {
        const y = curveH - 2 * dpr - norm(at(x)) * (curveH - 4 * dpr);
        if (x === 0) ctx.moveTo(x, y);
        else ctx.lineTo(x, y);
      }
      ctx.stroke();
      // il centro, dove sta la frequenza sintonizzata
      ctx.strokeStyle = 'rgba(255,255,255,0.25)';
      ctx.beginPath();
      ctx.moveTo(w / 2, 0);
      ctx.lineTo(w / 2, curveH);
      ctx.stroke();
    };
    const tick = async () => {
      if (busy || stopped) return;
      busy = true;
      try {
        const s = await getSdrSpectrum();
        if (stopped) return;
        if (!s.active) {
          setProblem('idle');
          return;
        }
        setProblem('none');
        setShown((old) => (old && old.centerHz === s.center_hz && old.rate === s.sample_rate ? old : { centerHz: s.center_hz, rate: s.sample_rate }));
        if (s.seq !== lastSeq.current) {
          lastSeq.current = s.seq;
          paint(s.bins);
        }
      } catch {
        if (!stopped) setProblem('error');
      } finally {
        busy = false;
      }
    };
    void tick();
    const id = window.setInterval(() => void tick(), POLL_MS);
    return () => {
      stopped = true;
      window.clearInterval(id);
    };
  }, []);

  return (
    <div className="sat-rfspec">
      <canvas ref={canvas} className="sat-rfspec-canvas" role="img" aria-label={t('sat.rfspec.aria')} title={t('sat.rfspec.tip')} />
      <div className="sat-rfspec-band muted">
        {problem === 'none' && shown ? bandLabel(shown.centerHz, shown.rate) : problem === 'error' ? t('sat.rfspec.error') : t('sat.rfspec.idle')}
      </div>
    </div>
  );
}
