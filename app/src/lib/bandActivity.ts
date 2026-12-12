import type { DecodedMessage } from '../api/schemas';
import { senderOf } from './wishlist';
import { isCallToMe } from './mycall';

/** Il messaggio contiene il nominativo della stazione con cui si sta facendo il QSO. */
export function fromDx(text: string, dx: string | null | undefined): boolean {
  const call = dx?.trim().toUpperCase();
  return !!call && text.toUpperCase().split(/\s+/).some((w) => w.replace(/[<>]/g, '') === call);
}

/**
 * Righe di Attivita' di banda con «Messaggi del QSO solo nella Finestra RX» acceso: i messaggi a me e quelli della stazione in QSO stanno
 * nella Finestra RX, ma il messaggio piu' recente trasmesso dal DX e non rivolto a me (il suo CQ o la risposta a un altro) resta, cosi' la stazione non
 * sparisce dall'elenco con direzione, distanza e paese (#193, Pere). Ordine invariato.
 */
export function bandRowsWithRxWindow(activity: DecodedMessage[], deCall: string | null | undefined, dxCall: string | null | undefined): DecodedMessage[] {
  const dx = dxCall?.trim().toUpperCase() ?? '';
  let dxNewest: DecodedMessage | null = null;
  for (const d of activity) {
    if (d.id >= 0 && dx !== '' && senderOf(d.text)?.call.toUpperCase() === dx && !isCallToMe(d.text, deCall) && (!dxNewest || d.time_ms >= dxNewest.time_ms)) dxNewest = d;
  }
  return activity.filter((d) => !isCallToMe(d.text, deCall) && (!fromDx(d.text, dxCall) || d === dxNewest));
}
