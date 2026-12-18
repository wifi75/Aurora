import { useEffect, useRef, useState } from 'react';
import { sstvTune, type SstvRxStatus } from '../../api/client';
import { useT } from '../../i18n';
import { onSstv } from '../../lib/sstvBus';

/** Un livello del segnale memorizzato vale 6,25 Hz; il livello 128 e' 1900 Hz (256 livelli: da 1100 a 2700 Hz). */
export const TUNE_STEP_HZ = 6.25;
export const TUNE_MAX_STEPS = 32;
const HIST_BINS = 256;
/** Fascia in alto (px CSS) per le etichette e i triangolini dei tre segni. */
export const MARK_STRIP_PX = 15;
/** Quanto lontano dal segno si cerca la punta da allineare (in livelli: 16 = 100 Hz). */
export const PEAK_SEARCH_LEVELS = 16;
/** Una punta conta se supera questa frazione della punta piu' alta (e almeno PEAK_FLOOR). */
const PEAK_MIN = 0.12;
const PEAK_FLOOR = 2;
/** Scala verticale: mai sotto SCALE_FLOOR (il rumore non si gonfia), punta piu' alta sempre sotto il bordo (margine SCALE_HEADROOM). */
const SCALE_FLOOR = 8;
const SCALE_HEADROOM = 1.2;
/** Sotto questo scarto la sintonia si dice giusta (due passi: l'immagine non cambia a occhio). */
const GOOD_HZ = 12.5;
/** La curva mostrata insegue l'istogramma con questa costante di tempo; la scala dimezza in SCALE_FALL_MS. */
const HIST_EASE_MS = 35;
const SCALE_FALL_MS = 600;

/** Frequenza al centro del livello `level`. */
export function levelToHz(level: number): number {
  return 1900 + (level - 128) * TUNE_STEP_HZ;
}

/** Livello (frazionario) di una frequenza. */
export function hzToLevel(hz: number): number {
  return 128 + (hz - 1900) / TUNE_STEP_HZ;
}

/** I tre segni: sincronismo (corto), nero e bianco (lunghi), spostati dalla correzione. */
export function tuneMarks(tuneHz: number): { hz: number; kind: 'sync' | 'black' | 'white' }[] {
  return [
    { hz: 1200 + tuneHz, kind: 'sync' },
    { hz: 1500 + tuneHz, kind: 'black' },
    { hz: 2300 + tuneHz, kind: 'white' },
  ];
}

/** I passi che portano il sincronismo sul punto `hz` cliccato. */
export function stepsForSyncAt(hz: number): number {
  return Math.max(-TUNE_MAX_STEPS, Math.min(TUNE_MAX_STEPS, Math.round((hz - 1200) / TUNE_STEP_HZ)));
}

/** Lisciatura leggera 1-2-1 dei livelli: toglie i denti isolati senza spostare le punte. */
export function smoothHist(values: readonly number[], n = HIST_BINS): number[] {
  const out = new Array<number>(n).fill(0);
  for (let i = 0; i < n; i += 1) {
    const a = values[i - 1] ?? values[i] ?? 0;
    const b = values[i] ?? 0;
    const c = values[i + 1] ?? values[i] ?? 0;
    out[i] = (a + 2 * b + c) / 4;
  }
  return out;
}

/** Valore della curva (interpolazione cubica di Catmull-Rom) alla posizione frazionaria `pos`, dove il centro del livello i e' i. */
export function curveAt(vals: readonly number[], pos: number): number {
  const n = vals.length;
  if (n === 0) return 0;
  const i = Math.floor(pos);
  const f = pos - i;
  const at = (k: number) => vals[Math.max(0, Math.min(n - 1, k))] ?? 0;
  const p0 = at(i - 1);
  const p1 = at(i);
  const p2 = at(i + 1);
  const p3 = at(i + 2);
  const v = 0.5 * (2 * p1 + (-p0 + p2) * f + (2 * p0 - 5 * p1 + 4 * p2 - p3) * f * f + (-p0 + 3 * p1 - 3 * p2 + p3) * f * f * f);
  return Math.max(0, v);
}

/** La punta piu' alta dell'istogramma (gia' lisciato) entro `half` livelli da `centre`; vuota se resta sotto la soglia. */
export function findPeak(vals: readonly number[], centre: number, half = PEAK_SEARCH_LEVELS): { level: number; v: number } | null {
  let best = -1;
  let bestV = 0;
  const lo = Math.max(0, Math.round(centre - half));
  const hi = Math.min(vals.length - 1, Math.round(centre + half));
  for (let i = lo; i <= hi; i += 1) {
    const v = vals[i] ?? 0;
    if (v > bestV) {
      bestV = v;
      best = i;
    }
  }
  const top = vals.reduce((m, v) => Math.max(m, v), 0);
  return best >= 0 && bestV >= Math.max(PEAK_FLOOR, PEAK_MIN * top) ? { level: best, v: bestV } : null;
}

/** Sincronismo (#218): dura ~2 % della riga e nell'istogramma del tempo resta basso; nella sua fascia ha una scala propria. */
export const SYNC_BAND_LEVELS = 16;
/** Altezza a cui si porta la punta del sincronismo, come frazione della punta piu' alta fuori dalla fascia. */
const SYNC_TARGET = 0.6;
/** Guadagno massimo della fascia del sincronismo (oltre si gonfierebbe il rumore). */
const SYNC_MAX_GAIN = 12;
/** Il sincronismo c'e' se la sua punta vale almeno PEAK_FLOOR e SYNC_CONTRAST volte la media della fascia attorno. */
const SYNC_CONTRAST = 2.5;
/** Il picco tenuto del sincronismo dimezza in questo tempo. */
const SYNC_HOLD_MS = 1500;

/**
 * Rialza la fascia del sincronismo (±SYNC_BAND_LEVELS attorno a `centre`) con un guadagno limitato, solo se li' c'e' una punta netta:
 * senza sincronismo la curva resta com'e' (nessun rumore gonfiato). Ai bordi della fascia il guadagno sfuma a 1. Fuori non cambia nulla.
 */
export function boostSync(vals: readonly number[], centre: number): { vals: number[]; gain: number; found: boolean } {
  const out = vals.slice();
  const lo = Math.max(0, Math.round(centre - SYNC_BAND_LEVELS));
  const hi = Math.min(vals.length - 1, Math.round(centre + SYNC_BAND_LEVELS));
  let peak = 0;
  let sum = 0;
  let n = 0;
  for (let i = lo; i <= hi; i += 1) {
    const v = vals[i] ?? 0;
    peak = Math.max(peak, v);
    sum += v;
    n += 1;
  }
  let outside = 0;
  vals.forEach((v, i) => {
    if (i < lo || i > hi) outside = Math.max(outside, v);
  });
  const mean = n > 0 ? sum / n : 0;
  const found = peak >= PEAK_FLOOR && peak >= SYNC_CONTRAST * mean;
  if (!found || outside <= 0) return { vals: out, gain: 1, found };
  const gain = Math.max(1, Math.min(SYNC_MAX_GAIN, (SYNC_TARGET * outside) / peak));
  if (gain <= 1) return { vals: out, gain: 1, found };
  const halfW = Math.max(1, (hi - lo) / 2);
  const mid = (lo + hi) / 2;
  for (let i = lo; i <= hi; i += 1) {
    // piatto nella meta' centrale, poi sfuma a coseno fino al bordo
    const d = Math.abs(i - mid) / halfW;
    const w = d <= 0.5 ? 1 : 0.5 + 0.5 * Math.cos(((d - 0.5) / 0.5) * Math.PI);
    out[i] = (vals[i] ?? 0) * (1 + (gain - 1) * w);
  }
  return { vals: out, gain, found };
}

/**
 * La sintonia SSTV in un riquadro: l'istogramma dei livelli del segnale degli ultimi secondi (linea accesa su fondo scuro, interpolata
 * e con riempimento sfumato), tre segni (sincronismo 1200, nero 1500, bianco 2300 Hz) con linea tratteggiata e un pallino sulla punta piu'
 * vicina (verde se allineata, ambra se da spostare), spostati dalla correzione, il cursore della correzione a passi da 6,25 Hz e una riga che dice
 * se la sintonia e' giusta o di quanto girare il VFO. Con il segnale sulle lineette la sintonia e' giusta.
 */
export function SstvTuning({ rx, onChanged }: { rx: SstvRxStatus; onChanged?: () => void }) {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  // l'istogramma arriva ogni 0,1 s: sta in un riferimento e lo ridisegna requestAnimationFrame, senza passare dallo stato di React
  const hist = useRef<number[]>(rx.hist ?? []);
  const redraw = useRef<() => void>(() => undefined);
  // tetto della scala verticale: sale subito con una punta nuova, scende piano (niente sfarfallio)
  const scale = useRef({ top: SCALE_FLOOR, at: 0 });
  const shown = useRef<number[]>([]);
  const shownAt = useRef(0);
  const syncHold = useRef({ v: 0, at: 0 });
  const [steps, setSteps] = useState(Math.round((rx.tune_hz ?? 0) / TUNE_STEP_HZ));
  const pending = useRef(0);

  // lo stato del core (ogni 0,4 s mentre si ascolta) porta istogramma e correzione; un comando appena partito ha la precedenza
  useEffect(
    () =>
      onSstv((ev) => {
        if (ev.kind === 'rx_hist') {
          if (ev.hist) {
            hist.current = ev.hist;
            redraw.current();
          }
          return;
        }
        if (ev.kind !== 'rx_status') return;
        if (typeof ev.tune_hz === 'number' && Date.now() - pending.current > 1500) setSteps(Math.round(ev.tune_hz / TUNE_STEP_HZ));
      }),
    [],
  );
  useEffect(() => {
    if (Date.now() - pending.current > 1500) setSteps(Math.round((rx.tune_hz ?? 0) / TUNE_STEP_HZ));
  }, [rx.tune_hz]);

  const tuneHz = steps * TUNE_STEP_HZ;

  const apply = (next: number) => {
    const s = Math.max(-TUNE_MAX_STEPS, Math.min(TUNE_MAX_STEPS, Math.round(next)));
    pending.current = Date.now();
    setSteps(s);
    void sstvTune(s).then(onChanged, () => undefined);
  };

  const tuneRef = useRef(tuneHz);
  tuneRef.current = tuneHz;

  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const paint = () => {
      const ctx = c.getContext?.('2d');
      if (!ctx) return;
      const dpr = window.devicePixelRatio || 1;
      const rect = c.getBoundingClientRect();
      const w = Math.max(1, Math.round(rect.width * dpr));
      const h = Math.max(1, Math.round(rect.height * dpr));
      if (c.width !== w) c.width = w;
      if (c.height !== h) c.height = h;
      const css = getComputedStyle(c);
      const col = (name: string, fallback: string) => css.getPropertyValue(name).trim() || fallback;
      const line = col('--sstv-hist-line', '#3cf0d0');
      const fill = col('--sstv-hist-fill', '#19d3c5');
      const fillLo = col('--sstv-hist-fill-lo', '#3d7bff');
      const fillHi = col('--sstv-hist-fill-hi', '#ff4fd8');
      const mark = col('--sstv-hist-mark', '#ff5a64');
      const peakCol = col('--sstv-hist-peak', '#ffd24a');
      const okCol = col('--sstv-hist-ok', '#4dff9a');
      const text = col('--sstv-hist-text', '#cfe0ff');
      const grid = col('--sstv-hist-grid', 'rgba(150,180,255,0.16)');
      ctx.clearRect(0, 0, w, h);
      const top = Math.min(MARK_STRIP_PX * dpr, h * 0.4);
      const base = h - dpr;
      const span = base - top - dpr;
      const xOfLevel = (lv: number) => ((lv + 0.5) / HIST_BINS) * w;
      // la curva mostrata insegue l'ultimo istogramma con una breve interpolazione nel tempo (costante HIST_EASE_MS): nessuno scatto a 25 Hz
      const now = performance.now();
      const target = hist.current;
      const prev = shown.current;
      const dt = Math.min(200, now - shownAt.current);
      shownAt.current = now;
      const k = 1 - Math.exp(-dt / HIST_EASE_MS);
      let moving = prev.length !== HIST_BINS;
      const cur = new Array<number>(HIST_BINS);
      for (let i = 0; i < HIST_BINS; i += 1) {
        const tv = target[i] ?? 0;
        const pv = prev.length === HIST_BINS ? (prev[i] ?? 0) : 0;
        const nv = Math.abs(tv - pv) < 0.05 ? tv : pv + (tv - pv) * k;
        if (nv !== tv) moving = true;
        cur[i] = nv;
      }
      shown.current = cur;
      const syncLv = hzToLevel(1200 + tuneRef.current);
      const boosted = boostSync(smoothHist(cur), syncLv);
      const smooth = boosted.vals;
      const want = Math.max(SCALE_FLOOR, smooth.reduce((m, v) => Math.max(m, v), 0) * SCALE_HEADROOM);
      // scende con un dimezzamento ogni 0,6 s, in tempo e non a fotogrammi
      const fall = scale.current.top * 0.5 ** ((now - scale.current.at) / SCALE_FALL_MS);
      scale.current = { top: want > fall ? want : Math.max(want, fall), at: now };
      const yOf = (v: number) => base - (Math.min(scale.current.top, v) / scale.current.top) * span;

      // reticolo: mezza altezza e un tratto ogni 100 Hz (16 livelli)
      ctx.lineWidth = Math.max(1, dpr * 0.6);
      ctx.strokeStyle = grid;
      ctx.beginPath();
      ctx.moveTo(0, Math.round(base - span / 2) + 0.5);
      ctx.lineTo(w, Math.round(base - span / 2) + 0.5);
      for (let hz = 1200; hz <= 2400; hz += 100) {
        const x = Math.round(xOfLevel(hzToLevel(hz))) + 0.5;
        ctx.moveTo(x, base);
        ctx.lineTo(x, base - 3 * dpr);
      }
      ctx.stroke();

      // tracciato a un punto per pixel (interpolato tra i livelli) con riempimento sfumato
      if (smooth.some((v) => v > 0)) {
        const pts: number[] = [];
        for (let x = 0; x <= w; x += 1) pts.push(yOf(curveAt(smooth, (x / w) * HIST_BINS - 0.5)));
        // silhouette piena: tinta che cambia con la frequenza (da 1200 a 2300 Hz) e fondo che si scurisce verso il basso
        const hue = ctx.createLinearGradient(xOfLevel(hzToLevel(1100)), 0, xOfLevel(hzToLevel(2400)), 0);
        hue.addColorStop(0, fillLo);
        hue.addColorStop(0.5, fill);
        hue.addColorStop(1, fillHi);
        ctx.save();
        ctx.beginPath();
        ctx.moveTo(0, base);
        pts.forEach((y, x) => ctx.lineTo(x, y));
        ctx.lineTo(w, base);
        ctx.closePath();
        ctx.clip();
        ctx.fillStyle = hue;
        ctx.fillRect(0, top, w, base - top + dpr);
        const shade = ctx.createLinearGradient(0, top, 0, base);
        shade.addColorStop(0, 'rgba(8,17,31,0)');
        shade.addColorStop(1, 'rgba(8,17,31,0.6)');
        ctx.fillStyle = shade;
        ctx.fillRect(0, top, w, base - top + dpr);
        ctx.restore();
        ctx.lineWidth = Math.max(1.25, 1.5 * dpr);
        ctx.lineJoin = 'round';
        ctx.strokeStyle = hue;
        ctx.shadowColor = line;
        ctx.shadowBlur = 8 * dpr;
        ctx.beginPath();
        pts.forEach((y, x) => (x === 0 ? ctx.moveTo(x, y) : ctx.lineTo(x, y)));
        ctx.stroke();
        ctx.shadowBlur = 0;
      }

      // i tre segni: linea tratteggiata che scende, triangolino ed etichetta; la punta piu' vicina e' un pallino
      ctx.font = `700 ${Math.round(9 * dpr)}px ui-monospace, Consolas, monospace`;
      ctx.textBaseline = 'top';
      ctx.textAlign = 'center';
      let holding = false;
      for (const m of tuneMarks(tuneRef.current)) {
        const lv = hzToLevel(m.hz);
        const x = Math.round(xOfLevel(lv));
        ctx.strokeStyle = mark;
        ctx.globalAlpha = 0.85;
        ctx.lineWidth = Math.max(1, dpr);
        ctx.setLineDash([3 * dpr, 3 * dpr]);
        ctx.beginPath();
        ctx.moveTo(x + 0.5, top);
        ctx.lineTo(x + 0.5, base);
        ctx.stroke();
        ctx.setLineDash([]);
        ctx.globalAlpha = 1;
        // il triangolino del sincronismo si accende quando il sincronismo c'e'
        ctx.fillStyle = m.kind === 'sync' && boosted.found ? okCol : mark;
        ctx.beginPath();
        ctx.moveTo(x - 4 * dpr, top - 5 * dpr);
        ctx.lineTo(x + 4 * dpr, top - 5 * dpr);
        ctx.lineTo(x, top);
        ctx.closePath();
        ctx.fill();
        const label = String(m.hz - tuneRef.current);
        const half = ctx.measureText(label).width / 2;
        ctx.fillStyle = text;
        ctx.fillText(label, Math.max(half, Math.min(w - half, x)), 0);
        const pk = findPeak(smooth, lv);
        if (pk) {
          const px = xOfLevel(pk.level);
          const py = yOf(pk.v);
          const aligned = Math.abs(pk.level - lv) * TUNE_STEP_HZ < GOOD_HZ;
          ctx.fillStyle = aligned ? okCol : peakCol;
          ctx.strokeStyle = '#06101f';
          ctx.lineWidth = Math.max(1, dpr);
          ctx.beginPath();
          ctx.arc(px, Math.max(top + 3 * dpr, py), 3 * dpr, 0, Math.PI * 2);
          ctx.fill();
          ctx.stroke();
          if (m.kind === 'sync') {
            // picco tenuto: una lineetta che scende piano (dimezza in SYNC_HOLD_MS)
            const held = syncHold.current.v * 0.5 ** ((now - syncHold.current.at) / SYNC_HOLD_MS);
            syncHold.current = pk.v >= held ? { v: pk.v, at: now } : syncHold.current;
          }
        }
        if (m.kind === 'sync') {
          const held = syncHold.current.v * 0.5 ** ((now - syncHold.current.at) / SYNC_HOLD_MS);
          if (held >= PEAK_FLOOR) {
            const hy = Math.max(top + dpr, yOf(held));
            ctx.strokeStyle = okCol;
            ctx.lineWidth = Math.max(1, 1.5 * dpr);
            ctx.beginPath();
            ctx.moveTo(x - 6 * dpr, hy);
            ctx.lineTo(x + 6 * dpr, hy);
            ctx.stroke();
            holding = true;
          }
          if (boosted.gain > 1) {
            // dichiara la scala propria della fascia: niente inganno sull'altezza
            ctx.fillStyle = text;
            ctx.textAlign = 'left';
            ctx.fillText(`×${boosted.gain.toFixed(1)}`, x + 6 * dpr, top + 2 * dpr);
            ctx.textAlign = 'center';
          }
        }
      }
      // finche' la curva non ha raggiunto l'ultimo istogramma o la scala sta ancora scendendo, un altro fotogramma
      if (typeof requestAnimationFrame !== 'undefined' && (moving || holding || scale.current.top > want * 1.01 + 0.01)) schedule();
    };
    // un solo disegno per fotogramma, anche se gli eventi arrivano piu' fitti
    let frame = 0;
    const schedule = () => {
      if (typeof requestAnimationFrame === 'undefined') {
        paint();
        return;
      }
      if (frame) return;
      frame = requestAnimationFrame(() => {
        frame = 0;
        paint();
      });
    };
    redraw.current = schedule;
    schedule();
    const observer = typeof ResizeObserver === 'undefined' ? null : new ResizeObserver(schedule);
    observer?.observe(c);
    return () => {
      observer?.disconnect();
      if (frame) cancelAnimationFrame(frame);
      redraw.current = () => undefined;
    };
  }, []);

  // la correzione sposta le tre lineette
  useEffect(() => {
    redraw.current();
  }, [tuneHz]);

  const value = steps === 0 ? t('sstv.tune.auto') : `${tuneHz > 0 ? '+' : '−'}${Math.abs(tuneHz).toFixed(tuneHz % 1 === 0 ? 0 : 2)} Hz`;

  return (
    <div
      className="sstv-tune"
      data-testid="sstv-tuning"
      onWheel={(e) => {
        e.preventDefault();
        apply(steps + (e.deltaY < 0 ? 1 : -1));
      }}
    >
      <canvas
        ref={canvas}
        className="sstv-tune-hist"
        role="img"
        aria-label={t('sstv.tune.hist')}
        title={t('sstv.tune.histHint')}
        onClick={(e) => {
          const r = e.currentTarget.getBoundingClientRect();
          if (r.width <= 0) return;
          apply(stepsForSyncAt(levelToHz(((e.clientX - r.left) / r.width) * HIST_BINS - 0.5)));
        }}
      />
      <div className="sstv-tune-row">
        <label className="sstv-tune-slider" title={t('sstv.tune.sliderHint')}>
          <span>{t('sstv.tune.label')}</span>
          <input
            type="range"
            min={-TUNE_MAX_STEPS}
            max={TUNE_MAX_STEPS}
            step={1}
            value={steps}
            aria-valuetext={value}
            onChange={(e) => apply(Number(e.target.value))}
            onDoubleClick={() => apply(0)}
          />
        </label>
        <b className="sstv-tune-value" onDoubleClick={() => apply(0)}>
          {value}
        </b>
      </div>
    </div>
  );
}
