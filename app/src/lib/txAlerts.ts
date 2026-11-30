import type { TxAlert } from '../api/schemas';

/** Il PTT non spento ha il suo avviso rosso fisso (`PttStuckBanner`): non si ripete negli avvisi della trasmissione. */
/** Anche «trasmissione ferma» ha il suo avviso: una notifica in alto per 30 secondi (`TxStoppedToast`), non piu' una barra rossa per due minuti. */
const OWN_BANNER = new Set(['ptt_stuck', 'ptt_abandoned', 'tx_stopped']);

/** Gli avvisi da mostrare nella barra: tutti tranne quelli del PTT; prima i rossi (ROS alto, trasmissione fermata), poi gli altri, nell'ordine del motore. */
export function visibleTxAlerts(alerts: readonly TxAlert[] | null | undefined): TxAlert[] {
  const list = (alerts ?? []).filter((a) => !OWN_BANNER.has(a.kind));
  return [...list.filter((a) => txAlertTone(a) === 'danger'), ...list.filter((a) => txAlertTone(a) !== 'danger')];
}

/** Rosso per il ROS alto e per la trasmissione fermata, ambra per gli altri. */
export function txAlertTone(a: TxAlert): 'danger' | 'warn' {
  return a.kind === 'high_swr' || a.kind === 'tx_stopped' ? 'danger' : 'warn';
}
