import { useEffect, useRef, useState } from 'react';
import { useT } from '../i18n';
import { type BackendKind, createBackend, type WaterfallBackend } from '../render/backend';
import { jtdxPaletteLut } from '../render/colormap';
import { PeriodAverage, RowPacer, cumulativeCurve, fitWidth, liftCurve, processRow, spectrumCurve } from '../render/jtdxRow';
import { drawSpectrum } from '../render/spectrumPlot';
import { WATERFALL_WIDTH, rowsPerPixel } from '../render/webgl2';
import { periodSecs } from '../lib/period';
import { type SpectrumListener, useSpectrumSpan, visibleRange } from '../lib/spectrumFeed';
import { useStatusPick } from '../state/station';
import { ROW_SECS, WF_LIMITS, clampWf, paletteColors, useWfHorizontal, useWfPrefs } from '../lib/wfPrefs';

interface Props {
  /** Registra la funzione che riceve ogni riga di spettro; restituisce come annullare. */
  register(push: SpectrumListener): () => void;
  /** Il modo in uso (FT8, FT4...): da qui la durata del periodo per le righe verdi e per la media «Cumulative». */
  mode?: string;
  /** Telefono: lo spettro sempre visibile sotto la cascata, alto questi pixel (invece della quota `Spec %`). */
  spectrumPx?: number;
  /** La banda in uso (20m...): si scrive accanto all'ora sulla cascata. */
  band?: string;
  /** Solo la cascata, senza spettro sotto, maniglia, ora, banda e regolatori (la piccola cascata della pagina WEFAX). */
  bare?: boolean;
}

/** Quota massima dell'altezza per lo spettro (%). */
const MAX_SPECTRUM_SHARE = 85;
/** Oltre questi contesti grafici persi in un minuto non si riprova piu' (driver che li perde di continuo). */
const MAX_LOST_PER_MINUTE = 5;
/** Con il ripiego 2D in uso si riprova la scheda grafica ogni tanto: se fallisce si torna al 2D. */
const GPU_RETRY_MS = 60_000;
/** `?wf=2d` nell'indirizzo impone il ripiego Canvas 2D (prova della cascata senza scheda grafica); niente ritorni alla GPU. */
const FORCE_2D = typeof location !== 'undefined' && new URLSearchParams(location.search).get('wf') === '2d';
const START: BackendKind | undefined = FORCE_2D ? 'canvas2d' : undefined;
/** Il renderer da provare dopo uno che non e' partito: WebGPU, WebGL2, Canvas 2D, poi nessuno. */
const NEXT: Record<BackendKind | 'auto', BackendKind | null> = { auto: 'webgl2', webgpu: 'webgl2', webgl2: 'canvas2d', canvas2d: null };

type Phase = 'loading' | 'ready' | 'unsupported';

/**
 * La cascata e lo spettro del Wide Graph di JTDX: le righe del core (canali da 0,732 Hz) diventano pixel con le opzioni
 * delle Impostazioni → Cascata (Bins/Pixel, Start, N Avg, Scale, Flatten, tavolozza, Gain, Zero, spettro Current/Cumulative).
 */
export function Waterfall({ register, mode, spectrumPx, band, bare = false }: Props) {
  const t = useT();
  const [phase, setPhase] = useState<Phase>('loading');
  const [kind, setKind] = useState('');
  // WebGPU puo' aver gia' preso il canvas: per ripiegare su WebGL2 (e poi sul 2D) serve un canvas nuovo
  const [attempt, setAttempt] = useState<{ forced?: BackendKind; key: number }>({ forced: START, key: 0 });
  const canvasRef = useRef<HTMLCanvasElement>(null);
  const boxRef = useRef<HTMLDivElement>(null);
  const plotRef = useRef<HTMLCanvasElement>(null);
  const backendRef = useRef<WaterfallBackend | null>(null);
  const lostAt = useRef<number[]>([]);
  const prefs = useWfPrefs((s) => s.prefs);
  const spanHz = useSpectrumSpan((s) => s.spanHz);
  const range = visibleRange(prefs.startHz, spanHz);
  // come `if(m_h2 > m_h - 30)` di JTDX: la cascata non sparisce mai del tutto
  // cascata orizzontale (#202, MSK144): il tempo scorre in orizzontale; lo spettro (frequenza in orizzontale) non ci starebbe e si toglie
  const horizontal = useWfHorizontal(mode) && !bare && !spectrumPx;
  const specPercent = bare || horizontal ? 0 : Math.min(prefs.spectrumPercent, MAX_SPECTRUM_SHARE);

  // le opzioni correnti per il ricevitore delle righe, che vive per tutta la vita del renderer
  // in trasmissione dalla radio non arriva audio: la cascata si ferma invece di scorrere nera (UN7MBV, 2026-11-10)
  const transmitting = useStatusPick(['transmitting'])?.transmitting === true;
  const live = useRef({ prefs, from: range.from, to: range.to, mode, band, transmitting, horizontal });
  live.current = { prefs, from: range.from, to: range.to, mode, band, transmitting, horizontal };
  // in orizzontale il canvas sta ruotato dentro questo riquadro, che ne prende il posto nell'impaginazione
  const hwrapRef = useRef<HTMLDivElement>(null);
  // «Time stamp»: l'ora di ogni inizio di periodo scende con la cascata; `age` conta le righe arrivate dopo
  const stampsRef = useRef<HTMLCanvasElement>(null);
  const marks = useRef<Array<{ label: string; age: number }>>([]);
  // le misure di cascata e spettro: leggerle a ogni riga (circa 3,5 al secondo) poteva forzare il ricalcolo dell'impaginazione; si
  // rileggono solo al ridimensionamento (`ResizeObserver`) e quando cambia la quota dello spettro
  const layoutRef = useRef<{ top: number; mainW: number; mainH: number; plotW: number; plotH: number } | null>(null);
  const measure = () => {
    const main = hwrapRef.current ?? canvasRef.current;
    const rect = plotRef.current?.getBoundingClientRect();
    layoutRef.current = { top: main?.offsetTop ?? 0, mainW: main?.clientWidth ?? 0, mainH: main?.clientHeight ?? 0, plotW: rect?.width ?? 0, plotH: rect?.height ?? 0 };
    return layoutRef.current;
  };
  const layout = () => layoutRef.current ?? measure();
  const drawStamps = () => {
    const stamps = stampsRef.current;
    const main = canvasRef.current;
    if (!stamps || !main) return;
    const dpr = window.devicePixelRatio || 1;
    const { top, mainW, mainH } = layout();
    // lo stile si scrive solo se cambia (leggere `style` non chiede l'impaginazione)
    if (stamps.style.top !== `${top}px`) stamps.style.top = `${top}px`;
    if (stamps.style.height !== `${mainH}px`) stamps.style.height = `${mainH}px`;
    const w = Math.max(1, Math.round(mainW * dpr));
    const h = Math.max(1, Math.round(mainH * dpr));
    if (stamps.width !== w) stamps.width = w;
    if (stamps.height !== h) stamps.height = h;
    const ctx = stamps.getContext('2d');
    if (!ctx) return;
    ctx.clearRect(0, 0, w, h);
    if (bare || !live.current.prefs.timeStamp) return;
    const rpp = rowsPerPixel(main.height);
    ctx.font = `${Math.round(11 * dpr)}px 'IBM Plex Sans', system-ui, sans-serif`;
    ctx.textBaseline = 'top';
    if (live.current.horizontal) {
      // le righe scorrono da destra a sinistra: l'ora sta in alto, a sinistra della riga del suo periodo (la riga nuova e' a destra)
      for (const m of marks.current) {
        const x = Math.round(w - (m.age / rpp) * (w / Math.max(1, main.height)));
        if (x < 0) continue;
        const pad = 3 * dpr;
        const tw = ctx.measureText(m.label).width;
        const left = Math.max(0, x - tw - pad * 2 - 2 * dpr);
        ctx.fillStyle = 'rgba(0, 0, 0, 0.55)';
        ctx.fillRect(left, 2 * dpr, tw + pad * 2, 14 * dpr);
        ctx.fillStyle = '#e8f1ff';
        ctx.fillText(m.label, left + pad, 4 * dpr);
      }
      return;
    }
    for (const m of marks.current) {
      const y = Math.round((m.age / rpp) * (h / Math.max(1, main.height)));
      if (y > h) continue;
      const pad = 3 * dpr;
      const tw = ctx.measureText(m.label).width;
      ctx.fillStyle = 'rgba(0, 0, 0, 0.55)';
      ctx.fillRect(4 * dpr, y + 2 * dpr, tw + pad * 2, 14 * dpr);
      ctx.fillStyle = '#e8f1ff';
      ctx.fillText(m.label, 4 * dpr + pad, y + 4 * dpr);
    }
  };
  // ogni riga nuova allontana di una riga i segni gia' scritti; quelli fuori dall'altezza si tolgono
  const bumpStamps = (startsPeriod: boolean) => {
    for (const m of marks.current) m.age += 1;
    if (startsPeriod) {
      const hhmmss = new Date().toISOString().slice(11, 19);
      marks.current.push({ label: live.current.band ? `${hhmmss}  ${live.current.band}` : hhmmss, age: 0 });
    }
    const limit = (canvasRef.current?.height ?? 600) * 2;
    marks.current = marks.current.filter((m) => m.age <= limit).slice(-40);
    drawStamps();
  };
  const curveRef = useRef<Float32Array | null>(null);
  const drawPlot = () => {
    const canvas = plotRef.current;
    if (!canvas) return;
    const dpr = window.devicePixelRatio || 1;
    const { plotW, plotH } = layout();
    const w = Math.max(1, Math.round(plotW * dpr));
    const h = Math.max(1, Math.round(plotH * dpr));
    if (canvas.width !== w) canvas.width = w;
    if (canvas.height !== h) canvas.height = h;
    drawSpectrum(canvas, curveRef.current, live.current.from, live.current.to);
  };

  // «grafica non supportata» non e' definitivo: un contesto perso o un driver che ha avuto un momento di crisi si riprendono, quindi
  // si riprova da soli ogni 15 s (era: restava cosi' fino al riavvio di Aurora)
  useEffect(() => {
    if (phase !== 'unsupported') return;
    const timer = window.setTimeout(() => {
      lostAt.current = [];
      setPhase('loading');
      setAttempt((a) => ({ forced: START, key: a.key + 1 }));
    }, 15_000);
    return () => window.clearTimeout(timer);
  }, [phase]);

  // ripiego 2D in uso (#182): ogni minuto si riprova la scheda grafica, che torna se il driver si e' ripreso
  useEffect(() => {
    if (phase !== 'ready' || kind !== 'canvas2d' || FORCE_2D) return;
    const timer = window.setTimeout(() => {
      lostAt.current = [];
      setAttempt((a) => ({ forced: undefined, key: a.key + 1 }));
    }, GPU_RETRY_MS);
    return () => window.clearTimeout(timer);
  }, [phase, kind, attempt.key]);

  useEffect(() => {
    const canvas = canvasRef.current;
    if (!canvas) return;
    let cancelled = false;
    let backend: WaterfallBackend | null = null;
    let unregister = () => {};
    let observer: ResizeObserver | null = null;

    createBackend(canvas, attempt.forced)
      .then((b) => {
        if (cancelled) {
          b?.destroy();
          return;
        }
        if (!b) {
          const next = NEXT[attempt.forced ?? 'auto'];
          if (next) setAttempt({ forced: next, key: attempt.key + 1 });
          else setPhase('unsupported');
          return;
        }
        backend = b;
        backendRef.current = b;
        b.setPalette(jtdxPaletteLut(paletteColors(live.current.prefs)));
        b.setTone(live.current.prefs.gain, live.current.prefs.zero);
        setKind(b.kind);
        setPhase('ready');
        // contesto grafico perso (#166: la finestra sparisce un attimo e la cascata resta bianca mentre lo spettro, disegnato
        // in 2D, continua): si ricrea il renderer su un canvas nuovo; la storia torna dall'anello condiviso
        b.onLost?.((reason) => {
          if (cancelled) return;
          const now = Date.now();
          lostAt.current = [...lostAt.current.filter((at) => now - at < 60_000), now];
          console.error(`Cascata: contesto grafico perso (${reason}), renderer ricreato (${lostAt.current.length} nell'ultimo minuto)`);
          if (lostAt.current.length > MAX_LOST_PER_MINUTE) {
            // il driver perde la GPU di continuo (processo grafico in lista nera): si passa al disegno senza scheda grafica
            setAttempt((a) => ({ forced: 'canvas2d', key: a.key + 1 }));
            return;
          }
          setAttempt((a) => ({ forced: a.forced, key: a.key + 1 }));
        });
        const fit = () => {
          const dpr = window.devicePixelRatio || 1;
          // ruotato, il riquadro di `getBoundingClientRect` ha i lati scambiati: valgono le misure senza la rotazione
          if (live.current.horizontal) {
            b.resize(Math.round(canvas.clientWidth * dpr), Math.round(canvas.clientHeight * dpr));
            return;
          }
          const rect = canvas.getBoundingClientRect();
          b.resize(Math.round(rect.width * dpr), Math.round(rect.height * dpr));
        };
        fit();
        observer = new ResizeObserver(() => {
          measure();
          fit();
          drawPlot();
          drawStamps();
        });
        observer.observe(canvas);
        if (plotRef.current) observer.observe(plotRef.current);
        // il riquadro intero: la barra sopra la cascata puo' spostarla senza cambiarne la misura
        if (boxRef.current) observer.observe(boxRef.current);
        if (hwrapRef.current) observer.observe(hwrapRef.current);

        const pacer = new RowPacer();
        const periodAverage = new PeriodAverage();
        let lastPhase = 0;
        // l'inizio del periodo resta in attesa finche' non e' pronta una riga (con WSJT-X una ogni 0,288 s)
        let pendingWrap = false;
        let wasTx = false;
        unregister = register((bins, fMinHz, fMaxHz) => {
          const { prefs: p, from, to, mode: m, transmitting: tx } = live.current;
          if (tx) {
            wasTx = true;
            return;
          }
          if (wasTx) {
            // fine della trasmissione: una riga gialla segna dove la cascata si e' fermata
            wasTx = false;
            b.pushRow(new Uint8Array(1), 2);
            bumpStamps(false);
          }
          // inizio del periodo (come `tr < m_tr0` di WideGraph::dataSink2): una riga verde al posto dei dati
          const period = periodSecs(m ?? 'FT8');
          const inPeriod = (Date.now() / 1000) % period;
          const wrapped = inPeriod < lastPhase;
          lastPhase = inPeriod;
          if (wrapped) periodAverage.reset();
          if (wrapped) pendingWrap = true;
          periodAverage.add(bins);
          const average = pacer.add(bins, ROW_SECS[p.speed], p.navg);
          if (!average) return;
          const startsPeriod = pendingWrap;
          pendingWrap = false;
          // la riga si puo' spegnere (Impostazioni > Cascata): il periodo nuovo comincia comunque
          if (startsPeriod && p.periodLine) {
            // piu' righe = linea piu' spessa e piu' facile da vedere (Impostazioni > Cascata, «Spessore della riga di inizio periodo»)
            // l'ora scritta resta all'inizio della riga: ogni riga in piu' fa scorrere i segni di una riga
            for (let i = 0; i < p.periodLineRows; i++) {
              b.pushRow(new Uint8Array(1), 1);
              bumpStamps(i === 0);
            }
            return;
          }
          const binWidthHz = (fMaxHz - fMinHz) / bins.length;
          const options = { binsPerPixel: p.binsPerPixel, startHz: from, endHz: to, scale: p.scale, flatten: p.flatten };
          const row = processRow(average, binWidthHz, options);
          if (row.codes.length === 0) return;
          b.pushRow(fitWidth(row.codes, WATERFALL_WIDTH));
          bumpStamps(false);
          if (Math.min(p.spectrumPercent, MAX_SPECTRUM_SHARE) > 0) {
            const cumulative = p.spectrumMode === 'cumulative' ? periodAverage.average() : null;
            const values = cumulative ? cumulativeCurve(cumulative, binWidthHz, options) : row.y;
            curveRef.current = liftCurve(spectrumCurve(values, cumulative ? 'cumulative' : 'current', p.gain2d, p.zero2d, p.flatten));
            drawPlot();
          }
        });
      })
      .catch(() => {
        if (!cancelled) setPhase('unsupported');
      });

    return () => {
      cancelled = true;
      backendRef.current = null;
      unregister();
      observer?.disconnect();
      backend?.destroy();
    };
    // passando da verticale a orizzontale il canvas e' nuovo: si ricrea il renderer (la storia torna dall'anello condiviso)
  }, [register, attempt, horizontal]);

  // Gain, Zero e tavolozza valgono subito su tutta la cascata gia' disegnata
  useEffect(() => {
    backendRef.current?.setTone(prefs.gain, prefs.zero);
  }, [prefs.gain, prefs.zero, phase]);
  const colors = paletteColors(prefs);
  useEffect(() => {
    backendRef.current?.setPalette(jtdxPaletteLut(colors));
  }, [colors, phase]);
  // il grafico si ridisegna anche se non arriva una riga (altezza, Start, ampiezza)
  useEffect(() => {
    measure();
    drawPlot();
  }, [prefs.spectrumPercent, range.from, range.to]);

  const quick = (name: 'gain' | 'zero') => (
    <label key={name} className="wf-slider" title={t(name === 'gain' ? 'tip.ui.wfGain' : 'tip.ui.wfZero')}>
      <span>{`${t(`wf.${name}`)} ${prefs[name]}`}</span>
      <input
        type="range"
        min={WF_LIMITS[name][0]}
        max={WF_LIMITS[name][1]}
        step={1}
        value={prefs[name]}
        aria-label={t(`wf.${name}`)}
        onChange={(e) => useWfPrefs.getState().set({ [name]: clampWf(name, Number(e.target.value)) })}
      />
    </label>
  );

  // il divisore fra cascata e spettro si trascina in alto e in basso: la quota dello spettro (`Spec %`) segue il mouse e resta salvata
  const startSpectrumResize = (e: React.PointerEvent<HTMLDivElement>) => {
    const box = boxRef.current;
    if (!box) return;
    const handle = e.currentTarget;
    try {
      handle.setPointerCapture(e.pointerId);
    } catch {
      // senza cattura il divisore funziona lo stesso: gli ascoltatori sono sul divisore e sulla finestra
    }
    const move = (ev: PointerEvent) => {
      const r = box.getBoundingClientRect();
      const px = Math.round(ev.clientY - r.top);
      useWfPrefs.getState().set({ mainPx: Math.min(Math.max(40, r.height - 36 - 14), Math.max(40, px)) });
    };
    const stop = () => {
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', stop);
      handle.removeEventListener('pointercancel', stop);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', stop);
    handle.addEventListener('pointercancel', stop);
  };

  // la barra dei comandi sopra la cascata (non sul telefono, dove lo spazio e' poco)
  const bar = !spectrumPx && !bare;
  return (
    <div ref={boxRef} className={`waterfall${bar ? ' waterfall--bar' : ''}${prefs.spectrumPercent === 0 || bare || horizontal ? ' waterfall--nospec' : ''}${horizontal ? ' waterfall--horizontal' : ''}${bare ? ' waterfall--bare' : ''}`} data-backend={kind} data-phase={phase}>
      {horizontal ? (
        <div ref={hwrapRef} className="wf-main wf-hwrap" style={{ flex: '1 1 0px' }}>
          <canvas key={`h${attempt.key}`} ref={canvasRef} className="wf-hcanvas" role="img" aria-label={t('wf.aria')} title={t('tip.panel.waterfall')} />
        </div>
      ) : (
        <canvas key={attempt.key} ref={canvasRef} className="wf-main" style={{ flex: spectrumPx || specPercent === 0 ? '1 1 0px' : bar ? `0 1 ${prefs.mainPx}px` : `${100 - specPercent} 1 0px` }} role="img" aria-label={t('wf.aria')} title={t('tip.panel.waterfall')} />
      )}
      {bar && specPercent > 0 ? (
        <div
          className="wf-splitter"
          role="separator"
          aria-orientation="horizontal"
          aria-label={t('wf.specHeight')}
          title={t('wf.specHeight')}
          onPointerDown={startSpectrumResize}
        />
      ) : null}
      <canvas
        ref={plotRef}
        className="wf-spectrum"
        aria-hidden="true"
        style={spectrumPx ? { flex: `0 0 ${spectrumPx}px`, display: specPercent > 0 ? 'block' : 'none' } : { flex: bar ? '1 1 0px' : `${specPercent} 1 0px`, display: specPercent > 0 ? 'block' : 'none' }}
      />
      <canvas ref={stampsRef} className="wf-stamps" aria-hidden="true" />
      {phase === 'unsupported' && <p className="waterfall-note">{t('wf.unsupported')}</p>}
      {phase === 'ready' && kind === 'canvas2d' && <p className="waterfall-compat">{t('wf.compat')}</p>}
      {bare ? null : (
        <div className="wf-controls">
          {quick('gain')}
          {quick('zero')}
        </div>
      )}
    </div>
  );
}
