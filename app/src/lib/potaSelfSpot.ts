/*
 * Autospot POTA dell'attivatore (richiesta #176): le regole della pagina per il reinvio automatico. Gli interruttori, i limiti e l'invio
 * stanno nel core (`online_info::Settings::pota_spot`, `pota_spot_auto`); il parco e' quello dell'attivazione (`potaActivation`).
 */

/** Quanto devono restare ferme frequenza e modo prima del reinvio automatico (si gira la manopola: non si spotta a ogni scatto). */
export const AUTO_SETTLE_MS = 15_000;

/** Il codice del parco come lo vuole lo spot di POTA (es. IT-0001), lo stesso controllo del core. */
export function validSpotPark(reference: string): boolean {
  return /^[A-Z0-9]{1,4}-[0-9]{4,5}$/.test(reference);
}

/** La chiave che dice se frequenza o modo sono cambiati: kHz arrotondati ai 100 Hz, come li manda il core; `null` se non si sa. */
export function spotKey(dialHz: number | undefined, mode: string | undefined): string | null {
  if (!dialHz || dialHz <= 0 || !mode) return null;
  return `${Math.round(dialHz / 100)}|${mode.trim().toUpperCase()}`;
}
