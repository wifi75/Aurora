/**
 * Messaggi dell'autore, formato 2 (Aurora 1.5.3): controlli del servizio sul testo firmato. Le stesse regole sono in Aurora
 * (`app/src/lib/ownerMessage.ts`), che comunque verifica di nuovo la firma prima di mostrare qualcosa.
 */

/** Chiave pubblica Ed25519 dei messaggi dell'autore (la privata resta sul suo PC). Uguale a MESSAGES_PUBLIC_KEY di Aurora. */
export const CHIAVE_PUBBLICA = '034fb6f92a41efe0f8e49b12651e0d9b3441e1a77b346583fb7fd0fb35434ca9';
export const LINGUE8 = ['it', 'en', 'de', 'fr', 'es', 'pt', 'nl', 'ru'] as const;
export const GIORNI_MAX = 60;

export interface Firmato {
  titolo: Record<string, string>;
  testo: Record<string, string>;
  dal: string;
  al: string;
  prima_di: string;
  lingue: string[];
  escludi: string[];
  stile: string;
  festa: boolean;
  link: string;
}

function byte(hex: string): Uint8Array | null {
  if (!/^(?:[0-9a-f]{2})+$/i.test(hex)) return null;
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

export async function firmaValida(testo: string, firma: string, chiave = CHIAVE_PUBBLICA): Promise<boolean> {
  const s = byte(firma);
  const k = byte(chiave);
  if (!s || s.length !== 64 || !k || k.length !== 32) return false;
  try {
    const key = await crypto.subtle.importKey('raw', k as BufferSource, { name: 'Ed25519' }, false, ['verify']);
    return await crypto.subtle.verify({ name: 'Ed25519' }, key, s as BufferSource, new TextEncoder().encode(testo));
  } catch {
    return false;
  }
}

function iso(v: unknown): string | null {
  if (typeof v !== 'string' || v === '') return null;
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

function testi(v: unknown): Record<string, string> {
  const out: Record<string, string> = {};
  if (typeof v !== 'object' || v === null) return out;
  for (const l of LINGUE8) {
    const t = (v as Record<string, unknown>)[l];
    if (typeof t === 'string' && t.trim() !== '') out[l] = t.trim().slice(0, 1200);
  }
  return out;
}

function lingue(v: unknown): string[] {
  return Array.isArray(v) ? LINGUE8.filter((l) => v.includes(l)) : [];
}

/** Legge il testo firmato e ne ricava i campi che il servizio usa (date, destinatari, colonne per le versioni vecchie). */
export function leggiFirmato(testo: string): Firmato | string {
  if (testo.length > 24_000) return 'troppo lungo';
  let c: Record<string, unknown>;
  try {
    const v: unknown = JSON.parse(testo);
    if (typeof v !== 'object' || v === null || Array.isArray(v)) return 'non valido';
    c = v as Record<string, unknown>;
  } catch {
    return 'json';
  }
  if (c.v !== 2) return 'formato';
  const titolo = testi(c.titolo);
  const corpo = testi(c.testo);
  if (!titolo.it && !titolo.en) return 'serve il titolo in italiano o in inglese';
  if (!corpo.it && !corpo.en) return 'serve il testo in italiano o in inglese';
  const dal = iso(c.dal);
  const al = iso(c.al);
  if (!dal || !al) return 'servono inizio e scadenza';
  if (al <= dal) return 'la scadenza deve venire dopo l’inizio';
  if (Date.parse(al) - Date.parse(dal) > GIORNI_MAX * 86_400_000) return `al massimo ${GIORNI_MAX} giorni`;
  const li = lingue(c.lingue);
  const es = lingue(c.escludi);
  if (li.length > 0 && es.length > 0) return 'lingue e lingue escluse insieme';
  const p = Array.isArray(c.pulsanti) ? (c.pulsanti as { link?: unknown }[]) : [];
  if (p.length > 3) return 'al massimo 3 pulsanti';
  for (const b of p) if (typeof b?.link !== 'string' || !/^https:\/\/[^\s"'<>]{3,300}$/.test(b.link)) return 'pulsante senza https';
  const link = typeof p[0]?.link === 'string' ? p[0].link : '';
  const prima = typeof c.prima_di === 'string' && /^\d+(\.\d+){0,3}$/.test(c.prima_di) ? c.prima_di : '';
  return { titolo, testo: corpo, dal, al, prima_di: prima, lingue: li, escludi: es, stile: typeof c.stile === 'string' ? c.stile.slice(0, 20) : '', festa: c.festa === true, link };
}

/** Il messaggio va a chi chiede in questa lingua? Senza lingua (versioni prima della 1.5.3) solo i messaggi per tutti. */
export function perLingua(lingueSi: string[], lingueNo: string[], lang: string): boolean {
  if (lingueSi.length === 0 && lingueNo.length === 0) return true;
  if (lang === '') return false;
  if (lingueSi.length > 0) return lingueSi.includes(lang);
  return !lingueNo.includes(lang);
}
