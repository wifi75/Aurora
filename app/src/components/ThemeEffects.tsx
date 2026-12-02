import { useEffect, useMemo, useRef, useState } from 'react';
import { fpsOk, fxVisible, inWinterPeriod, pcPowerful, type FxPower, useThemeEffects } from '../lib/themeEffects';
import '../styles/themeEffects.css';

/*
 * Effetti a tema dell'intestazione: neve nel riquadro del nome «AURORA by IU3WJQ» e luci a filo sul bordo alto.
 * Solo CSS (trasformazioni e opacita'), da 30 a 120 elementi (uno ogni ~25 px di barra), nessun clic intercettato; con la finestra nascosta si fermano.
 */

/** Verdetto sulla potenza del PC, misurato una volta per finestra. */
let powerVerdict: FxPower = 'unknown';
let measuring = false;
const listeners = new Set<(p: FxPower) => void>();

function publish(p: FxPower): void {
  powerVerdict = p;
  listeners.forEach((l) => l(p));
}

/** Prima l'hardware, poi ~2 s di fotogrammi qualche secondo dopo l'avvio (la schermata iniziale abbasserebbe la media). */
function measurePower(): void {
  if (measuring || powerVerdict !== 'unknown') return;
  measuring = true;
  if (!pcPowerful()) {
    publish('slow');
    return;
  }
  const run = () => {
    // con la finestra nascosta i fotogrammi non arrivano: non vuol dire lento, si riprova quando torna visibile
    if (document.hidden) {
      document.addEventListener('visibilitychange', run, { once: true });
      return;
    }
    let frames = 0;
    let start = 0;
    const step = (now: number) => {
      if (document.hidden) {
        document.addEventListener('visibilitychange', run, { once: true });
        return;
      }
      if (!start) start = now;
      else frames++;
      if (now - start < 2000) requestAnimationFrame(step);
      else publish(fpsOk(frames, now - start) ? 'fast' : 'slow');
    };
    requestAnimationFrame(step);
  };
  window.setTimeout(run, 5000);
}

function usePower(needed: boolean): FxPower {
  const [p, setP] = useState<FxPower>(powerVerdict);
  useEffect(() => {
    listeners.add(setP);
    if (needed) measurePower();
    return () => {
      listeners.delete(setP);
    };
  }, [needed]);
  return p;
}

function useHidden(): boolean {
  const [hidden, setHidden] = useState(() => typeof document !== 'undefined' && document.hidden);
  useEffect(() => {
    const on = () => setHidden(document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  }, []);
  return hidden;
}

/** Quali effetti mostrare ora, e se sono in pausa (finestra nascosta). La data si rilegge ogni ora. */
export function useHeaderEffects(): { snow: boolean; lights: boolean; paused: boolean } {
  const fx = useThemeEffects((s) => s.fx);
  const [now, setNow] = useState(() => new Date());
  useEffect(() => {
    const id = window.setInterval(() => setNow(new Date()), 3_600_000);
    return () => window.clearInterval(id);
  }, []);
  const needed = inWinterPeriod(now) && (fx.snow === 'auto' || fx.lights === 'auto');
  const power = usePower(needed);
  const paused = useHidden();
  return { snow: fxVisible(fx.snow, now, power), lights: fxVisible(fx.lights, now, power), paused };
}

/** Un fiocco ogni ~25 px di larghezza della barra, tra 30 e 120. */
export const FLAKE_PX = 25;
export const FLAKES_MIN = 30;
export const FLAKES_MAX = 120;

export function flakeCount(width: number): number {
  if (!Number.isFinite(width) || width <= 0) return FLAKES_MIN;
  return Math.min(FLAKES_MAX, Math.max(FLAKES_MIN, Math.round(width / FLAKE_PX)));
}

/** Fiocchi pseudo-casuali ma sempre uguali: x in % (una fascia ciascuno, per non ammucchiarli), y in % (solo movimento ridotto), durata e ritardo in s, dimensione 2-5 px. */
export function makeFlakes(count: number) {
  return Array.from({ length: count }, (_, i) => {
    const r = (n: number) => ((Math.sin((i + 1) * n) + 1) / 2) % 1;
    const x = ((i + 0.15 + r(12.9898) * 0.7) / count) * 100;
    return { x: Math.min(99, Math.max(0.5, x)), y: Math.round(r(78.233) * 80) + 5, dur: 5 + r(3.17) * 5, delay: -r(5.71) * 10, size: 4 + r(9.3) * 5, dx: Math.round((r(4.1) - 0.5) * 16) };
  });
}

/** Larghezza dell'elemento, riletta solo quando cambia (nessun lavoro per fotogramma). */
function useElementWidth(): [React.RefObject<HTMLSpanElement | null>, number] {
  const ref = useRef<HTMLSpanElement | null>(null);
  const [w, setW] = useState(0);
  useEffect(() => {
    const el = ref.current;
    if (!el) return;
    setW(el.getBoundingClientRect().width);
    if (typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver((entries) => {
      const nw = Math.round(entries[0]?.contentRect.width ?? 0);
      setW((old) => (Math.abs(old - nw) >= 1 ? nw : old));
    });
    ro.observe(el);
    return () => ro.disconnect();
  }, []);
  return [ref, w];
}

export function SnowLayer({ paused }: { paused: boolean }) {
  const [ref, width] = useElementWidth();
  const count = flakeCount(width);
  const flakes = useMemo(() => makeFlakes(count), [count]);
  return (
    <span ref={ref} className={`fx-snow${paused ? ' fx-paused' : ''}`} aria-hidden="true">
      {flakes.map((f, i) => (
        <i
          key={i}
          className="fx-flake"
          style={{ '--x': `${f.x.toFixed(2)}%`, '--y': `${f.y}%`, '--dur': `${f.dur.toFixed(2)}s`, '--delay': `${f.delay.toFixed(2)}s`, '--s': `${f.size.toFixed(1)}px`, '--dx': `${f.dx}px` } as React.CSSProperties}
        />
      ))}
    </span>
  );
}

const BULBS = 48;

export function LightsStrip({ paused }: { paused: boolean }) {
  return (
    <span className={`fx-lights${paused ? ' fx-paused' : ''}`} aria-hidden="true">
      {Array.from({ length: BULBS }, (_, i) => (
        <i key={i} className={`fx-bulb fx-bulb--${(i % 4) + 1}`} style={{ '--delay': `${-((i * 7) % 11) * 0.37}s` } as React.CSSProperties} />
      ))}
    </span>
  );
}
