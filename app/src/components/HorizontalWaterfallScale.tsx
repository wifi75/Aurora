import { useEffect, useRef, useState } from 'react';
import { rulerTicks } from '../lib/ruler';
import { timeStep, timeTicks, topPercent, visibleSecs } from '../lib/wfAxis';
import { ROW_SECS, useWfPrefs } from '../lib/wfPrefs';
import { rowsPerPixel } from '../render/webgl2';

interface Props {
  fMinHz: number;
  fMaxHz: number;
}

/**
 * La scala della cascata orizzontale (#202, MSK144): le frequenze audio lungo il bordo sinistro (alte in alto) e i secondi a ritroso
 * lungo il bordo basso (adesso e' a destra). Sta sopra la cascata e non prende i clic.
 */
export function HorizontalWaterfallScale({ fMinHz, fMaxHz }: Props) {
  const prefs = useWfPrefs((s) => s.prefs);
  const box = useRef<HTMLDivElement>(null);
  const [width, setWidth] = useState(0);
  useEffect(() => {
    const el = box.current;
    if (!el) return;
    const update = () => setWidth(el.clientWidth);
    update();
    const observer = new ResizeObserver(update);
    observer.observe(el);
    return () => observer.disconnect();
  }, []);
  const dpr = typeof window === 'undefined' ? 1 : window.devicePixelRatio || 1;
  const devicePx = Math.round(width * dpr);
  const span = visibleSecs(devicePx, rowsPerPixel(devicePx), ROW_SECS[prefs.speed], prefs.navg);
  const seconds = timeTicks(span, timeStep(span));
  const step = fMaxHz - fMinHz > 2500 ? 500 : 250;
  const freqs = rulerTicks(fMinHz, fMaxHz, step);
  return (
    <div ref={box} className="wf-hscale" aria-hidden="true">
      {freqs.map((tick) => (
        <span key={tick.hz} className="wf-hscale-hz" style={{ top: `${topPercent(tick.hz, fMinHz, fMaxHz)}%` }}>
          <em>{tick.hz}</em>
        </span>
      ))}
      {seconds.map((tick) => (
        <span key={tick.secs} className="wf-hscale-s" style={{ left: `${tick.left}%` }}>
          <em>{`-${tick.secs}s`}</em>
        </span>
      ))}
    </div>
  );
}
