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
/** I limiti della pausa scelta dall'operatore (Impostazioni del modo: «Pausa prima di tornare in ricezione (Auto)») e i valori del menu. */
export const AUTO_RX_DELAY_MIN_MS = 300;
export const AUTO_RX_DELAY_MAX_MS = 3000;
export const AUTO_RX_DELAY_CHOICES_MS = [300, 500, 800, 1000, 1500, 2000, 3000] as const;
/** Dove il PC ricorda la pausa (solo di questo PC, come la pausa dell'Auto CQ). */
export const AUTO_RX_DELAY_KEY = 'aurora-digi-auto-rx-delay';

/** La pausa valida: non numerico o assente torna a 1,5 s, un valore fuori intervallo al limite piu' vicino (millisecondi interi). */
export function clampAutoRxDelayMs(v: unknown): number {
  const n = typeof v === 'number' ? v : typeof v === 'string' && v.trim() !== '' ? Number(v) : Number.NaN;
  if (!Number.isFinite(n)) return AUTO_RX_DELAY_MS;
  return Math.round(Math.min(AUTO_RX_DELAY_MAX_MS, Math.max(AUTO_RX_DELAY_MIN_MS, n)));
}

/** Legge la pausa salvata (1,5 s senza impostazione o con l'archivio che non risponde). */
export function readAutoRxDelayMs(storage: Pick<Storage, 'getItem'> | null): number {
  try {
    return clampAutoRxDelayMs(storage?.getItem(AUTO_RX_DELAY_KEY));
  } catch {
    return AUTO_RX_DELAY_MS;
  }
}

/** Salva la pausa (gia' limitata) e la restituisce; senza archivio vale solo finche' la pagina e' aperta. */
export function writeAutoRxDelayMs(storage: Pick<Storage, 'setItem'> | null, ms: number): number {
  const v = clampAutoRxDelayMs(ms);
  try {
    storage?.setItem(AUTO_RX_DELAY_KEY, String(v));
  } catch {
    // senza archivio vale fino alla chiusura
  }
  return v;
}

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
  return autoCloseStep(s) === 'close';
}

/**
 * Il passo di Auto a fine pausa. Non dipende da Auto acceso: una trasmissione aperta da Auto si chiude SEMPRE da sola a fine testo, anche
 * se nel frattempo l'operatore ha spento Auto (decisione del proprietario: il PTT non deve mai restare acceso); per riaprire invece
 * serve Auto acceso (`autoShouldOpen`).
 * - `close`: tutto il testo e' uscito, si torna in ricezione;
 * - `flush`: con `<WORDMODE:ON>` l'ultima parola senza spazio finale resta nella finestra (parte solo con lo spazio): dopo la pausa la
 *   si manda cosi' com'e', e quando e' uscita il passo successivo chiude. Senza questo, in PSK la portante resterebbe accesa per sempre;
 * - `null`: niente da fare (ancora testo in uscita, trasmissione non di Auto, gia' in chiusura...).
 */
export function autoCloseStep(s: AutoCloseState, wordMode = false): 'close' | 'flush' | null {
  if (!s.owned || !s.sending || s.opening || s.closing || s.macroBusy) return null;
  if (s.sent < s.queued) return null;
  if (s.boxLength === s.queued) return 'close';
  return wordMode && s.boxLength > s.queued ? 'flush' : null;
}

/**
 * Arma il ritorno in ricezione: se `state()` dice che c'e' un passo da fare, dopo `delayMs` (di base AUTO_RX_DELAY_MS, sempre limitato
 * fra 0,3 e 3 s) lo richiede di nuovo (nel frattempo un
 * tasto, una macro o Esc possono aver cambiato tutto) e solo allora chiama `close` o `flush`. Restituisce la funzione che disarma (ogni
 * nuovo tasto o carattere uscito disarma e riarma: il conto riparte da capo).
 */
export function armAutoClose(state: () => AutoCloseState, close: () => void, flush: () => void = () => undefined, wordMode: () => boolean = () => false, delayMs: number = AUTO_RX_DELAY_MS): () => void {
  if (autoCloseStep(state(), wordMode()) === null) return () => undefined;
  const id = setTimeout(() => {
    const step = autoCloseStep(state(), wordMode());
    if (step === 'close') close();
    else if (step === 'flush') flush();
  }, clampAutoRxDelayMs(delayMs));
  return () => clearTimeout(id);
}

/** Tempo massimo di una chiusura chiesta da Auto: se l'evento di fine trasmissione si perde (WebSocket che si riconnette) lo stato
 * «in chiusura» non deve restare per sempre, altrimenti i tasti non arriverebbero piu' al motore (anche con TX manuale). 10 s bastano
 * per finire la coda di qualunque modo dopo un testo gia' uscito. */
export const AUTO_CLOSING_MAX_MS = 10_000;

/** Se lo stato «in chiusura» va lasciato: il motore non trasmette piu' (lo dice lo snapshot, anche senza l'evento) o e' passato troppo. */
export function closingOver(closing: boolean, sending: boolean, since: number, now: number): boolean {
  return closing && (!sending || now - since >= AUTO_CLOSING_MAX_MS);
}

/** Cosa fare alla risposta dell'apertura: se nel frattempo e' arrivato Esc (o RX/TX, Ferma) la trasmissione appena aperta si ferma
 * subito (`abort`), senza diventare di Auto e senza accodare niente; altrimenti la si prende (`take`). */
export function openOutcome(cancelled: boolean): 'abort' | 'take' {
  return cancelled ? 'abort' : 'take';
}

/** Il testo scritto mentre l'apertura viaggiava: quello oltre il testo aperto, se la casella lo continua (altrimenti niente). */
export function typedDuringOpen(opened: string, now: string): string {
  return now.startsWith(opened) ? now.slice(opened.length) : '';
}

/** Lasciando la pagina: una trasmissione aperta da Auto e ancora accesa si chiude (il timer della pausa sparisce con la pagina e nessuno
 * la chiuderebbe piu'). Chiusura normale: il motore finisce il testo in coda. */
export function closeOnLeave(owned: boolean, sending: boolean): boolean {
  return owned && sending;
}

/** Se riaprire dopo una chiusura di Auto: l'operatore ha scritto mentre si chiudeva, la trasmissione e' finita bene (non Esc), il testo
 * partito e' gia' uscito dalla finestra, Auto e' ancora acceso e nessuna macro e' in viaggio. */
export function shouldReopen(s: { reopen: boolean; closing: boolean; sending: boolean; progressEmpty: boolean; auto: boolean; box: string; macroBusy: boolean }): boolean {
  return s.reopen && !s.closing && !s.sending && s.progressEmpty && s.auto && s.box.trim() !== '' && !s.macroBusy;
}
