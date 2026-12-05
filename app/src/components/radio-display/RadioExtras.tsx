import { useState, useSyncExternalStore } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, getCat, postCatExtra, postSplitOff, postSplitOn, type CatExtraItem } from '../../api/client';
import { useT } from '../../i18n';
import { coreText } from '../../lib/coreText';
import { toast } from '../../lib/toast';
import { formatVfo } from '../../lib/radioExtras';
import { displayModel } from '../../lib/radioDisplay';
import { useStation } from '../../state/station';

/** Cosa fa il clic su ogni indicatore (suggerimento ed etichetta per gli screen reader). */
const ACTION_TIP = {
  preamp: 'rx.act.preamp',
  att: 'rx.act.att',
  agc: 'rx.act.agc',
  nb: 'rx.act.nb',
  nr: 'rx.act.nr',
  notch: 'rx.act.notch',
  atu: 'rx.act.atu',
  tune: 'rx.act.tune',
  pwr_up: 'rx.act.pwrUp',
  pwr_down: 'rx.act.pwrDown',
  vfo: 'rx.act.vfo',
  rit: 'rx.act.rit',
  xit: 'rx.act.xit',
} as const;

/**
 * Lettura dei dati in piu' della radio e clic sugli indicatori, condivisi dal display esteso e dai display a pannello unico
 * (FT-2000, IC-7610): l'indicatore appena cliccato resta in attesa finche' la radio non ha risposto.
 */
/** Quanto resta accesa la scritta TX dopo «TUNE»: la radio accorda da sola (qualche secondo di portante) e il CAT non lo dice. */
export const TUNE_TX_MS = 6000;
const tuneTx = { until: 0, subs: new Set<() => void>() };

/** Segna l'accordatura appena avviata: il display accende TX per {@link TUNE_TX_MS}. */
export function markTuning(now = Date.now()) {
  tuneTx.until = now + TUNE_TX_MS;
  tuneTx.subs.forEach((f) => f());
  setTimeout(() => tuneTx.subs.forEach((f) => f()), TUNE_TX_MS + 50);
}

/** La radio sta accordando dopo un «TUNE» del display. */
export function useTuning(): boolean {
  return useSyncExternalStore(
    (f) => {
      tuneTx.subs.add(f);
      return () => tuneTx.subs.delete(f);
    },
    () => Date.now() < tuneTx.until,
  );
}

export function useCatExtras() {
  const t = useT();
  const cat = useQuery({ queryKey: ['cat'], queryFn: getCat, retry: false, refetchInterval: 3000 });
  const queryClient = useQueryClient();
  const [waiting, setWaiting] = useState<CatExtraItem | null>(null);
  const click = async (item: CatExtraItem): Promise<boolean> => {
    if (waiting !== null) return false;
    setWaiting(item);
    try {
      await postCatExtra(item);
      // l'accordatore della radio trasmette da solo: TX acceso sul display mentre accorda
      if (item === 'tune' && cat.data?.config.backend !== 'tci') markTuning();
      return true;
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      const detail = e instanceof ApiError && e.detail ? coreText(e.detail, t) : undefined;
      if (code === 'local_only') toast(t('rx.err.local'), 'error');
      else if (code === 'transmitting') toast(t('rx.err.tx'), 'error');
      else if (code === 'unsupported') toast(detail ?? t('rx.err.unsupported'), 'error');
      else toast(detail ?? t('rx.err.generic'), 'error');
      return false;
    } finally {
      setWaiting(null);
      await queryClient.invalidateQueries({ queryKey: ['cat'] });
    }
  };
  return { cat, rig: cat.data?.status.rig, waiting, click };
}

/** TUNE acceso a scatto: un clic avvia l'accordatura automatica e il tasto resta acceso (giallo) finche' non lo si spegne a mano con un altro clic. */
const tuneLatch = { on: false, subs: new Set<() => void>() };
function setTuneLatch(on: boolean) {
  tuneLatch.on = on;
  tuneLatch.subs.forEach((f) => f());
}

/** Lo stato del tasto TUNE e il suo clic, uguali in ogni display. Acceso se l'hai acceso tu o se la radio dice che l'accordatore e' inserito. */
export function useTuneButton() {
  const { cat, rig, waiting, click } = useCatExtras();
  const latched = useSyncExternalStore(
    (f) => {
      tuneLatch.subs.add(f);
      return () => tuneLatch.subs.delete(f);
    },
    () => tuneLatch.on,
  );
  const x = rig?.extras ?? {};
  const lit = latched || x.tuner === true;
  const press = async () => {
    // si decide dal tasto acceso da te, non da cio' che dice la radio: con l'accordatore gia' inserito il clic deve comunque accordare
    if (latched) {
      // spento a mano: si prova a disinserire l'accordatore della radio; il tasto si spegne comunque (la radio puo' non accettarlo da CAT)
      await click('atu');
      setTuneLatch(false);
      return;
    }
    if (await click('tune')) setTuneLatch(true);
  };
  const show = x.tuner != null || (cat.data !== undefined && cat.data.config.read_extras !== true && cat.data.config.backend !== 'none');
  return { lit, press, waiting, show };
}

/** Suggerimento del clic su un indicatore. */
export function actionTip(item: CatExtraItem) {
  return ACTION_TIP[item];
}

/** Il tasto TUNE da solo, per il display compatto: dentro il display, tra la frequenza e RX; giallo quando l'accordatore lavora. `null` se la radio non lo ha. */
export function TuneChip({ className = '' }: { className?: string }) {
  const t = useT();
  const { lit, press, waiting, show } = useTuneButton();
  if (!show) return null;
  return (
    <button
      type="button"
      className={`rd-tune${lit ? ' rd-tune--on' : ''}${waiting === 'tune' ? ' rd-tune--wait' : ''} ${className}`.trim()}
      title={t(ACTION_TIP.tune)}
      aria-label={`TUNE: ${t(ACTION_TIP.tune)}`}
      aria-pressed={lit}
      aria-busy={waiting === 'tune'}
      disabled={waiting !== null}
      onClick={() => void press()}
    >
      TUNE
    </button>
  );
}

/**
 * Sotto il display resta poco: la frequenza del secondo VFO (se la radio la da') e il tasto TUNE. Preamplificatore, ATT, AGC, NB/NR, guadagni, RIT/XIT, VFO,
 * alimentazione, ALC e compressione non si mostrano piu' (scelta del proprietario, 2026-11-18): meno richieste alla radio e niente «clic» dei misuratori.
 */
export function RadioExtras({ hidePwr = false, hideVfos = false }: { hidePwr?: boolean; hideVfos?: boolean } = {}) {
  const t = useT();
  const { cat, rig, waiting } = useCatExtras();
  const tune = useTuneButton();
  const x = rig?.extras ?? {};
  const dialHz = displayModel(useStation((s) => s.status)).dialHz;
  void hidePwr;
  const vfoB = !hideVfos && x.vfo_b_hz ? `${formatVfo(x.vfo_b_hz)}${x.vfo_b_mode ? ` ${x.vfo_b_mode}` : ''}` : null;
  // TUNE: la radio dice di avere l'accordatore, oppure non si leggono i dati in piu' e non si sa (se non lo ha, il clic spiega perche')
  const showTune = x.tuner != null || (cat.data !== undefined && cat.data.config.read_extras !== true && cat.data.config.backend !== 'none');
  // SPLIT sotto TUNE: sempre con lo split scelto nelle Impostazioni (gialla se la radio e' in split, neutra se no; un clic commuta), e
  // anche senza scelta se la radio e' in split per conto suo (acceso a mano o da un altro programma: il clic lo spegne)
  const { show: showSplit } = useSplitState();
  if (!vfoB && !showTune && !showSplit) return null;
  return (
    <div className="rx-extras" aria-label={t('rx.grp')}>
      {vfoB ? (
        <div className="rx-vfos" title={t('tip.rx.vfoB')}>
          {dialHz > 0 ? (
            <div className="rx-vfob rx-vfob--a">
              <span className="rx-vfob-tag">VFOA</span>
              <span className="rx-vfob-freq">{formatVfo(dialHz)}</span>
            </div>
          ) : null}
          <div className="rx-vfob">
            <span className="rx-vfob-tag">VFOB</span>
            <span className="rx-vfob-freq">{vfoB}</span>
          </div>
        </div>
      ) : null}
      {showTune ? (
        <div className="rx-chips">
          <button
            type="button"
            className={`rx-chip rx-chip--btn${tune.lit ? ' rx-chip--on' : ''}${waiting === 'tune' ? ' rx-chip--wait' : ''}`}
            title={t(ACTION_TIP.tune)}
            aria-label={`TUNE: ${t(ACTION_TIP.tune)}`}
            aria-pressed={tune.lit}
            aria-busy={waiting === 'tune'}
            disabled={waiting !== null}
            onClick={() => void tune.press()}
          >
            TUNE
          </button>
        </div>
      ) : null}
      <SplitButton />
    </div>
  );
}

/** Quando mostrare SPLIT e in che stato e': con lo split scelto nelle Impostazioni sempre, anche senza scelta se la radio e' in split per conto suo. */
export function useSplitState() {
  const { cat, rig } = useCatExtras();
  const on = rig?.split === true;
  const setting = cat.data?.config.split ?? 'none';
  const show = on || (setting !== 'none' && cat.data !== undefined && cat.data.config.backend !== 'none');
  return { show, on, emulated: setting === 'emulate' };
}

/**
 * Il tasto SPLIT. Acceso (giallo): la radio e' in split, un clic lo spegne (simplex sul VFO di ricezione). Spento (neutro): un clic lo
 * accende come prima di una trasmissione con «Split: Radio». Solo su clic: Aurora non scrive da sola lo stato alla radio. Mai in trasmissione.
 * `variant` 'extras' = chip sotto TUNE; 'display' = piccolo tasto dentro il display (come TUNE) o nella riga compatta.
 */
export function SplitButton({ variant = 'extras', className = '' }: { variant?: 'extras' | 'display'; className?: string }) {
  const { show, on, emulated } = useSplitState();
  const t = useT();
  const queryClient = useQueryClient();
  const transmitting = useStation((s) => s.status?.transmitting ?? false);
  const [busy, setBusy] = useState(false);
  if (!show) return null;
  const toggle = async () => {
    if (busy || transmitting) return;
    // con lo split simulato la radio resta in simplex per scelta: si spiega, senza mandare nulla alla radio
    if (!on && emulated) {
      toast(t('rx.err.splitEmulate'), 'error');
      return;
    }
    setBusy(true);
    try {
      await (on ? postSplitOff() : postSplitOn());
    } catch (e) {
      const code = e instanceof ApiError ? e.code : '';
      const detail = e instanceof ApiError && e.detail ? coreText(e.detail, t) : undefined;
      if (code === 'transmitting') toast(t('rx.err.tx'), 'error');
      else if (code === 'dx_split') toast(t('rx.err.dxSplit'), 'error');
      else if (code === 'unsupported') toast(detail ?? t('rx.err.unsupported'), 'error');
      else toast(detail ?? t('rx.err.generic'), 'error');
    } finally {
      setBusy(false);
      await queryClient.invalidateQueries({ queryKey: ['cat'] });
    }
  };
  const tip = t(on ? 'rx.act.splitOff' : 'rx.act.splitOn');
  const aria = `SPLIT: ${tip}`;
  if (variant === 'display') {
    return (
      <button
        type="button"
        className={`rd-tune rd-split${on ? ' rd-tune--on' : ''}${busy ? ' rd-tune--wait' : ''} ${className}`.trim()}
        title={tip}
        aria-label={aria}
        aria-pressed={on}
        aria-busy={busy}
        disabled={busy || transmitting}
        onClick={() => void toggle()}
      >
        SPLIT
      </button>
    );
  }
  return (
    <div className="rx-chips rx-chips--split">
      <button
        type="button"
        className={`rx-chip rx-chip--btn${on ? ' rx-chip--split' : ''}${busy ? ' rx-chip--wait' : ''}`}
        title={tip}
        aria-label={aria}
        aria-pressed={on}
        aria-busy={busy}
        disabled={busy || transmitting}
        onClick={() => void toggle()}
      >
        SPLIT
      </button>
    </div>
  );
}
