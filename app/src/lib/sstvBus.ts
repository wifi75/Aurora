import type { AuroraEvent } from '../api/schemas';

/** Un evento SSTV del flusso (righe dell'immagine, stato). */
export type SstvStreamEvent = Extract<AuroraEvent, { type: 'sstv' }>;

type Listener = (event: SstvStreamEvent) => void;

const listeners = new Set<Listener>();

/** Chi disegna l'immagine in arrivo si iscrive qui: le righe non passano dallo stato della Stazione. */
export function onSstv(listener: Listener): () => void {
  listeners.add(listener);
  return () => {
    listeners.delete(listener);
  };
}

export function emitSstv(event: SstvStreamEvent): void {
  for (const l of listeners) l(event);
}

/*
 * «Solo il tono» (accesso al ripetitore): finita la trasmissione la pagina torna alla ricezione, ma dopo il solo tono si resta nella
 * vista di trasmissione, perche' l'immagine si manda subito dopo (#235). L'evento di fine non dice se era il solo tono, quindi chi
 * lo avvia lo segna qui e la pagina lo legge alla fine.
 */
const TONE_ONLY_WINDOW_MS = 30_000;
let toneOnlyAt = 0;

/** Il compositore ha appena chiesto «solo il tono». */
export function markToneOnly(now: number = Date.now()): void {
  toneOnlyAt = now;
}

/** La trasmissione finita era il solo tono? Si legge una volta sola. */
export function takeToneOnly(now: number = Date.now()): boolean {
  const was = toneOnlyAt !== 0 && now - toneOnlyAt <= TONE_ONLY_WINDOW_MS;
  toneOnlyAt = 0;
  return was;
}
