import { useEffect, useRef } from 'react';
import { useT } from '../i18n';
import { toast } from '../lib/toast';
import { useStation } from '../state/station';
import { alertText } from './TxPanel';

/** Quanto resta in alto l'avviso «Trasmissione ferma» (millisecondi). */
export const TX_STOPPED_TOAST_MS = 30_000;

/**
 * «Trasmissione ferma: ...»: l'operatore deve sapere perche' Aurora ha smesso di trasmettere (segnalazione #92), ma non serve una barra rossa
 * fissa: una notifica in alto al centro, nello spazio libero della testata, per 30 secondi. Parte una volta per ogni arresto (se il motore
 * ripete lo stesso avviso mentre e' ancora nello stato non si ripete; sparito l'avviso, un arresto uguale ne mostra uno nuovo).
 */
export function TxStoppedToast() {
  const t = useT();
  const stopped = useStation((s) => (s.status?.tx_alerts ?? []).find((a) => a.kind === 'tx_stopped'));
  const shown = useRef<string | null>(null);
  useEffect(() => {
    if (!stopped) {
      shown.current = null;
      return;
    }
    const key = stopped.detail ?? '';
    if (shown.current === key) return;
    shown.current = key;
    // sempre, anche con le notifiche «info» spente: prima era una barra rossa che si vedeva comunque
    toast(alertText(stopped, t), 'info', TX_STOPPED_TOAST_MS, true);
  }, [stopped, t]);
  return null;
}
