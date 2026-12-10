/** Parti di un nominativo composto che non sono il nominativo: come `is_suffix` del core (`qso-native/src/message.rs`). */
function isSuffix(part: string): boolean {
  return ['P', 'R', 'M', 'A', 'QRP', 'MM', 'AM', 'LH'].includes(part) || /^\d$/.test(part);
}

/** Nominativo senza prefisso o suffisso: `EA8/IU3ABC` e `IU3ABC/P` danno `IU3ABC` (come `base_call` del core). */
function baseOf(call: string): string {
  const parts = call.toUpperCase().split('/').filter((p) => p !== '');
  const core = parts.filter((p) => !isSuffix(p)).reduce<string | null>((best, p) => (best === null || p.length >= best.length ? p : best), null);
  return core ?? parts[0] ?? '';
}

/**
 * Il messaggio e' rivolto a me? In FT8 il primo nominativo e' il destinatario: se e' il mio, qualcuno mi sta chiamando. Con i nominativi
 * non standard il destinatario arriva tra `<>` («<EA8/IU3ABC> K1ABC -10»): si confronta il nominativo di base da entrambe le parti, come
 * il core (`classify.rs`). Un `<...>` (codice non risolto) non e' mai il mio.
 */
export function isCallToMe(text: string, myCall: string | null | undefined): boolean {
  const me = baseOf(myCall?.trim() ?? '');
  if (!me) return false;
  const first = text.trim().toUpperCase().split(/\s+/)[0] ?? '';
  const call = first.replace(/^<(.*)>$/, '$1');
  if (call === '' || call === '...') return false;
  return baseOf(call) === me;
}

/** Un messaggio di chiusura del QSO (RR73 o 73): collegamento fatto, non c'e' piu' nulla da rispondere. */
export function isClosingMessage(text: string): boolean {
  const last = text.trim().toUpperCase().split(/\s+/).pop();
  return last === 'RR73' || last === '73';
}
