import { useStation } from '../state/station';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { getControls, postControl, postReport, postRxFrequency, postTune, postTxFrequency, type ControlId } from '../api/client';
import { usePrefs } from '../lib/prefs';
import type { StationStatus } from '../api/schemas';
import { useT, type Key } from '../i18n';
import { toast, type ToastKind } from '../lib/toast';
import { replyErrorMessage } from '../lib/replyError';
import { txAudioEdgeHz, txAudioWarning } from '../lib/txAudio';
import { TxQuickControls } from './TxQuickControls';
import { holdControl, releaseControl, useShownControls } from '../lib/pendingControls';

/** Il rapporto del motore («-07», «+05») come lo mostra il campo numerico («-7», «5»); `null` se non c'e' o non e' un numero. */
function reportField(report: string | null | undefined): string | null {
  if (report == null) return null;
  const db = Number.parseInt(report.trim(), 10);
  return Number.isFinite(db) ? String(db) : null;
}

interface Props {
  /** La trasmissione e' aperta su questo PC (AURORA_ALLOW_TX=1). */
  txAllowed: boolean;
  /** Frequenza audio di partenza (Hz). */
  initialFrequency?: number;
  /** Stato del motore: frequenze e rapporto. */
  status?: StationStatus | null;
}

/**
 * Comandi: Tx, Rx e Rapporto in grande, con le frecce che copiano una frequenza sull'altra, e il pulsante Hold Tx Freq. Il resto (stazione DX,
 * CQ, messaggio libero, Tx/Rx Split, Canc DX) e' stato tolto o spostato nella Trasmissione.
 */
export function TxCommands({ txAllowed, initialFrequency = 1500, status: statusProp }: Props) {
  // senza stato passato lo legge da solo: cosi' chi lo contiene non deve ridisegnarsi a ogni arrivo dello stato
  const ownStatus = useStation((st) => st.status);
  const status = statusProp === undefined ? ownStatus : statusProp;
  const t = useT();
  const client = useQueryClient();
  const controls = useQuery({ queryKey: ['controls'], queryFn: getControls, refetchInterval: 3000, retry: false });
  const state = useShownControls(controls.data ?? {});
  const reachable = !controls.isError;
  const [report, setReport] = useState(reportField(status?.report) ?? '-10');
  const [txHz, setTxHz] = useState(String(status?.tx_df ?? initialFrequency));
  const [rxHz, setRxHz] = useState(String(status?.rx_df ?? initialFrequency));
  // i messaggi dei Comandi come avvisi a comparsa (toast): una riga sotto i pulsanti finiva sopra il bordo della finestra
  const setNote = (text: string, kind: ToastKind = 'ok') => {
    if (text) toast(text, kind);
  };
  // «Pulsante Tune nel pannello Comandi» delle Impostazioni: portante sulla frequenza Tx per un periodo, ripremuto la ferma (come WSJT-X)
  const showTune = usePrefs((p) => p.prefs.cmdTune);
  const [tuning, setTuning] = useState(false);
  useEffect(() => {
    if (!tuning) return;
    // il motore la ferma da solo dopo un periodo (15 s in FT8): poco dopo il pulsante torna spento
    const stop = window.setTimeout(() => setTuning(false), 16_000);
    return () => window.clearTimeout(stop);
  }, [tuning]);
  const toggleTune = () => {
    const on = !tuning;
    void run(t(on ? 'cmd.tuneOn' : 'cmd.tuneOff'), async () => {
      await postTune(on);
      setTuning(on);
    });
  };

  // la frequenza vera e' quella del motore: quando cambia lì si aggiorna anche qui
  useEffect(() => {
    if (status?.tx_df != null) setTxHz(String(status.tx_df));
  }, [status?.tx_df]);
  useEffect(() => {
    if (status?.rx_df != null) setRxHz(String(status.rx_df));
  }, [status?.rx_df]);
  // anche il rapporto: il motore lo prende dall'SNR del DX quando scegli o rispondi a una stazione (il `rptSpinBox` di WSJT-X); quello
  // scritto qui a mano torna dal motore uguale e resta finche' il motore non ne prende uno nuovo (stazione dopo, o in FT8/FT4 un nuovo
  // messaggio del DX con un altro SNR, come WSJT-X). Prima restava fermo al valore d'apertura (-10)
  useEffect(() => {
    const shown = reportField(status?.report);
    if (shown !== null) setReport(shown);
  }, [status?.report]);

  const run = async (what: string, action: () => Promise<void>) => {
    try {
      await action();
      // i comandi che si vedono gia' cambiare (frequenze, interruttori) non mandano avvisi; solo quelli che non si vedono (Tune, rapporto)
      if (what) setNote(what);
    } catch (error) {
      setNote(replyErrorMessage(error, t), 'error');
    }
  };

  const setControl = (id: ControlId, on?: boolean) =>
    run('', async () => {
      if (on !== undefined) holdControl(id, on);
      await postControl(id, on).catch((e: unknown) => {
        releaseControl(id);
        throw e;
      });
      if (on !== undefined) client.setQueryData(['controls'], (old: object | undefined) => ({ ...old, [id]: on }));
      await client.invalidateQueries({ queryKey: ['controls'] });
    });

  const applyTx = () => {
    const hz = Number(txHz);
    if (Number.isFinite(hz)) void run('', () => postTxFrequency(hz));
  };
  const applyRx = () => {
    const hz = Number(rxHz);
    if (Number.isFinite(hz)) void run('', () => postRxFrequency(hz));
  };
  const onEnter = (apply: () => void) => (e: React.KeyboardEvent) => {
    if (e.key === 'Enter') apply();
  };
  const applyReport = () => {
    const db = Math.round(Number(report));
    if (Number.isFinite(db) && db >= -50 && db <= 49) void run(t('cmd.reportSet', { db: `${db >= 0 ? '+' : ''}${db}` }), () => postReport(db));
  };

  const hold = state.hold_tx === true;
  // frequenza Tx fuori da 200-2700 Hz: il campo diventa rosso e sotto si spiega perche' (la radio li' puo' tagliare la potenza)
  const txWarn = txAudioWarning(Number(txHz), status?.mode);
  return (
    <div className="tx-panel tx-commands">
      <div className="tx-main">
        {!txAllowed && <p className="muted tx-note">{t('tx.closed')}</p>}
        {!reachable && <p className="muted tx-note">{t('ctl.unavailable')}</p>}

        {/* Tx, Rx e Rapporto in grande: campo, unita' e il pulsante che copia l'altra frequenza */}
        <div className="cmd-big" role="group" aria-label={t('ctl.sec.freq')}>
          <label className="cmd-big-row">
            <span className="cmd-big-lab">Tx</span>
            <input type="number" className={`cmd-big-in${txWarn ? ' cmd-big-in--warn' : ''}`} aria-label="Tx" aria-invalid={txWarn ? true : undefined} title={txWarn ? t(txWarn === 'high' ? 'tx.audioHigh' : 'tx.audioLow', { hz: txHz, edge: txAudioEdgeHz(Number(txHz), status?.mode, txWarn) }) : t('tip.ctl.tx')} min={200} max={3000} value={txHz} onChange={(e) => setTxHz(e.target.value)} onBlur={applyTx} onKeyDown={onEnter(applyTx)} />
            <span className="cmd-big-unit">Hz</span>
            <button type="button" className="glass cmd-big-btn" disabled={!reachable} title={t('tip.ctl.rx_to_tx')} aria-label="Tx=Rx" onClick={() => void setControl('rx_to_tx')}>
              ▲
            </button>
          </label>
          <label className="cmd-big-row">
            <span className="cmd-big-lab">Rx</span>
            <input type="number" className="cmd-big-in" aria-label="Rx" title={t('tip.ctl.rx')} min={100} max={3000} value={rxHz} onChange={(e) => setRxHz(e.target.value)} onBlur={applyRx} onKeyDown={onEnter(applyRx)} />
            <span className="cmd-big-unit">Hz</span>
            <button type="button" className="glass cmd-big-btn" disabled={!reachable} title={t('tip.ctl.tx_to_rx')} aria-label="Rx=Tx" onClick={() => void setControl('tx_to_rx')}>
              ▼
            </button>
          </label>
          <label className="cmd-big-row">
            <span className="cmd-big-lab" title={t('tip.cmd.report')}>
              {t('cmd.report')}
            </span>
            <input type="number" className="cmd-big-in" aria-label={t('cmd.report')} title={t('tip.cmd.report')} min={-50} max={49} value={report} onChange={(e) => setReport(e.target.value)} onBlur={applyReport} onKeyDown={onEnter(applyReport)} />
            <span className="cmd-big-unit">dB</span>
          </label>
        </div>
        {/* i pulsanti dei Comandi in una riga: Hold Tx Freq e Log QSO (qui si aggiungeranno gli altri) */}
        {/* «Spot DX» non c'e' piu' qui: era un doppione del pulsante del DX Cluster (scelta del proprietario 2026-11-11) */}
        <div className="cmd-buttons" role="group">
          <button
            type="button"
            className={`glass chip cmd-hold${hold ? ' glass--on' : ''}`}
            aria-pressed={hold}
            disabled={!reachable}
            title={t('tip.ctl.hold_tx')}
            onClick={() => void setControl('hold_tx', !hold)}
          >
            {t('ctl.hold_tx' as Key)}
          </button>
          {showTune ? (
            <button
              type="button"
              className={`glass chip cmd-tune${tuning ? ' cmd-tune--on' : ''}`}
              aria-pressed={tuning}
              disabled={!reachable || !txAllowed}
              title={t('tip.cmd.tune')}
              onClick={toggleTune}
            >
              {t('cmd.tune')}
            </button>
          ) : null}
          <TxQuickControls inline />
        </div>
      </div>
    </div>
  );
}
