/**
 * Una macro premuta mentre si trasmette si accoda al testo che c'e' gia' in coda, come nel programma di riferimento (prima, per scelta
 * del proprietario, ricominciava da capo e buttava il testo non ancora partito). Qui le parti pure: la finestra di trasmissione dopo la
 * ripartenza e l'ordine delle richieste al motore.
 */

/** La finestra di trasmissione dopo la ripartenza: restano i primi `kept` caratteri (gia' passati al modulatore), poi la macro nuova. */
export function restartBox(box: string, kept: number, message: string): string {
  return box.slice(0, Math.max(0, Math.min(kept, box.length))) + message;
}

/**
 * Le pressioni delle macro in fila: le richieste partono una dopo l'altra nell'ordine dei tasti (mai due insieme, cosi' il motore le
 * riceve in ordine e l'ultima vince davvero), senza limite. `isLatest` dice se una pressione e' ancora l'ultima: solo l'ultima apre o
 * chiude la trasmissione e pulisce la finestra. `cancel` (Esc) rende vecchie tutte quelle fatte.
 */
export function createLatestSequencer() {
  let gen = 0;
  let chain: Promise<unknown> = Promise.resolve();
  return {
    run<T>(job: () => Promise<T>): { gen: number; done: Promise<T> } {
      const mine = ++gen;
      const done = chain.then(job, job);
      chain = done.catch(() => undefined);
      return { gen: mine, done };
    },
    isLatest: (g: number) => g === gen,
    cancel: () => {
      gen++;
    },
  };
}

/**
 * Cosa chiede al motore una macro che trasmette o premuta mentre si trasmette (dopo `planMacro`):
 * - `restart`: senza trasmissione in corso parte una trasmissione nuova con `text` (`open`: finito il testo si resta in trasmissione);
 * - `append`: con una trasmissione in corso il testo della macro si accoda a quello che c'e' gia', come nel programma di riferimento
 *   (`open`: finito il testo si resta in trasmissione, altrimenti si chiude a fine coda);
 * - `close`: nessun testo e la macro torna in ricezione (`<RX>`, `<RXC>`, `<RXE>`) oppure `<TXTOGGLE>` mentre si trasmette: come nel
 *   programma di riferimento il ritorno in ricezione e' un segno in coda, quindi avviene quando il testo gia' in coda e' finito (non
 *   subito, e non si butta niente); per l'arresto immediato c'e' `<ESCAPE>`;
 * - `none`: niente da chiedere (nessun testo e si resta in trasmissione, o non si trasmette).
 */
export type MacroTxStep = { kind: 'restart'; text: string; open: boolean } | { kind: 'append'; text: string; open: boolean } | { kind: 'close' } | { kind: 'none' };

export function macroTxStep(what: string, busy: boolean, open: boolean, toggle = false): MacroTxStep {
  if (what.trim() !== '') return busy ? { kind: 'append', text: what, open } : { kind: 'restart', text: what, open };
  if (busy && (toggle || !open)) return { kind: 'close' };
  return { kind: 'none' };
}
