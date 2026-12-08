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

/** I codici d'errore del core che hanno un testo tradotto (`pact.err.<codice>`); gli altri mostrano il testo del core. */
export const SPOT_ERROR_CODES = ['off', 'auto_off', 'park_invalid', 'no_call', 'no_freq', 'mode_unsupported', 'too_soon', 'auto_needs_manual', 'unchanged', 'rejected', 'http', 'network'] as const;

export function spotErrorKey(code: string | null | undefined): `pact.err.${(typeof SPOT_ERROR_CODES)[number]}` | null {
  return code && (SPOT_ERROR_CODES as readonly string[]).includes(code) ? (`pact.err.${code}` as `pact.err.${(typeof SPOT_ERROR_CODES)[number]}`) : null;
}

/** La chiave che dice se frequenza o modo sono cambiati: kHz arrotondati ai 100 Hz, come li manda il core; `null` se non si sa. */
export function spotKey(dialHz: number | undefined, mode: string | undefined): string | null {
  if (!dialHz || dialHz <= 0 || !mode) return null;
  return `${Math.round(dialHz / 100)}|${mode.trim().toUpperCase()}`;
}
