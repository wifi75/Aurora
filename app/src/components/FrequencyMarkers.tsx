import { useEffect, useRef, useState, type KeyboardEvent, type PointerEvent as ReactPointerEvent } from 'react';
import { useT } from '../i18n';
import { hzAt, leftPercent } from '../lib/markers';
import { hzAtTop, topPercent } from '../lib/wfAxis';

interface Props {
  fMinHz: number;
  fMaxHz: number;
  /** Frequenze di ricezione e trasmissione che riporta il motore (Hz); assenti = nessun segnaposto. */
  rxHz?: number | null;
  txHz?: number | null;
  /** Larghezza del segnale del modo in uso (Hz): le barre la occupano a destra della frequenza. 0 o assente = barra sottile. */
  bandwidthHz?: number;
  /** Dove comincia il segnale rispetto alla frequenza (Hz, MSK144 -1000: centrato). */
  startOffsetHz?: number;
  /** Con il Filtro acceso: Hz sotto e sopra Rx della finestra decodificata (asimmetrica come in JTDX); fuori la cascata si scurisce. */
  filter?: { below: number; above: number } | null;
  /** «Bars» del Wide Graph: le linee verticali Rx e Tx e le due linee che seguono il puntatore. Spento restano solo le etichette. */
  showBars?: boolean;
  /** «Freq» del Wide Graph: la frequenza sotto il puntatore. */
  showFreq?: boolean;
  onRx(hz: number): void;
  onTx(hz: number): void;
  /** Cascata orizzontale (#202): la frequenza sta sull'asse verticale (alte in alto), le barre diventano orizzontali. */
  vertical?: boolean;
}

const STEP = 10;
const BIG_STEP = 50;

/**
 * Le due barre del motore sopra la cascata: verde = frequenza di ricezione, rossa = trasmissione, larghe quanto il segnale del modo.
 * Si trascinano; un clic sinistro sulla cascata sposta la verde, il tasto destro (o Maiusc+clic) la rossa, anche durante la trasmissione.
 */
/** Ogni quanto si manda la frequenza al motore mentre si trascina (ms): la barra si muove subito, i comandi non si accavallano. */
const SEND_EVERY_MS = 80;
/** Dopo il rilascio la barra resta dove l'ha lasciata l'operatore finche' il motore non conferma (al massimo questo tempo). */
const HOLD_MS = 1500;

export function FrequencyMarkers({ fMinHz, fMaxHz, rxHz: rxEngine, txHz: txEngine, bandwidthHz = 0, startOffsetHz = 0, filter = null, showBars = true, showFreq = false, onRx: sendRx, onTx: sendTx, vertical = false }: Props) {
  const t = useT();
  // posizione mostrata subito durante il trascinamento: non si aspetta la risposta del motore a ogni movimento (prima la barra andava a scatti)
  const [local, setLocal] = useState<{ rx?: number; tx?: number }>({});
  const pending = useRef<{ rx?: number; tx?: number }>({});
  const timers = useRef<{ rx?: ReturnType<typeof setTimeout>; tx?: ReturnType<typeof setTimeout> }>({});
  const lastSent = useRef<{ rx: number; tx: number }>({ rx: 0, tx: 0 });
  const holdUntil = useRef<{ rx: number; tx: number }>({ rx: 0, tx: 0 });

  const throttled = (kind: 'rx' | 'tx', send: (hz: number) => void) => (hz: number) => {
    const rounded = Math.round(hz);
    setLocal((l) => ({ ...l, [kind]: rounded }));
    holdUntil.current[kind] = Date.now() + HOLD_MS;
    pending.current[kind] = rounded;
    const flush = () => {
      timers.current[kind] = undefined;
      const value = pending.current[kind];
      if (value === undefined) return;
      pending.current[kind] = undefined;
      lastSent.current[kind] = Date.now();
      send(value);
    };
    const wait = SEND_EVERY_MS - (Date.now() - lastSent.current[kind]);
    if (wait <= 0) flush();
    else if (timers.current[kind] === undefined) timers.current[kind] = setTimeout(flush, wait);
  };
  const onRx = throttled('rx', sendRx);
  const onTx = throttled('tx', sendTx);

  // quando il motore conferma (o passa il tempo di attesa) torna a valere il valore del motore
  useEffect(() => {
    const id = setInterval(() => {
      setLocal((l) => {
        const now = Date.now();
        const next = { ...l };
        if (l.rx !== undefined && (l.rx === rxEngine || now > holdUntil.current.rx) && timers.current.rx === undefined) next.rx = undefined;
        if (l.tx !== undefined && (l.tx === txEngine || now > holdUntil.current.tx) && timers.current.tx === undefined) next.tx = undefined;
        return next.rx === l.rx && next.tx === l.tx ? l : next;
      });
    }, 100);
    return () => clearInterval(id);
  }, [rxEngine, txEngine]);
  useEffect(() => () => {
    clearTimeout(timers.current.rx);
    clearTimeout(timers.current.tx);
  }, []);
  const rxHz = local.rx ?? rxEngine;
  const txHz = local.tx ?? txEngine;
  const box = useRef<HTMLDivElement | null>(null);
  // posizione del puntatore sulla cascata (0-1): le linee bianche di JTDX (`HoverOverlayPixmap`) e il suggerimento «Freq»
  const [hover, setHover] = useState<number | null>(null);

  // posizione del puntatore lungo l'asse delle frequenze (0-1): da sinistra, o dall'alto con la cascata orizzontale
  const fraction = (clientX: number, clientY: number): number | null => {
    const r = box.current?.getBoundingClientRect();
    if (!r) return null;
    if (vertical) return r.height > 0 ? Math.min(1, Math.max(0, (clientY - r.top) / r.height)) : null;
    return r.width > 0 ? Math.min(1, Math.max(0, (clientX - r.left) / r.width)) : null;
  };
  const hzOfFraction = (f: number) => (vertical ? hzAtTop(f, fMinHz, fMaxHz) : hzAt(f, fMinHz, fMaxHz));
  const hzFromPointer = (clientX: number, clientY: number): number => {
    const f = fraction(clientX, clientY);
    return f === null ? fMinHz : hzOfFraction(f);
  };
  /** Posizione (0-100) di una frequenza lungo l'asse: `left` in verticale, `top` (alte in alto) con la cascata orizzontale. */
  const pos = (hz: number) => (vertical ? topPercent(hz, fMinHz, fMaxHz) : leftPercent(hz, fMinHz, fMaxHz));

  // la barra che si sta trascinando: la sua etichetta diventa piena del suo colore per leggere bene gli Hz, al rilascio torna trasparente
  const [dragging, setDragging] = useState<'rx' | 'tx' | null>(null);

  const drag = (apply: (hz: number) => void, kind: 'rx' | 'tx', anyButton = false) => (e: ReactPointerEvent<HTMLElement>) => {
    if (e.button !== 0 && !(anyButton && e.button === 2)) return;
    e.stopPropagation();
    const handle = e.currentTarget;
    // nei browser c'e' sempre; nell'ambiente dei test no
    handle.setPointerCapture?.(e.pointerId);
    setDragging(kind);
    const move = (ev: PointerEvent) => apply(hzFromPointer(ev.clientX, ev.clientY));
    const stop = () => {
      setDragging(null);
      handle.removeEventListener('pointermove', move);
      handle.removeEventListener('pointerup', stop);
      handle.removeEventListener('pointercancel', stop);
    };
    handle.addEventListener('pointermove', move);
    handle.addEventListener('pointerup', stop);
    handle.addEventListener('pointercancel', stop);
  };

  const keys = (hz: number, apply: (hz: number) => void) => (e: KeyboardEvent<HTMLElement>) => {
    const step = e.shiftKey ? BIG_STEP : STEP;
    if (e.key === 'ArrowRight' || (vertical && e.key === 'ArrowUp')) apply(Math.min(fMaxHz, hz + step));
    else if (e.key === 'ArrowLeft' || (vertical && e.key === 'ArrowDown')) apply(Math.max(fMinHz, hz - step));
    else return;
    e.preventDefault();
  };

  const marker = (kind: 'rx' | 'tx', hz: number | null | undefined, apply: (hz: number) => void, name: string) =>
    hz == null ? null : (
      <div
        key={kind}
        className={`wf-marker wf-marker--${kind}${bandwidthHz > 0 ? ' wf-marker--band' : ''}${showBars ? '' : ' wf-marker--nobars'}${dragging === kind ? ' wf-marker--dragging' : ''}`}
        style={
          vertical
            ? // il bordo alto della barra e' la frequenza piu' alta del segnale
              { top: `${pos(hz + startOffsetHz + bandwidthHz)}%`, ...(bandwidthHz > 0 ? { height: `${(bandwidthHz / (fMaxHz - fMinHz)) * 100}%` } : {}) }
            : {
                left: `${leftPercent(hz + startOffsetHz, fMinHz, fMaxHz)}%`,
                ...(bandwidthHz > 0 ? { width: `${(bandwidthHz / (fMaxHz - fMinHz)) * 100}%` } : {}),
              }
        }
        aria-orientation={vertical ? 'vertical' : 'horizontal'}
        role="slider"
        tabIndex={0}
        aria-label={name}
        title={kind === 'rx' ? t('tip.marker.rx') : t('tip.marker.tx')}
        aria-valuemin={fMinHz}
        aria-valuemax={fMaxHz}
        aria-valuenow={hz}
        onPointerDown={drag(apply, kind)}
        onKeyDown={keys(hz, apply)}
      >
        <span className="wf-marker-tag">{`${kind === 'rx' ? 'Rx' : 'Tx'} ${hz}`}</span>
        <span className="wf-marker-line" />
      </div>
    );

  const hoverLeft = hover === null ? null : hover * 100;
  const hoverWidth = bandwidthHz > 0 ? (bandwidthHz / (fMaxHz - fMinHz)) * 100 : 0;
  // in verticale la frequenza cresce verso l'alto: la seconda linea (fine del segnale) sta sopra la prima
  const along = (p: number) => (vertical ? { top: `${p}%` } : { left: `${p}%` });
  const second = (p: number) => (vertical ? Math.max(0, p - hoverWidth) : Math.min(100, p + hoverWidth));
  const middle = (p: number) => (vertical ? Math.max(0, p - hoverWidth / 2) : Math.min(100, p + hoverWidth / 2));
  return (
    <div ref={box} className={`wf-markers${vertical ? ' wf-markers--vertical' : ''}`}>
      <div
        className="wf-pad"
        onPointerMove={(e) => {
          const f = fraction(e.clientX, e.clientY);
          if (f !== null && (showBars || showFreq)) setHover(f);
        }}
        onPointerLeave={() => setHover(null)}
        onPointerDown={(e) => {
          // come JTDX: tasto sinistro = Rx, tasto destro (o Maiusc+clic) = Tx; tenendo premuto e trascinando la barra segue il puntatore.
          // Vale anche mentre si trasmette: il motore sposta subito il tono (con «cambi di frequenza Tx durante la trasmissione» acceso)
          if (e.button !== 0 && e.button !== 2) return;
          const apply = e.button === 2 || e.shiftKey ? onTx : onRx;
          apply(hzFromPointer(e.clientX, e.clientY));
          drag(apply, apply === onTx ? 'tx' : 'rx', true)(e);
        }}
        onContextMenu={(e) => e.preventDefault()}
      />
      {filter != null && rxHz != null ? (
        <>
          {vertical ? (
            <>
              <div className="wf-filter-shade" aria-hidden="true" style={{ top: 0, height: `${pos(Math.min(fMaxHz, rxHz + filter.above))}%` }} />
              <div className="wf-filter-shade" aria-hidden="true" style={{ top: `${pos(Math.max(fMinHz, rxHz - filter.below))}%`, bottom: 0 }} />
            </>
          ) : (
            <>
              <div className="wf-filter-shade" aria-hidden="true" style={{ left: 0, width: `${leftPercent(Math.max(fMinHz, rxHz - filter.below), fMinHz, fMaxHz)}%` }} />
              <div className="wf-filter-shade" aria-hidden="true" style={{ left: `${leftPercent(Math.min(fMaxHz, rxHz + filter.above), fMinHz, fMaxHz)}%`, right: 0 }} />
            </>
          )}
        </>
      ) : null}
      {showBars && hoverLeft !== null ? (
        <>
          <div className="wf-hover-line" aria-hidden="true" style={along(hoverLeft)} />
          {hoverWidth > 0 ? <div className="wf-hover-line" aria-hidden="true" style={along(second(hoverLeft))} /> : null}
        </>
      ) : null}
      {/* la frequenza del mouse al centro tra le due linee (inizio e fine del segnale), non sulla prima: il numero resta l'inizio */}
      {showFreq && hoverLeft !== null ? (
        <div className="wf-hover-freq" aria-hidden="true" style={along(middle(hoverLeft))}>
          {hzOfFraction(hover ?? 0)}
        </div>
      ) : null}
      {marker('rx', rxHz, onRx, t('marker.rx'))}
      {marker('tx', txHz, onTx, t('marker.tx'))}
    </div>
  );
}
