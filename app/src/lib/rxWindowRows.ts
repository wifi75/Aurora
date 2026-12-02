import type { DecodedMessage } from '../api/schemas';
import { senderOf } from './wishlist';

/**
 * Le righe della Finestra RX (come «Rx Frequency» di WSJT-X): chi trasmette dove sta la barretta Rx (± la finestra del modo) e i messaggi
 * diretti a me. Con «Mostra tutti i messaggi della stazione in QSO» (`allOfDx`) si aggiungono anche tutti i messaggi della stazione che sto
 * lavorando, ovunque trasmetta. Le mie trasmissioni non passano da qui: le aggiunge la pagina dal registro Tx, senza filtro di frequenza.
 */
export function rxWindowRows(
  decodes: DecodedMessage[],
  opts: { rxHz: number | null; windowHz: number; myCall: string; dxCall?: string | null; allOfDx: boolean },
): DecodedMessage[] {
  const me = opts.myCall.toUpperCase();
  const dx = (opts.dxCall ?? '').trim().toUpperCase();
  return decodes.filter(
    (d) =>
      (opts.rxHz !== null && Math.abs(d.freq_hz - opts.rxHz) <= opts.windowHz) ||
      (me !== '' && d.text.toUpperCase().split(/\s+/)[0]?.replace(/[<>]/g, '') === me) ||
      (opts.allOfDx && dx !== '' && senderOf(d.text)?.call.toUpperCase() === dx),
  );
}
