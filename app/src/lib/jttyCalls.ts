// JTTY: nominativi per le etichette sulla cascata e prefisso MyCall della chat (WSJT-X 3.3.0; regole in docs/analisi-jtty.md).

/** Distanza fra i toni (Hz): l'etichetta sta al centro dei quattro toni, 1,5 passi sopra il piu' basso. */
export const JTTY_TONE_HZ = 31.25;
/** Un'etichetta sparisce cosi' tanti secondi dopo l'ultimo aggiornamento. */
export const JTTY_LABEL_HOLD_S = 60;

export type JttyLabelKind = 'me' | 'own' | 'cq' | 'other';
export interface JttyLabel {
  call: string;
  kind: JttyLabelKind;
  /** Frequenza del tono piu' basso della decodifica (Hz). */
  freqHz: number;
  /** Secondi (qualunque origine, purche' la stessa per tutti) dell'ultimo aggiornamento. */
  atS: number;
}

/** Il centro dell'etichetta sulla cascata. */
export const labelCentreHz = (freqHz: number): number => freqHz + 1.5 * JTTY_TONE_HZ;

const LOCATOR4 = /^[A-R]{2}[0-9]{2}$/;
const REPORT_OR_POWER = /^(?:[+-]\d{1,2}|\d{1,4}[WM]?|R[+-]\d{1,2})$/;

/** Un nominativo: 3-11 caratteri A-Z 0-9 /, con almeno una cifra e una lettera, non un locatore a quattro caratteri ne' un rapporto o una potenza. */
export function isJttyCall(word: string): boolean {
  if (!/^[A-Z0-9/]{3,11}$/.test(word)) return false;
  if (!/[0-9]/.test(word) || !/[A-Z]/.test(word)) return false;
  if (LOCATOR4.test(word) || REPORT_OR_POWER.test(word)) return false;
  return true;
}

/**
 * Il nominativo che un messaggio mette in etichetta: il primo dopo `CQ` (con `DX` facoltativo) oppure quello davanti ai due punti.
 * Un nominativo conta solo se dopo c'e' un'altra parola o il messaggio ha smesso di crescere (`complete`).
 */
export function labelCallOf(text: string, complete: boolean): string | null {
  const t = text.trim().toUpperCase();
  const colon = /^([A-Z0-9/]{3,11}):(?:\s|$)/.exec(t);
  const named = colon?.[1];
  if (named !== undefined && isJttyCall(named)) return named;
  const words = t.split(/\s+/).filter(Boolean);
  if (words[0] !== 'CQ') return null;
  let i = 1;
  if (words[i] === 'DX') i += 1;
  const w = words[i];
  if (w === undefined || !isJttyCall(w)) return null;
  return i + 1 < words.length || complete ? w : null;
}

const RANK: Record<JttyLabelKind, number> = { me: 0, own: 1, cq: 2, other: 3 };

/**
 * Aggiorna le etichette con una decodifica: una per nominativo (la piu' recente); `mine` e' il mio nominativo; `own`: la trasmissione e' mia.
 * Scarta quelle vecchie di 60 s.
 */
export function updateLabels(prev: JttyLabel[], text: string, complete: boolean, freqHz: number, nowS: number, mine: string, own: boolean): JttyLabel[] {
  const kept = prev.filter((l) => nowS - l.atS <= JTTY_LABEL_HOLD_S);
  const call = labelCallOf(text, complete);
  if (!call) return kept;
  const me = mine.trim().toUpperCase();
  const mentionsMe = me !== '' && text.toUpperCase().split(/[^A-Z0-9/]+/).includes(me);
  const isCq = /^\s*CQ\b/i.test(text);
  const kind: JttyLabelKind = own ? 'own' : mentionsMe ? 'me' : isCq ? 'cq' : 'other';
  const at = kept.findIndex((l) => l.call === call);
  if (at >= 0) {
    const out = kept.slice();
    out[at] = { call, kind, freqHz, atS: nowS };
    return out;
  }
  return [...kept, { call, kind, freqHz, atS: nowS }];
}

/** L'ordine in cui si dispongono le etichette: Me, Own, Cq, Altri e, a pari classe, per prima comparsa (la priorita' decide chi resta). */
export function byPriority(labels: JttyLabel[]): JttyLabel[] {
  return labels
    .map((l, i) => ({ l, i }))
    .sort((a, b) => RANK[a.l.kind] - RANK[b.l.kind] || a.i - b.i)
    .map((x) => x.l);
}

/**
 * Due righe senza sovrapposizioni: ogni etichetta (larga `widthHz` attorno al suo centro, piu' `gapHz`) va nella prima riga libera;
 * se non c'e' posto non si mostra. Restituisce la riga (0 o 1) per ogni etichetta, `null` se nascosta.
 */
export function placeLabels(labels: JttyLabel[], widthHz: (l: JttyLabel) => number, gapHz: number): (0 | 1 | null)[] {
  const rows: [number, number][][] = [[], []];
  const free = (r: 0 | 1, lo: number, hi: number): boolean => (rows[r] ?? []).every(([a, b]) => hi <= a || lo >= b);
  return labels.map((l) => {
    const w = widthHz(l);
    const c = labelCentreHz(l.freqHz);
    const lo = c - w / 2 - gapHz / 2;
    const hi = c + w / 2 + gapHz / 2;
    for (const r of [0, 1] as const) {
      if (free(r, lo, hi)) {
        rows[r]?.push([lo, hi]);
        return r;
      }
    }
    return null;
  });
}

/**
 * Chat con prefisso MyCall: all'inizio di ogni giro il testo che non nomina gia' la stazione parte con `MYCALL: `. `armed` dice che il
 * prefisso non e' ancora stato dato in questo giro; il risultato dice il testo da mandare e se il prefisso e' stato usato.
 */
export function chatPrefix(text: string, mine: string, armed: boolean): { text: string; used: boolean } {
  const me = mine.trim().toUpperCase();
  if (!armed || me === '' || text.trim() === '') return { text, used: false };
  // il testo che nomina gia' la stazione (il nominativo come parola intera, ovunque) non riceve il prefisso, ma conta come prefisso dato
  if (text.toUpperCase().split(/[^A-Z0-9/]+/).includes(me)) return { text, used: true };
  return { text: `${me}: ${text}`, used: true };
}
