import { useEffect, useMemo, useRef, useState, type ReactNode } from 'react';
import { createPortal } from 'react-dom';
import { ApiError, postFrequency } from '../../api/client';
import { useT } from '../../i18n';
import { formatRadioFrequency } from '../../lib/radioDisplay';
import { parseTypedFrequency, TUNE_ROOT_ATTR, TUNE_STEP_ATTR, WheelAccumulator } from '../../lib/frequencyTuning';
import { toast } from '../../lib/toast';

type T = ReturnType<typeof useT>;

interface Options {
  /** «Rotellina sul display della frequenza» accesa. */
  wheel: boolean;
  /** La radio risponde, non trasmette e il display e' quello della testata del PC: solo allora si sintonizza. */
  canTune: boolean;
  /** Frequenza letta dalla radio (Hz). */
  currentHz: number;
}

/** Quanto resta a schermo la frequenza appena mandata se la radio non ne riporta una nuova (poi torna quella letta). */
const SENT_HOLD_MS = 3000;

function tuneError(e: unknown, t: T): string {
  const code = e instanceof ApiError ? e.code : '';
  if (code === 'bad_frequency') return t('rd.tune.badBand');
  if (code === 'transmitting') return t('rx.err.tx');
  if (code === 'local_only') return t('rx.err.local');
  if (code === 'rig_unavailable') return t('rd.tune.noRig');
  return t('rx.err.generic');
}

function tuneTarget(e: Event): { digit: Element; step: number } | null {
  const el = e.target instanceof Element ? e.target : null;
  const digit = el?.closest(`[${TUNE_STEP_ATTR}]`);
  if (!digit || !digit.closest(`[${TUNE_ROOT_ATTR}]`)) return null;
  const step = Number(digit.getAttribute(TUNE_STEP_ATTR));
  return Number.isFinite(step) && step > 0 ? { digit, step } : null;
}

/**
 * Sintonia dal display in testata (#173): la rotellina del mouse sulle cifre (con l'opzione accesa) sposta la frequenza del passo della
 * cifra sotto il puntatore, sommando gli scatti e mandando un solo comando dopo una breve pausa; il clic su una cifra apre la casella per
 * scrivere la frequenza (sempre disponibile). Con la radio spenta, senza CAT o in trasmissione non parte niente.
 * Restituisce la frequenza da mostrare (quella in arrivo mentre si gira) e la casella da disegnare.
 */
export function useFrequencyTuning({ wheel, canTune, currentHz }: Options): { shownHz: number; editor: ReactNode } {
  const t = useT();
  const [pending, setPending] = useState<number | null>(null);
  const [sent, setSent] = useState<number | null>(null);
  const [edit, setEdit] = useState<{ left: number; top: number } | null>(null);
  const live = useRef({ wheel, canTune, currentHz, sent, t });
  live.current = { wheel, canTune, currentHz, sent, t };

  const send = useRef(async (hz: number) => {
    setSent(hz);
    try {
      await postFrequency(hz);
    } catch (e) {
      setSent(null);
      toast(tuneError(e, live.current.t), 'error');
    }
  });
  const acc = useMemo(() => new WheelAccumulator((hz) => void send.current(hz), setPending), []);

  // la radio riporta la frequenza nuova (o passa il tempo): si torna a mostrare quella letta
  useEffect(() => {
    if (sent === null) return;
    const id = setTimeout(() => setSent(null), SENT_HOLD_MS);
    return () => clearTimeout(id);
  }, [sent]);
  useEffect(() => {
    if (sent !== null && currentHz === sent) setSent(null);
  }, [currentHz, sent]);

  // radio spenta o in trasmissione mentre si gira: gli scatti in attesa non partono
  useEffect(() => {
    if (!canTune) {
      acc.cancel();
      setEdit(null);
    }
  }, [canTune, acc]);
  useEffect(() => () => acc.cancel(), [acc]);

  useEffect(() => {
    const onWheel = (e: WheelEvent) => {
      const hit = tuneTarget(e);
      const now = live.current;
      if (!hit || !now.wheel || !now.canTune || e.deltaY === 0) return;
      e.preventDefault();
      acc.tick(now.sent ?? now.currentHz, hit.step, e.deltaY < 0 ? 1 : -1);
    };
    const onClick = (e: MouseEvent) => {
      const hit = tuneTarget(e);
      if (!hit || !live.current.canTune) return;
      e.preventDefault();
      e.stopPropagation();
      const r = hit.digit.getBoundingClientRect();
      setEdit({ left: Math.max(4, Math.min(r.left - 40, window.innerWidth - 230)), top: r.bottom + 6 });
    };
    document.addEventListener('wheel', onWheel, { passive: false });
    document.addEventListener('click', onClick, true);
    return () => {
      document.removeEventListener('wheel', onWheel);
      document.removeEventListener('click', onClick, true);
    };
  }, [acc]);

  const shownHz = currentHz > 0 ? (pending ?? sent ?? currentHz) : currentHz;
  const editor = edit
    ? createPortal(
        <FrequencyEditor
          left={edit.left}
          top={edit.top}
          initialHz={sent ?? currentHz}
          onApply={(hz) => {
            setEdit(null);
            acc.cancel();
            void send.current(hz);
          }}
          onClose={() => setEdit(null)}
        />,
        document.body,
      )
    : null;
  return { shownHz, editor };
}

/** La casella per scrivere la frequenza: Invio applica, Esc (o il clic altrove) annulla; un valore sbagliato resta con il messaggio. */
export function FrequencyEditor({ left, top, initialHz, onApply, onClose }: { left: number; top: number; initialHz: number; onApply: (hz: number) => void; onClose: () => void }) {
  const t = useT();
  const [text, setText] = useState(() => formatRadioFrequency(initialHz, 'hz'));
  const [error, setError] = useState<string | null>(null);
  const apply = () => {
    const parsed = parseTypedFrequency(text);
    if (parsed.ok) onApply(parsed.hz);
    else setError(t(parsed.error === 'empty' ? 'rd.tune.err.empty' : parsed.error === 'range' ? 'rd.tune.err.range' : 'rd.tune.err.format'));
  };
  return (
    <div className="rd-tune-editor" style={{ left, top }} role="dialog" aria-label={t('rd.tune.title')}>
      <input
        className="rd-tune-input data"
        autoFocus
        value={text}
        aria-label={t('rd.tune.title')}
        title={t('rd.tune.hint')}
        aria-invalid={error ? true : undefined}
        onFocus={(e) => e.currentTarget.select()}
        onChange={(e) => {
          setText(e.target.value);
          setError(null);
        }}
        onKeyDown={(e) => {
          if (e.key === 'Enter') {
            e.preventDefault();
            apply();
          } else if (e.key === 'Escape') {
            e.preventDefault();
            onClose();
          }
        }}
        onBlur={onClose}
      />
      <small className="rd-tune-hint">{error ?? t('rd.tune.hint')}</small>
      {error ? <span className="visually-hidden" role="alert">{error}</span> : null}
    </div>
  );
}
