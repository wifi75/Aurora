import type { DecodedMessage } from '../api/schemas';
import { senderOf } from './wishlist';

type RxOpts = { rxHz: number | null; windowHz: number; myCall: string; dxCall?: string | null; allOfDx: boolean };

/**
 * Le righe della Finestra RX (come «Rx Frequency» di WSJT-X): chi trasmette dove sta la barretta Rx (± la finestra del modo) e i messaggi
 * diretti a me. Con «Mostra tutti i messaggi della stazione in QSO» (`allOfDx`) si aggiungono anche tutti i messaggi della stazione che sto
 * lavorando, ovunque trasmetta. Le mie trasmissioni non passano da qui: le aggiunge la pagina dal registro Tx, senza filtro di frequenza.
 */
export function rxWindowRows(decodes: DecodedMessage[], opts: RxOpts): DecodedMessage[] {
  const me = opts.myCall.toUpperCase();
  const dx = (opts.dxCall ?? '').trim().toUpperCase();
  return decodes.filter(
    (d) =>
      (opts.rxHz !== null && Math.abs(d.freq_hz - opts.rxHz) <= opts.windowHz) ||
      (me !== '' && d.text.toUpperCase().split(/\s+/)[0]?.replace(/[<>]/g, '') === me) ||
      (opts.allOfDx && dx !== '' && senderOf(d.text)?.call.toUpperCase() === dx),
  );
}

/**
 * Come `rxWindowRows`, ma le righe gia' entrate restano (segnalazione #173): in WSJT-X/JTDX la finestra «Rx Frequency» si riempie al momento
 * della decodifica e spostare la barretta Rx (per esempio chiamando il DX) non toglie le righe di prima. `kept` ricorda gli id gia' mostrati
 * e va svuotato quando si svuotano le decodifiche.
 */
export function stickyRxWindowRows(decodes: DecodedMessage[], opts: RxOpts, kept: Set<number>): DecodedMessage[] {
  for (const d of rxWindowRows(decodes, opts)) kept.add(d.id);
  if (kept.size > decodes.length * 2) {
    const present = new Set(decodes.map((d) => d.id));
    for (const id of kept) if (!present.has(id)) kept.delete(id);
  }
  return decodes.filter((d) => kept.has(d.id));
}
