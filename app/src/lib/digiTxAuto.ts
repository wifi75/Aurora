/**
 * Il tasto «Auto» della trasmissione dei modi testuali (pagina Digimodi): con Auto acceso scrivere nella finestra di trasmissione apre
 * da solo la trasmissione (come premere TX) e, quando tutto il testo scritto e' uscito via radio, la richiude (come premere RX).
 *
 * Regole (decise dal proprietario):
 * - si parte SOLO da un tasto premuto dall'operatore: queste funzioni si chiamano da `txEdit` (tastiera e menu della finestra), mai da
 *   un effetto sullo stato. Cosi' Auto non trasmette mai all'avvio, dopo una macro o quando il testo cambia per altri motivi;
 * - si apre solo se il testo e' cresciuto e ha almeno un carattere che non sia uno spazio: Backspace, Taglia, Pulisci non aprono mai;
 * - si chiude solo una trasmissione aperta da Auto: quelle aperte con TX o da una macro (`<TX>` senza `<RX>`) restano dell'operatore;
 * - la chiusura e' quella del pulsante RX (`/digi/tx/close`): il motore finisce il testo gia' in coda (in CW l'ultimo carattere intero),
 *   manda la coda del modo e torna in ricezione. Non taglia mai nulla.
 */

/** La pausa dopo l'ultimo carattere uscito prima di tornare in ricezione. Il motore conta come «uscito» un carattere solo quando i suoi
 * campioni sono passati alla scheda audio (evento `tx_sent`), e la chiusura finisce comunque il testo in coda: la pausa non serve a
 * salvare l'ultimo carattere ma a non far scattare il PTT fra una parola e l'altra di chi scrive a mano (1,5 s: una pausa normale
 * fra due parole battute a tastiera resta in trasmissione, una pausa vera torna in ricezione). */
export const AUTO_RX_DELAY_MS = 1500;

/** Lo stato che serve per decidere se aprire. */
export interface AutoOpenState {
  /** Auto acceso. */
  auto: boolean;
  /** Il modo trasmette testo (non la fonia SSB). */
  textMode: boolean;
  /** Il motore sta gia' trasmettendo. */
  sending: boolean;
  /** Una richiesta di apertura e' gia' in viaggio (niente doppio PTT). */
  opening: boolean;
  /** Una chiusura chiesta da Auto non e' ancora finita: i tasti restano nella finestra e si riapre alla fine. */
  closing: boolean;
  /** Macro ancora in viaggio verso il motore. */
  macroBusy: boolean;
}

/** Se un tasto premuto (testo da `prev` a `next`) deve aprire la trasmissione. */
export function autoShouldOpen(s: AutoOpenState, prev: string, next: string): boolean {
  if (!s.auto || !s.textMode || s.sending || s.opening || s.closing || s.macroBusy) return false;
  return next.length > prev.length && next.trim() !== '';
}

/** Lo stato che serve per decidere se chiudere. */
export interface AutoCloseState {
  /** La trasmissione in corso l'ha aperta Auto. */
  owned: boolean;
  sending: boolean;
  opening: boolean;
  closing: boolean;
  macroBusy: boolean;
  /** Lunghezza della finestra di trasmissione. */
  boxLength: number;
  /** Caratteri passati al motore e caratteri gia' usciti (vedi `TxProgress`). */
  queued: number;
  sent: number;
}

/**
 * Se la trasmissione aperta da Auto e' arrivata in fondo: tutto il testo della finestra e' passato al motore ed e' uscito. Non si chiede
 * `queued > 0`: chi scrive un carattere e lo cancella prima che parta resta con la trasmissione aperta e niente in coda, e in PSK la
 * portante resterebbe accesa per sempre.
 */
export function autoShouldClose(s: AutoCloseState): boolean {
  if (!s.owned || !s.sending || s.opening || s.closing || s.macroBusy) return false;
  return s.boxLength === s.queued && s.sent >= s.queued;
}

/**
 * Arma il ritorno in ricezione: se `state()` dice che si puo' chiudere, dopo AUTO_RX_DELAY_MS lo richiede di nuovo (nel frattempo un
 * tasto, una macro o Esc possono aver cambiato tutto) e solo allora chiama `close`. Restituisce la funzione che disarma (ogni nuovo
 * tasto o carattere uscito disarma e riarma: il conto riparte da capo).
 */
export function armAutoClose(state: () => AutoCloseState, close: () => void): () => void {
  if (!autoShouldClose(state())) return () => undefined;
  const id = setTimeout(() => {
    if (autoShouldClose(state())) close();
  }, AUTO_RX_DELAY_MS);
  return () => clearTimeout(id);
}
