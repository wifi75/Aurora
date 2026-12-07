/**
 * Messaggi dell'autore, formato 2 (dalla 1.5.3): il messaggio intero e' un testo JSON (`firmato`) firmato dall'autore con la sua chiave
 * Ed25519 (`firma`, esadecimale). Aurora mostra solo cio' che e' dentro il testo firmato e verificato con la chiave pubblica qui sotto: chi
 * avesse il segreto del servizio non potrebbe comunque far comparire niente. La chiave privata resta sul PC dell'autore, fuori dal repository.
 * Lo stesso controllo lo fanno il servizio (che rifiuta i messaggi non firmati) e l'agente nel tray (`desktop/src-tauri/src/agent.rs`).
 */

/** Chiave pubblica Ed25519 dei messaggi dell'autore (32 byte, esadecimale). */
export const MESSAGES_PUBLIC_KEY = '034fb6f92a41efe0f8e49b12651e0d9b3441e1a77b346583fb7fd0fb35434ca9';

/** I messaggi senza firma creati prima di questo giorno (formato vecchio) si mostrano ancora; dopo, senza firma valida, no. */
export const UNSIGNED_UNTIL = '2026-12-08T00:00:00.000Z';

export const MSG_LANGS = ['it', 'en', 'de', 'fr', 'es', 'pt', 'nl', 'ru'] as const;
export type MsgLang = (typeof MSG_LANGS)[number];
export type MsgTexts = Partial<Record<MsgLang, string>>;

export const MSG_STYLES = [
  '', 'natale', 'anno', 'pasqua', 'aggiorna', 'servizio', 'donazioni', 'contest', 'compleanno', 'novita', 'grazie', 'urgente', 'meteo', 'estate', 'notte', 'minimal',
  'vintage', 'boreale', 'evento', 'sondaggio',
] as const;
export type MsgStyle = (typeof MSG_STYLES)[number];

export type MsgPosition = 'tray' | 'centro';
export type MsgSize = 'piccola' | 'media' | 'grande' | 'libera';

/** Misure delle cartoline (px): preset e limiti sicuri per i valori liberi. */
export const MSG_SIZES: Record<Exclude<MsgSize, 'libera'>, { w: number; h: number }> = {
  piccola: { w: 340, h: 210 },
  media: { w: 390, h: 250 },
  grande: { w: 480, h: 330 },
};
export const MSG_LIMITS = { wMin: 300, wMax: 640, hMin: 180, hMax: 520 } as const;
/** Al massimo 60 giorni fra inizio e scadenza (la scadenza e' obbligatoria). */
export const MSG_MAX_DAYS = 60;

export interface MsgButton {
  testo: MsgTexts;
  link: string;
}

export interface SignedMessage {
  v: 2;
  titolo: MsgTexts;
  testo: MsgTexts;
  dal: string;
  al: string;
  prima_di: string;
  /** Solo a chi usa Aurora in queste lingue (vuoto: a tutti). */
  lingue: MsgLang[];
  /** A tutti tranne chi usa queste lingue («il resto»). */
  escludi: MsgLang[];
  stile: MsgStyle;
  festa: boolean;
  posizione: MsgPosition;
  misura: MsgSize;
  larghezza: number;
  altezza: number;
  /** Un'emoji (al massimo 4 caratteri) o un'immagine https dal sito di Aurora o da GitHub. */
  icona: string;
  /** Da 0 a 3 pulsanti con collegamento; il primo e' quello principale. */
  pulsanti: MsgButton[];
  /** «Non mostrare piu'»: chi lo preme non vede piu' i messaggi della stessa serie. */
  serie: string;
}

const HTTPS_LINK = /^https:\/\/[^\s"'<>]{3,300}$/;
const IMAGE_HOSTS = ['aurora.iu3wjq.com', 'raw.githubusercontent.com', 'github.com', 'user-images.githubusercontent.com'];

function clean(s: unknown, max: number): string {
  return typeof s === 'string' ? s.replace(/[\u0000-\u0008\u000b-\u001f\u007f]/g, ' ').trim().slice(0, max) : '';
}

function texts(v: unknown, max: number): MsgTexts {
  const out: MsgTexts = {};
  if (typeof v !== 'object' || v === null) return out;
  for (const l of MSG_LANGS) {
    const t = clean((v as Record<string, unknown>)[l], max);
    if (t) out[l] = t;
  }
  return out;
}

function langs(v: unknown): MsgLang[] {
  return Array.isArray(v) ? MSG_LANGS.filter((l) => v.includes(l)) : [];
}

function iso(v: unknown): string | null {
  if (typeof v !== 'string' || v === '') return null;
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? null : d.toISOString();
}

export function clampSize(w: number, h: number): { w: number; h: number } {
  const n = (x: number, lo: number, hi: number) => (Number.isFinite(x) ? Math.min(hi, Math.max(lo, Math.round(x))) : lo);
  return { w: n(w, MSG_LIMITS.wMin, MSG_LIMITS.wMax), h: n(h, MSG_LIMITS.hMin, MSG_LIMITS.hMax) };
}

/** La misura vera di una cartolina: preset, oppure i valori liberi entro i limiti. */
export function cardSize(m: Pick<SignedMessage, 'misura' | 'larghezza' | 'altezza'>): { w: number; h: number } {
  return m.misura === 'libera' ? clampSize(m.larghezza, m.altezza) : MSG_SIZES[m.misura];
}

export function validIcon(v: string): boolean {
  if (v === '') return true;
  if ([...v].length <= 4 && !/[<>"'\s]/.test(v) && !/^https?:/i.test(v)) return true;
  try {
    const u = new URL(v);
    return u.protocol === 'https:' && IMAGE_HOSTS.includes(u.host);
  } catch {
    return false;
  }
}

/**
 * Legge e controlla un messaggio firmato (stesse regole del servizio). Restituisce il messaggio o il motivo in chiaro se non e' valido.
 */
export function parseSigned(text: string): SignedMessage | string {
  let c: Record<string, unknown>;
  try {
    const v: unknown = JSON.parse(text);
    if (typeof v !== 'object' || v === null || Array.isArray(v)) return 'non e’ un oggetto';
    c = v as Record<string, unknown>;
  } catch {
    return 'JSON non valido';
  }
  if (c.v !== 2) return 'versione del formato sconosciuta';
  const titolo = texts(c.titolo, 120);
  const testo = texts(c.testo, 1200);
  if (!titolo.it && !titolo.en) return 'serve il titolo in italiano o in inglese';
  if (!testo.it && !testo.en) return 'serve il testo in italiano o in inglese';
  const dal = iso(c.dal);
  const al = iso(c.al);
  if (!dal) return 'data di inizio mancante';
  if (!al) return 'la scadenza e’ obbligatoria';
  if (al <= dal) return 'la scadenza deve venire dopo l’inizio';
  if (Date.parse(al) - Date.parse(dal) > MSG_MAX_DAYS * 86_400_000) return `al massimo ${MSG_MAX_DAYS} giorni fra inizio e scadenza`;
  const prima = typeof c.prima_di === 'string' && /^\d+(\.\d+){0,3}$/.test(c.prima_di) ? c.prima_di : '';
  const stile = (MSG_STYLES as readonly string[]).includes(String(c.stile ?? '')) ? (String(c.stile ?? '') as MsgStyle) : '';
  const posizione: MsgPosition = c.posizione === 'centro' ? 'centro' : 'tray';
  const misura: MsgSize = c.misura === 'piccola' || c.misura === 'grande' || c.misura === 'libera' ? c.misura : 'media';
  const size = clampSize(Number(c.larghezza ?? MSG_SIZES.media.w), Number(c.altezza ?? MSG_SIZES.media.h));
  const icona = clean(c.icona, 300);
  if (!validIcon(icona)) return 'icona non valida (emoji o immagine https dal sito di Aurora o da GitHub)';
  const raw = Array.isArray(c.pulsanti) ? c.pulsanti : [];
  if (raw.length > 3) return 'al massimo 3 pulsanti';
  const pulsanti: MsgButton[] = [];
  for (const p of raw) {
    const b = (p ?? {}) as Record<string, unknown>;
    const link = clean(b.link, 300);
    const t = texts(b.testo, 40);
    if (!HTTPS_LINK.test(link)) return 'ogni pulsante vuole un collegamento https';
    if (!t.it && !t.en) return 'ogni pulsante vuole il testo in italiano o in inglese';
    pulsanti.push({ testo: t, link });
  }
  const lingue = langs(c.lingue);
  const escludi = langs(c.escludi);
  if (lingue.length > 0 && escludi.length > 0) return 'scegli «solo queste lingue» oppure «tutte tranne», non tutti e due';
  const serie = typeof c.serie === 'string' && /^[a-z0-9-]{0,40}$/.test(c.serie) ? c.serie : '';
  return { v: 2, titolo, testo, dal, al, prima_di: prima, lingue, escludi, stile, festa: c.festa === true, posizione, misura, larghezza: size.w, altezza: size.h, icona, pulsanti, serie };
}

/** Il messaggio va a chi usa Aurora in questa lingua? */
export function forLang(m: Pick<SignedMessage, 'lingue' | 'escludi'>, lang: string): boolean {
  const l = lang.slice(0, 2) as MsgLang;
  if (m.lingue.length > 0) return m.lingue.includes(l);
  if (m.escludi.length > 0) return !m.escludi.includes(l);
  return true;
}

/** Il testo nella lingua di chi legge; altrimenti inglese, poi italiano. */
export function inLang(t: MsgTexts, lang: string): string {
  const key = lang.slice(0, 2) as MsgLang;
  return t[key] ?? t.en ?? t.it ?? '';
}

function hexBytes(hex: string): Uint8Array | null {
  if (!/^(?:[0-9a-f]{2})+$/i.test(hex)) return null;
  const out = new Uint8Array(hex.length / 2);
  for (let i = 0; i < out.length; i++) out[i] = Number.parseInt(hex.slice(i * 2, i * 2 + 2), 16);
  return out;
}

export function bytesHex(b: ArrayBuffer | Uint8Array): string {
  return [...new Uint8Array(b)].map((x) => x.toString(16).padStart(2, '0')).join('');
}

/** La firma Ed25519 del testo e' dell'autore? (WebCrypto; senza Ed25519 nel motore web: no.) */
export async function verifySigned(text: string, signatureHex: string, publicKeyHex = MESSAGES_PUBLIC_KEY): Promise<boolean> {
  const sig = hexBytes(signatureHex);
  const pk = hexBytes(publicKeyHex);
  if (!sig || sig.length !== 64 || !pk || pk.length !== 32) return false;
  try {
    const key = await crypto.subtle.importKey('raw', pk as BufferSource, { name: 'Ed25519' }, false, ['verify']);
    return await crypto.subtle.verify({ name: 'Ed25519' }, key, sig as BufferSource, new TextEncoder().encode(text));
  } catch {
    return false;
  }
}

/** Dal file della chiave privata (PEM PKCS#8, solo sul PC dell'autore): la chiave per firmare, tenuta solo in memoria. */
export async function importSigningKey(pem: string): Promise<CryptoKey> {
  const b64 = pem.replace(/-----[^-]+-----/g, '').replace(/\s+/g, '');
  const der = Uint8Array.from(atob(b64), (ch) => ch.charCodeAt(0));
  return crypto.subtle.importKey('pkcs8', der, { name: 'Ed25519' }, false, ['sign']);
}

export async function signText(key: CryptoKey, text: string): Promise<string> {
  return bytesHex(await crypto.subtle.sign({ name: 'Ed25519' }, key, new TextEncoder().encode(text)));
}

/** Il testo da firmare: sempre lo stesso ordine dei campi (quello di `parseSigned`). */
export function canonical(m: SignedMessage): string {
  const { v, titolo, testo, dal, al, prima_di, lingue, escludi, stile, festa, posizione, misura, larghezza, altezza, icona, pulsanti, serie } = m;
  return JSON.stringify({ v, titolo, testo, dal, al, prima_di, lingue, escludi, stile, festa, posizione, misura, larghezza, altezza, icona, pulsanti, serie });
}
