import { useEffect, useRef, useState } from 'react';
import { useT } from '../../i18n';
import { RowAverager } from '../../lib/digiSpectrum';
import { readRfSpectrumOn, saveRfSpectrumOn } from '../../lib/rfSpectrum';
import { registerSpectrum } from '../../lib/spectrumFeed';
import { DigiWaterfall } from '../digi/DigiWaterfall';
import { SatRfSpectrum } from './SatRfSpectrum';
import '../../styles/digi.css';

/** Il tratto dell'audio mostrato (Hz): voce FM e portanti SSB/CW stanno tutte sotto i 3 kHz. */
export const SAT_SPEC_MIN_HZ = 0;
export const SAT_SPEC_MAX_HZ = 3000;
/** Altezza (px) della cascata sotto la curva. */
const WATERFALL_H = 52;

/** Colori dal tema: lo spettro segue il chiaro e lo scuro dell'app. */
function themeColor(el: Element, name: string, fallback: string): string {
  const v = getComputedStyle(el).getPropertyValue(name).trim();
  return v === '' ? fallback : v;
}

/**
 * Piccolo spettro per la pagina Satelliti (#191): in alto la curva dell'audio ricevuto, sotto la cascata. Con la radio o la chiavetta
 * RTL-SDR sintonizzata sul satellite si vede il segnale e come si sposta con il Doppler. Solo da guardare: nessun clic cambia la sintonia.
 */
export function SatSpectrum() {
  const t = useT();
  // lo spettro radio largo della chiavetta (#191): facoltativo, spento di fabbrica; con la scelta accesa prende il posto di quello dell'audio
  const [rf, setRf] = useState(() => readRfSpectrumOn());
  return (
    <div className="sat-spec-wrap">
      <label className="sat-spec-switch" title={t('sat.rfspec.switchTip')}>
        <input
          type="checkbox"
          checked={rf}
          onChange={(e) => {
            setRf(e.target.checked);
            saveRfSpectrumOn(e.target.checked);
          }}
        />
        {t('sat.rfspec.switch')}
      </label>
      {rf ? <SatRfSpectrum /> : <SatAudioSpectrum />}
    </div>
  );
}

function SatAudioSpectrum() {
  const t = useT();
  const canvas = useRef<HTMLCanvasElement>(null);
  const avg = useRef(new RowAverager());
  const row = useRef<{ fMinHz: number; fMaxHz: number } | null>(null);
  // il campo dei valori mostrato: fondo e picco si seguono con una media lenta, cosi' la curva riempie la striscia
  const range = useRef<{ lo: number; hi: number } | null>(null);

  const draw = () => {
    const c = canvas.current;
    const ctx = c?.getContext('2d');
    if (!c || !ctx) return;
    const dpr = window.devicePixelRatio || 1;
    const w = Math.max(1, Math.round(c.clientWidth * dpr));
    const h = Math.max(1, Math.round(c.clientHeight * dpr));
    if (c.width !== w) c.width = w;
    if (c.height !== h) c.height = h;
    ctx.fillStyle = themeColor(c, '--panel-raised', '#10151f');
    ctx.fillRect(0, 0, w, h);
    const values = avg.current.values();
    const r = row.current;
    if (!r || values.length === 0) return;
    const span = SAT_SPEC_MAX_HZ - SAT_SPEC_MIN_HZ;
    const binHz = (r.fMaxHz - r.fMinHz) / Math.max(1, values.length);
    const first = Math.max(0, Math.floor((SAT_SPEC_MIN_HZ - r.fMinHz) / binHz));
    const last = Math.min(values.length, Math.ceil((SAT_SPEC_MAX_HZ - r.fMinHz) / binHz));
    const shown = Array.from(values.slice(first, Math.max(first + 1, last))).sort((a, b) => a - b);
    const lo0 = shown[Math.floor(shown.length * 0.05)] ?? 0;
    const hi0 = Math.max(lo0 + 24, shown[shown.length - 1] ?? 255);
    const prev = range.current;
    range.current = prev ? { lo: prev.lo + (lo0 - prev.lo) * 0.2, hi: prev.hi + (hi0 - prev.hi) * 0.2 } : { lo: lo0, hi: hi0 };
    const { lo, hi } = range.current;
    ctx.strokeStyle = '#3b82f6';
    ctx.lineWidth = Math.max(1, dpr);
    ctx.beginPath();
    for (let x = 0; x < w; x++) {
      const hz = SAT_SPEC_MIN_HZ + (x / w) * span;
      const v = values[Math.min(values.length - 1, Math.max(0, Math.floor((hz - r.fMinHz) / binHz)))] ?? 0;
      const y = h - 2 * dpr - Math.min(1, Math.max(0, (v - lo) / (hi - lo))) * (h - 4 * dpr);
      if (x === 0) ctx.moveTo(x, y);
      else ctx.lineTo(x, y);
    }
    ctx.stroke();
  };

  useEffect(
    () =>
      registerSpectrum((bins, fMinHz, fMaxHz) => {
        avg.current.push({ bins, fMinHz, fMaxHz }, 4);
        row.current = { fMinHz, fMaxHz };
        draw();
      }),
    // eslint-disable-next-line react-hooks/exhaustive-deps
    [],
  );

  return (
    <div className="sat-spec">
      <canvas ref={canvas} className="sat-spec-curve" role="img" aria-label={t('sat.spec.aria')} title={t('sat.spec.tip')} />
      <DigiWaterfall
        minHz={SAT_SPEC_MIN_HZ}
        maxHz={SAT_SPEC_MAX_HZ}
        rxHz={-1}
        txHz={null}
        bandwidthHz={0}
        transmitting={false}
        height={WATERFALL_H}
        pileup={false}
        hideScale
        onPick={() => undefined}
      />
    </div>
  );
}
