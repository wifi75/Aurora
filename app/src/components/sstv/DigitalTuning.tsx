import { useEffect, useRef, useState } from 'react';
import type { SstvSnapshot } from '../../api/client';
import { useT } from '../../i18n';
import { onSstv } from '../../lib/sstvBus';
import { paintSpectrumFill } from './SpectrumFill';

/** Finestra mostrata (come QSSTV: da 200 a 2900 Hz); il motore manda 256 cassetti da 0 Hz. */
export const VIEW_LO_HZ = 200;
export const VIEW_HI_HZ = 2900;
/** Righe della cascata (una ogni 0,1 s: 8 secondi). */
const WF_ROWS = 80;
/** Sotto questo errore i piloti si dicono sul marcatore (meta' cassetto dello spettro, circa). */
export const GOOD_HZ = 6;

export interface DigitalSpectrum {
  levels: number[];
  step: number;
  pilots: number[];
  offset: number | null;
}

/** Lo stato dell'allineamento: `none` senza aggancio, `ok` piloti sui marcatori, `move` da correggere. */
export function alignment(offset: number | null | undefined): { kind: 'none' | 'ok' | 'move'; hz: number } {
  if (offset == null || !Number.isFinite(offset)) return { kind: 'none', hz: 0 };
  const hz = Math.round(offset);
  return { kind: Math.abs(offset) <= GOOD_HZ ? 'ok' : 'move', hz };
}

/** Posizione orizzontale (0..1) di una frequenza nella finestra. */
export function xOfHz(hz: number): number {
  return (hz - VIEW_LO_HZ) / (VIEW_HI_HZ - VIEW_LO_HZ);
}

/** Valore (0..255) dello spettro alla frequenza `hz`, interpolato fra i cassetti. */
export function levelAt(s: DigitalSpectrum, hz: number): number {
  const pos = hz / s.step;
  const i = Math.floor(pos);
  const f = pos - i;
  const a = s.levels[i] ?? 0;
  const b = s.levels[i + 1] ?? a;
  return a + (b - a) * f;
}

/** Un colore CSS qualunque (anche color-mix) in RGB, passando dal canvas; `null` se non si puo'. */
function rgbOf(ctx: CanvasRenderingContext2D, css: string): [number, number, number] | null {
  ctx.clearRect(0, 0, 1, 1);
  ctx.fillStyle = '#000';
  ctx.fillStyle = css;
  ctx.fillRect(0, 0, 1, 1);
  const d = ctx.getImageData(0, 0, 1, 1).data;
  return [d[0] ?? 0, d[1] ?? 0, d[2] ?? 0];
}

/** Tavolozza della cascata a 256 voci dai colori del tema: fondo, colore del modo, testo. */
function palette(probe: CanvasRenderingContext2D, bg: string, mid: string, hot: string): Uint8ClampedArray {
  const a = rgbOf(probe, bg) ?? [0, 0, 0];
  const b = rgbOf(probe, mid) ?? [128, 128, 128];
  const c = rgbOf(probe, hot) ?? [255, 255, 255];
  const out = new Uint8ClampedArray(256 * 3);
  for (let i = 0; i < 256; i += 1) {
    const t = i / 255;
    const [p, q, f] = t < 0.55 ? [a, b, t / 0.55] : [b, c, (t - 0.55) / 0.45];
    for (let k = 0; k < 3; k += 1) out[i * 3 + k] = (p[k] ?? 0) + ((q[k] ?? 0) - (p[k] ?? 0)) * f;
  }
  return out;
}

/**
 * La sintonia dell'SSTV digitale, come in EasyPal e QSSTV: in alto lo spettro dell'audio, sotto la cascata degli ultimi secondi. I tre
 * piloti di frequenza del segnale HamDRM sono toni continui: nella cascata diventano tre righe verticali ferme, che con la sintonia giusta
 * cadono sui marcatori (frequenze mandate dal motore, 725, 1475 e 1850 Hz). Sotto: l'errore stimato dal ricevitore (verde sul
 * marcatore, ambra da correggere) e la barra della qualita' (verde i pacchetti buoni, rosso quelli persi).
 */
export function DigitalTuning({ snap, kind = 'rx' }: { snap: SstvSnapshot; kind?: 'rx' | 'tx' }) {
  const t = useT();
  const specCanvas = useRef<HTMLCanvasElement>(null);
  const wfCanvas = useRef<HTMLCanvasElement>(null);
  const last = useRef<DigitalSpectrum | null>(null);
  const shown = useRef<number[]>([]);
  const [offset, setOffset] = useState<number | null>(null);
  const [pilots, setPilots] = useState<number[]>([]);
  const redraw = useRef<(row: boolean) => void>(() => undefined);
  const d = snap.rx.digital;
  const locked = !!d?.locked;

  useEffect(
    () =>
      onSstv((ev) => {
        if (ev.kind !== (kind === 'tx' ? 'tx_spec' : 'rx_dspec') || !ev.spectrum) return;
        const s: DigitalSpectrum = { levels: ev.spectrum, step: ev.spectrum_step_hz ?? 3000 / 256, pilots: ev.pilots_hz ?? [], offset: ev.offset_hz ?? null };
        last.current = s;
        setOffset(s.offset);
        setPilots((p) => (p.length === s.pilots.length && p.every((v, i) => v === s.pilots[i]) ? p : s.pilots));
        redraw.current(true);
      }),
    [kind],
  );

  useEffect(() => {
    const sc = specCanvas.current;
    const wc = wfCanvas.current;
    if (!sc || !wc) return;
    let pal: Uint8ClampedArray | null = null;
    let palKey = '';
    const probeCanvas = document.createElement('canvas');
    probeCanvas.width = 1;
    probeCanvas.height = 1;
    const probe = probeCanvas.getContext?.('2d', { willReadFrequently: true }) ?? null;

    const colors = () => {
      const css = getComputedStyle(sc);
      const v = (n: string) => css.getPropertyValue(n).trim();
      return { bg: v('--dt-bg'), mid: v('--dt-mid'), hot: v('--dt-hot'), line: v('--dt-line'), mark: v('--dt-mark'), ok: v('--dt-ok'), grid: v('--dt-grid'), text: v('--dt-text') };
    };

    const paintSpectrum = (col: ReturnType<typeof colors>) => {
      const ctx = sc.getContext?.('2d');
      if (!ctx) return;
      const dpr = window.devicePixelRatio || 1;
      const r = sc.getBoundingClientRect();
      const w = Math.max(1, Math.round(r.width * dpr));
      const h = Math.max(1, Math.round(r.height * dpr));
      if (sc.width !== w) sc.width = w;
      if (sc.height !== h) sc.height = h;
      ctx.clearRect(0, 0, w, h);
      const strip = Math.round(11 * dpr);
      const base = h - dpr;
      // reticolo: un tratto ogni 500 Hz con l'etichetta
      ctx.font = `600 ${Math.round(9 * dpr)}px ui-monospace, Consolas, monospace`;
      ctx.textBaseline = 'top';
      ctx.textAlign = 'center';
      ctx.strokeStyle = col.grid;
      ctx.fillStyle = col.text;
      ctx.lineWidth = Math.max(1, dpr * 0.6);
      ctx.beginPath();
      for (let hz = 500; hz < VIEW_HI_HZ; hz += 500) {
        const x = Math.round(xOfHz(hz) * w) + 0.5;
        ctx.moveTo(x, strip);
        ctx.lineTo(x, base);
        ctx.fillText(String(hz), x, 0);
      }
      ctx.stroke();
      const s = last.current;
      if (s && kind === 'tx') {
        // spettro pieno e reattivo: sale subito alle punte nuove, scende in fretta (alcuni fotogrammi)
        const target = s.levels;
        const sh = shown.current;
        for (let i = 0; i < target.length; i += 1) {
          const t = target[i] ?? 0;
          const cur = sh[i] ?? 0;
          sh[i] = t > cur ? cur + (t - cur) * 0.85 : cur + (t - cur) * 0.3;
        }
        const view: DigitalSpectrum = { ...s, levels: sh };
        const css = getComputedStyle(sc);
        const v = (n: string, f: string) => css.getPropertyValue(n).trim() || f;
        paintSpectrumFill(ctx, w, strip, base, dpr, (x) => (levelAt(view, VIEW_LO_HZ + (x / w) * (VIEW_HI_HZ - VIEW_LO_HZ)) / 255) ** 0.6, { top: v('--sp-top', col.line), mid: v('--sp-mid', ''), bottom: v('--sp-bottom', col.line), line: v('--sp-line', col.line) });
      } else if (s) {
        ctx.strokeStyle = col.line;
        ctx.lineWidth = Math.max(1, 1.25 * dpr);
        ctx.beginPath();
        for (let x = 0; x <= w; x += 1) {
          const hz = VIEW_LO_HZ + (x / w) * (VIEW_HI_HZ - VIEW_LO_HZ);
          const y = base - (levelAt(s, hz) / 255) * (base - strip);
          if (x === 0) ctx.moveTo(x, y);
          else ctx.lineTo(x, y);
        }
        ctx.stroke();
      }
      // marcatori dei piloti: triangolino in alto e linea tratteggiata
      const al = alignment(s?.offset);
      ctx.strokeStyle = al.kind === 'ok' ? col.ok : col.mark;
      ctx.fillStyle = ctx.strokeStyle;
      ctx.setLineDash([3 * dpr, 3 * dpr]);
      for (const hz of s?.pilots ?? []) {
        const x = Math.round(xOfHz(hz) * w) + 0.5;
        ctx.beginPath();
        ctx.moveTo(x, strip);
        ctx.lineTo(x, base);
        ctx.stroke();
      }
      ctx.setLineDash([]);
      for (const hz of s?.pilots ?? []) {
        const x = Math.round(xOfHz(hz) * w);
        ctx.beginPath();
        ctx.moveTo(x - 4 * dpr, strip - 5 * dpr);
        ctx.lineTo(x + 4 * dpr, strip - 5 * dpr);
        ctx.lineTo(x, strip);
        ctx.closePath();
        ctx.fill();
      }
    };

    const paintRow = (col: ReturnType<typeof colors>) => {
      const ctx = wc.getContext?.('2d', { willReadFrequently: true });
      const s = last.current;
      if (!ctx || !s || !probe) return;
      const key = `${col.bg}|${col.mid}|${col.hot}`;
      if (!pal || key !== palKey) {
        pal = palette(probe, col.bg, col.mid, col.hot);
        palKey = key;
      }
      const w = wc.width;
      // la cascata scende di una riga; la nuova in cima
      // (drawImage del canvas su se stesso non scorre in tutti i browser: si copiano i pixel)
      ctx.putImageData(ctx.getImageData(0, 0, w, WF_ROWS - 1), 0, 1);
      const row = ctx.createImageData(w, 1);
      for (let x = 0; x < w; x += 1) {
        const hz = VIEW_LO_HZ + ((x + 0.5) / w) * (VIEW_HI_HZ - VIEW_LO_HZ);
        const v = Math.max(0, Math.min(255, Math.round(levelAt(s, hz))));
        row.data[x * 4] = pal[v * 3] ?? 0;
        row.data[x * 4 + 1] = pal[v * 3 + 1] ?? 0;
        row.data[x * 4 + 2] = pal[v * 3 + 2] ?? 0;
        row.data[x * 4 + 3] = 255;
      }
      ctx.putImageData(row, 0, 0);
    };

    let frame = 0;
    const run = () => {
      frame = 0;
      paintSpectrum(colors());
      // in trasmissione ridisegna a ogni fotogramma: la discesa dei picchi resta fluida anche fra un evento e l'altro
      if (kind === 'tx' && typeof requestAnimationFrame !== 'undefined') frame = requestAnimationFrame(run);
    };
    // la riga della cascata si disegna subito (costa poco): a fotogrammi rallentati o fermi le righe non si perdono e il tempo resta giusto
    const schedule = (row: boolean) => {
      if (row) paintRow(colors());
      if (typeof requestAnimationFrame === 'undefined') {
        run();
        return;
      }
      if (!frame) frame = requestAnimationFrame(run);
    };
    redraw.current = schedule;
    // la cascata si riempie dal fondo del tema (cambia tema: le righe nuove prendono i colori nuovi)
    const wctx = wc.getContext?.('2d', { willReadFrequently: true });
    if (wctx) {
      wctx.fillStyle = colors().bg || 'transparent';
      wctx.fillRect(0, 0, wc.width, wc.height);
    }
    schedule(false);
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(() => schedule(false));
    observer?.observe(sc);
    return () => {
      observer?.disconnect();
      if (frame) cancelAnimationFrame(frame);
      redraw.current = () => undefined;
    };
  }, []);

  const al = alignment(locked ? offset : null);
  const quality = Math.round(Math.max(0, Math.min(1, d?.quality ?? 0)) * 100);
  const sign = al.hz > 0 ? '+' : al.hz < 0 ? '−' : '±';
  const marks = pilots.length ? pilots.map((p) => Math.round(p)).join(', ') : '725, 1475, 1850';

  // in trasmissione: lo stesso spettro e la stessa cascata, ma dell'audio che parte (il motore manda `tx_spec`); niente piloti ne' qualita'
  if (kind === 'tx') {
    return (
      <div className="sstv-dtune sstv-dtune--tx" data-testid="sstv-tx-spectrum">
        <canvas ref={specCanvas} className="sstv-dtune-spec" role="img" aria-label={t('sstv.dtune.tx')} />
        <canvas ref={wfCanvas} className="sstv-dtune-wf" width={540} height={WF_ROWS} aria-hidden="true" />
        <div className="sstv-dtune-row">
          <span className="sstv-dtune-align sstv-dtune-align--ok" role="status">
            <i aria-hidden="true" />
            {t('sstv.dtune.tx')}
          </span>
        </div>
      </div>
    );
  }

  return (
    <div className="sstv-dtune" data-testid="sstv-digital-tuning" title={t('sstv.dtune.hint', { hz: marks })}>
      <canvas ref={specCanvas} className="sstv-dtune-spec" role="img" aria-label={t('sstv.dtune.spectrum')} />
      <canvas ref={wfCanvas} className="sstv-dtune-wf" width={540} height={WF_ROWS} aria-hidden="true" />
      <div className="sstv-dtune-row">
        <span className={`sstv-dtune-align sstv-dtune-align--${al.kind}`} role="status">
          <i aria-hidden="true" />
          {al.kind === 'none' ? t('sstv.dtune.wait') : al.kind === 'ok' ? t('sstv.dtune.ok', { hz: `${sign}${Math.abs(al.hz)}` }) : t('sstv.dtune.move', { hz: `${sign}${Math.abs(al.hz)}` })}
        </span>
        <span className="sstv-dtune-quality" title={t('sstv.dig.qualityTip')}>
          <em>{t('sstv.dig.quality')}</em>
          <span className="sstv-dtune-bar" role="meter" aria-valuemin={0} aria-valuemax={100} aria-valuenow={locked ? quality : 0} aria-label={t('sstv.dig.quality')}>
            {locked ? (
              <>
                <span className="good" style={{ width: `${quality}%` }} />
                <span className="bad" style={{ width: `${100 - quality}%` }} />
              </>
            ) : null}
          </span>
          <b>{locked ? `${quality}%` : '—'}</b>
        </span>
      </div>
    </div>
  );
}
