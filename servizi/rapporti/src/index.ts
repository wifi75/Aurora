/**
 * aurora-rapporti: raccoglie i rapporti degli errori che Aurora manda solo se l'operatore li ha accesi.
 *
 * - POST /v1/report  rapporto breve JSON (livello 2), al massimo 32 KB
 * - POST /v1/bundle  pacchetto zip senza dati personali (livello 1 e scheda Assistenza), al massimo 10 MB
 * - POST /v1/attivo  «sono attiva oggi»: codice casuale dell'installazione, versione, sistema, antivirus, computer (processore, core, memoria) e, facoltativo, il codice della persona
 *   (SHA-256 del nominativo fatto sul PC, salvato solo dopo un HMAC con PERSONA_SEGRETO); una riga al giorno
 * - GET  /v1/messaggi  messaggi del proprietario da mostrare ora (pubblico; ?v=versione&l=lingua); scritti da /admin/messaggi con ADMIN_TOKEN
 * - GET  /v1/vai/<id>?a=<indirizzo>  conta il clic sul pulsante del messaggio <id> (solo il conto per giorno) e rimanda all'indirizzo (solo GitHub di Aurora e il sito)
 * - POST /v1/messaggi/<id>/visto  «cartolina mostrata»: solo il codice anonimo dell'installazione (chiave d'ingresso pubblica)
 * - POST /v1/messaggi/traduci  traduce titolo e testo dall'italiano nelle altre lingue (protetto da ADMIN_TOKEN, Workers AI)
 * - POST /v1/battito  «sono aperta»: ogni circa 40 minuti codice casuale dell'installazione, versione e livello d'uso (0 fermo, 1 riceve, 2 trasmette); vale anche come /v1/attivo
 * - GET  /v1/utilizzo?giorni=30  installazioni aperte e usate per giorno, versione e paese, online nell'ultima ora (protetto da ADMIN_TOKEN, CORS per il portale)
 * - GET  /v1/attivi  installazioni attive per giorno, settimana e versione e il totale di sempre (protetto da ADMIN_TOKEN)
 * - GET  /v1/summary errori piu' frequenti per versione e, in `antivirus`, per antivirus: errori dell'area `antivirus` e installazioni attive (protetto da ADMIN_TOKEN, un segreto di Wrangler)
 * - GET  /v1/bundle/<codice>  scarica un pacchetto dal suo codice breve (protetto da ADMIN_TOKEN)
 *
 * L'indirizzo IP del mittente si usa solo come chiave del limite di richieste: non si registra e non si salva da nessuna parte.
 * Ogni notte un Cron Trigger cancella rapporti, pacchetti e righe dell'indice piu' vecchi di GIORNI_CONSERVAZIONE (90).
 */
import * as messaggi from './messaggi';

interface Env {
  RAPPORTI: R2Bucket;
  INDICE: D1Database;
  LIMITE: RateLimit;
  CHIAVE_INGRESSO: string;
  GIORNI_CONSERVAZIONE: string;
  ADMIN_TOKEN?: string;
  /** Segreto dell'HMAC che trasforma il codice della persona prima di salvarlo (senza segreto il codice si ignora). */
  PERSONA_SEGRETO?: string;
  /** Workers AI: traduce i messaggi dell'autore nelle altre lingue (solo con il segreto). */
  AI: { run(model: string, input: Record<string, unknown>): Promise<unknown> };
}

const MAX_REPORT = 32 * 1024;
const MAX_BUNDLE = 10 * 1024 * 1024;
/** Il nome che si da' a chi non ha mandato l'antivirus (client vecchio o nome non letto). */
const NON_LETTO = '(non letto)';
/** I campi di un rapporto che si tengono; tutto il resto si scarta. */
const CAMPI = ['schema', 'id', 'installazione', 'giorno', 'versione', 'sistema', 'antivirus', 'pc', 'motore', 'radio', 'ptt', 'cat', 'audio_in', 'audio_out', 'area', 'livello', 'origine', 'messaggio', 'conteggio'] as const;

/** L'indirizzo a cui rimandare un clic: https, e solo la pagina di Aurora su GitHub o il sito ufficiale; altrimenti `null`. */
export function destinazioneSicura(valore: string | null): string | null {
  if (!valore || valore.length > 300) return null;
  let u: URL;
  try {
    u = new URL(valore);
  } catch {
    return null;
  }
  if (u.protocol !== 'https:' || u.username !== '' || u.password !== '') return null;
  const github = u.hostname === 'github.com' && (u.pathname === '/wifi75/Aurora' || u.pathname.startsWith('/wifi75/Aurora/'));
  const sito = u.hostname === 'aurora.iu3wjq.com';
  return github || sito ? u.href : null;
}

function risposta(status: number, corpo: unknown): Response {
  return new Response(JSON.stringify(corpo), { status, headers: { 'Content-Type': 'application/json; charset=utf-8', 'Cache-Control': 'no-store' } });
}

function oggi(): string {
  return new Date().toISOString().slice(0, 10);
}

/** Testo corto e pulito da caratteri di controllo. */
function corto(v: unknown, max: number): string {
  return typeof v === 'string' ? v.replace(/[\u0000-\u001f\u007f]/g, ' ').slice(0, max) : '';
}

/** Confronto a tempo costante del segreto dell'amministratore. */
function stessoSegreto(a: string, b: string): boolean {
  if (a.length !== b.length) return false;
  let diff = 0;
  for (let i = 0; i < a.length; i++) diff |= a.charCodeAt(i) ^ b.charCodeAt(i);
  return diff === 0;
}

function amministratore(req: Request, env: Env): boolean {
  const atteso = env.ADMIN_TOKEN ?? '';
  const dato = (req.headers.get('Authorization') ?? '').replace(/^Bearer\s+/i, '');
  return atteso.length >= 16 && stessoSegreto(dato, atteso);
}

/** Legge il corpo senza superare `max` byte (anche se Content-Length manca o mente). */
async function leggiCorpo(req: Request, max: number): Promise<ArrayBuffer | null> {
  const dichiarato = Number(req.headers.get('Content-Length') ?? '0');
  if (dichiarato > max || !req.body) return null;
  const pezzi: Uint8Array[] = [];
  let totale = 0;
  const lettore = req.body.getReader();
  for (;;) {
    const { done, value } = await lettore.read();
    if (done) break;
    totale += value.byteLength;
    if (totale > max) {
      await lettore.cancel();
      return null;
    }
    pezzi.push(value);
  }
  const out = new Uint8Array(totale);
  let at = 0;
  for (const p of pezzi) {
    out.set(p, at);
    at += p.byteLength;
  }
  return out.buffer;
}

async function ingresso(req: Request, env: Env): Promise<Response | null> {
  if (req.headers.get('X-Aurora-Key') !== env.CHIAVE_INGRESSO) return risposta(403, { error: 'chiave' });
  // l'IP solo come chiave del contatore, mai salvato
  const ip = req.headers.get('CF-Connecting-IP') ?? 'sconosciuto';
  const { success } = await env.LIMITE.limit({ key: ip });
  return success ? null : risposta(429, { error: 'troppe richieste' });
}

async function report(req: Request, env: Env): Promise<Response> {
  const corpo = await leggiCorpo(req, MAX_REPORT);
  if (!corpo) return risposta(413, { error: 'troppo grande' });
  let dati: Record<string, unknown>;
  try {
    dati = JSON.parse(new TextDecoder().decode(corpo)) as Record<string, unknown>;
  } catch {
    return risposta(400, { error: 'json' });
  }
  const pulito: Record<string, unknown> = {};
  for (const c of CAMPI) if (c in dati) pulito[c] = typeof dati[c] === 'number' ? dati[c] : corto(dati[c], c === 'messaggio' ? 1000 : 200);
  const giorno = oggi();
  const id = crypto.randomUUID();
  await env.RAPPORTI.put(`report/${giorno}/${id}.json`, JSON.stringify(pulito), { httpMetadata: { contentType: 'application/json' } });
  const versione = corto(dati.versione, 40) || '?';
  const area = corto(dati.area, 40) || 'altro';
  // il messaggio raggruppato: le cifre non contano
  const messaggio = corto(dati.messaggio, 300).replace(/\d+/g, '#');
  const conteggio = Math.max(1, Math.min(1_000_000, Math.floor(Number(dati.conteggio) || 1)));
  const installazione = corto(dati.installazione, 36);
  // l'ultimo esempio intero: il raggruppamento toglie le cifre, qui restano (quanti ms, quante volte, quale frequenza)
  const esempio = corto(dati.messaggio, 600);
  const sistema = corto(dati.sistema, 80);
  // il computer dell'ultimo esempio (processore, core, memoria: dalla 0.11.220), vuoto per i client vecchi
  const pc = corto(dati.pc, 120);
  const ultimo = new Date().toISOString().slice(0, 19) + 'Z';
  // gli errori dell'area `antivirus` (file tolti dall'antivirus) si contano anche per antivirus e installazione (dalla 0.11.276)
  if (area === 'antivirus' && /^[0-9a-f-]{36}$/.test(installazione)) {
    await env.INDICE.prepare(
      `INSERT INTO antivirus_errori (giorno, antivirus, installazione, versione, rapporti, esempio) VALUES (?1, ?2, ?3, ?4, 1, ?5)
       ON CONFLICT (giorno, antivirus, installazione) DO UPDATE SET rapporti = rapporti + 1, versione = ?4, esempio = ?5`,
    )
      .bind(giorno, corto(dati.antivirus, 120) || NON_LETTO, installazione, versione, esempio)
      .run();
  }
  await env.INDICE.prepare(
    `INSERT INTO errori (giorno, versione, area, messaggio, conteggio, rapporti, installazioni, esempio, sistema, ultimo, pc) VALUES (?1, ?2, ?3, ?4, ?5, 1, ?6, ?7, ?8, ?9, ?10)
     ON CONFLICT (giorno, versione, area, messaggio) DO UPDATE SET conteggio = conteggio + ?5, rapporti = rapporti + 1,
       installazioni = CASE WHEN instr(installazioni, ?6) > 0 OR length(installazioni) > 3700 THEN installazioni ELSE installazioni || ',' || ?6 END,
       esempio = ?7, sistema = ?8, ultimo = ?9, pc = ?10`,
  )
    .bind(giorno, versione, area, messaggio, conteggio, installazione, esempio, sistema, ultimo, pc)
    .run();
  return risposta(200, { ok: true });
}

async function bundle(req: Request, env: Env): Promise<Response> {
  const corpo = await leggiCorpo(req, MAX_BUNDLE);
  if (!corpo) return risposta(413, { error: 'troppo grande' });
  // uno zip comincia con «PK»
  const testa = new Uint8Array(corpo, 0, Math.min(2, corpo.byteLength));
  if (testa[0] !== 0x50 || testa[1] !== 0x4b) return risposta(400, { error: 'zip' });
  const giorno = oggi();
  const codice = (req.headers.get('X-Aurora-Codice') ?? '').toUpperCase().replace(/[^0-9A-F]/g, '').slice(0, 8) || crypto.randomUUID().slice(0, 8).toUpperCase();
  const chiave = `bundle/${giorno}/${crypto.randomUUID()}.zip`;
  const versione = corto(req.headers.get('X-Aurora-Versione'), 40) || '?';
  const motivo = corto(req.headers.get('X-Aurora-Motivo'), 20) || 'crash';
  await env.RAPPORTI.put(chiave, corpo, {
    httpMetadata: { contentType: 'application/zip' },
    customMetadata: { codice, versione, motivo, installazione: corto(req.headers.get('X-Aurora-Installazione'), 36) },
  });
  // il riassunto del crash (gia' ripulito da Aurora): si legge dall'indice senza scaricare lo zip
  let riassunto = '';
  try {
    riassunto = decodeURIComponent(req.headers.get('X-Aurora-Riassunto') ?? '').replace(/[\u0000-\u0009\u000b-\u001f\u007f]/g, ' ').slice(0, 2000);
  } catch {
    riassunto = '';
  }
  await env.INDICE.prepare('INSERT OR REPLACE INTO pacchetti (codice, chiave, giorno, versione, motivo, byte, riassunto) VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7)')
    .bind(codice, chiave, giorno, versione, motivo, corpo.byteLength, riassunto)
    .run();
  return risposta(200, { ok: true, code: codice });
}

async function summary(url: URL, env: Env): Promise<Response> {
  const giorni = Math.max(1, Math.min(90, Number(url.searchParams.get('giorni') ?? '7') || 7));
  const dal = new Date(Date.now() - giorni * 86_400_000).toISOString().slice(0, 10);
  const versione = url.searchParams.get('versione');
  const sql = `SELECT versione, area, messaggio, SUM(conteggio) AS conteggio, SUM(rapporti) AS rapporti, MIN(giorno) AS primo, MAX(giorno) AS ultimo, MAX(esempio) AS esempio
    FROM errori WHERE giorno >= ?1 ${versione ? 'AND versione = ?2' : ''}
    GROUP BY versione, area, messaggio ORDER BY versione DESC, conteggio DESC LIMIT 200`;
  const q = env.INDICE.prepare(sql);
  const { results } = await (versione ? q.bind(dal, versione) : q.bind(dal)).all();
  const pacchetti = await env.INDICE.prepare('SELECT codice, giorno, versione, motivo, byte, riassunto FROM pacchetti WHERE giorno >= ?1 ORDER BY giorno DESC LIMIT 100').bind(dal).all();
  return risposta(200, { dal, errori: results, pacchetti: pacchetti.results, antivirus: await riepilogoAntivirus(dal, env) });
}

/** «Avast Free Antivirus, Windows Defender» -> i prodotti, uno per uno (senza doppioni); vuoto o non letto -> NON_LETTO. */
function prodotti(antivirus: string | null): string[] {
  const elenco = (antivirus ?? '').split(',').map((p) => p.trim()).filter((p) => p && p !== NON_LETTO);
  return elenco.length ? [...new Set(elenco)] : [NON_LETTO];
}

/**
 * Per ogni antivirus (un PC con due prodotti conta per entrambi): in quanti PC l'area `antivirus` ha segnalato file tolti, con quanti
 * rapporti, e quante installazioni attive dal giorno `dal` lo hanno. Il confronto dei due numeri dice quale antivirus da' piu' problemi.
 */
async function riepilogoAntivirus(dal: string, env: Env): Promise<unknown> {
  const errori = await env.INDICE.prepare('SELECT antivirus, installazione, rapporti FROM antivirus_errori WHERE giorno >= ?1 LIMIT 5000').bind(dal).all<{ antivirus: string; installazione: string; rapporti: number }>();
  const perErrore = new Map<string, { installazioni: Set<string>; rapporti: number }>();
  for (const r of errori.results) {
    for (const p of prodotti(r.antivirus)) {
      const voce = perErrore.get(p) ?? { installazioni: new Set<string>(), rapporti: 0 };
      voce.installazioni.add(r.installazione);
      voce.rapporti += r.rapporti;
      perErrore.set(p, voce);
    }
  }
  const attive = await env.INDICE.prepare('SELECT antivirus, COUNT(*) AS n FROM installazioni WHERE ultima >= ?1 GROUP BY antivirus').bind(dal).all<{ antivirus: string | null; n: number }>();
  const perAttive = new Map<string, number>();
  for (const r of attive.results) for (const p of prodotti(r.antivirus)) perAttive.set(p, (perAttive.get(p) ?? 0) + r.n);
  const righe = [...new Set([...perErrore.keys(), ...perAttive.keys()])].map((antivirus) => ({
    antivirus,
    errori_installazioni: perErrore.get(antivirus)?.installazioni.size ?? 0,
    errori_rapporti: perErrore.get(antivirus)?.rapporti ?? 0,
    installazioni_attive: perAttive.get(antivirus) ?? 0,
  }));
  righe.sort((a, b) => b.errori_installazioni - a.errori_installazioni || b.installazioni_attive - a.installazioni_attive);
  return righe;
}

async function scaricaPacchetto(codice: string, env: Env): Promise<Response> {
  const riga = await env.INDICE.prepare('SELECT chiave FROM pacchetti WHERE codice = ?1').bind(codice.toUpperCase()).first<{ chiave: string }>();
  if (!riga) return risposta(404, { error: 'codice sconosciuto' });
  const oggetto = await env.RAPPORTI.get(riga.chiave);
  if (!oggetto) return risposta(404, { error: 'pacchetto cancellato' });
  return new Response(oggetto.body, { headers: { 'Content-Type': 'application/zip', 'Content-Disposition': `attachment; filename="aurora-${codice}.zip"` } });
}

/** Cancella cio' che e' piu' vecchio dei giorni di conservazione. */
async function pulizia(env: Env): Promise<void> {
  const giorni = Number(env.GIORNI_CONSERVAZIONE) || 90;
  const limite = new Date(Date.now() - giorni * 86_400_000).toISOString().slice(0, 10);
  for (const prefisso of ['report/', 'bundle/']) {
    let cursor: string | undefined;
    do {
      const elenco = await env.RAPPORTI.list({ prefix: prefisso, cursor, limit: 1000 });
      const vecchi = elenco.objects.map((o) => o.key).filter((k) => (k.split('/')[1] ?? '') < limite);
      if (vecchi.length) await env.RAPPORTI.delete(vecchi);
      cursor = elenco.truncated ? elenco.cursor : undefined;
    } while (cursor);
  }
  // lo storico resta per sempre: prima di togliere le righe di un giorno se ne salvano i conteggi (per versione e sistema, senza identificativi)
  await env.INDICE.batch([
    env.INDICE.prepare('INSERT INTO storico (giorno, versione, sistema, attivi) SELECT giorno, versione, sistema, COUNT(*) FROM attivi WHERE giorno < ?1 GROUP BY giorno, versione, sistema ON CONFLICT (giorno, versione, sistema) DO UPDATE SET attivi = excluded.attivi').bind(limite),
    env.INDICE.prepare('DELETE FROM errori WHERE giorno < ?1').bind(limite),
    env.INDICE.prepare('DELETE FROM pacchetti WHERE giorno < ?1').bind(limite),
    env.INDICE.prepare('DELETE FROM antivirus_errori WHERE giorno < ?1').bind(limite),
    env.INDICE.prepare('DELETE FROM attivi WHERE giorno < ?1').bind(limite),
    // i battiti: i conteggi dei giorni restano nello storico tramite `attivi` (ogni battito vale anche come «attiva oggi»)
    env.INDICE.prepare('DELETE FROM battiti WHERE giorno < ?1').bind(limite),
  ]);
  // l'elenco `installazioni` (totale di sempre) non si cancella mai
}

/**
 * Il codice della persona (SHA-256 del nominativo calcolato sul PC, 64 caratteri esadecimali): prima di salvarlo diventa HMAC-SHA256
 * con `PERSONA_SEGRETO`, troncato a 32 caratteri, cosi' nel database non c'e' nemmeno il codice mandato. Null se manca o non e' valido.
 */
async function persona(v: unknown, segreto: string | undefined): Promise<string | null> {
  if (typeof v !== 'string' || !/^[0-9a-f]{64}$/.test(v) || !segreto) return null;
  const chiave = await crypto.subtle.importKey('raw', new TextEncoder().encode(segreto), { name: 'HMAC', hash: 'SHA-256' }, false, ['sign']);
  const firma = new Uint8Array(await crypto.subtle.sign('HMAC', chiave, new TextEncoder().encode(v)));
  return [...firma].map((b) => b.toString(16).padStart(2, '0')).join('').slice(0, 32);
}

/** Una installazione dice che oggi e' aperta: una sola riga al giorno, la versione e il sistema si aggiornano. */
async function attivo(req: Request, env: Env): Promise<Response> {
  const corpo = await leggiCorpo(req, 2048);
  if (!corpo) return risposta(413, { error: 'troppo grande' });
  let dati: Record<string, unknown>;
  try {
    dati = JSON.parse(new TextDecoder().decode(corpo)) as Record<string, unknown>;
  } catch {
    return risposta(400, { error: 'json' });
  }
  const id = corto(dati.installazione, 36);
  if (!/^[0-9a-f-]{36}$/.test(id)) return risposta(400, { error: 'installazione' });
  // facoltativo (dalla 0.11.214): i client vecchi non lo mandano e restano contati per installazione
  const chi = await persona(dati.persona, env.PERSONA_SEGRETO);
  await env.INDICE.prepare('INSERT INTO attivi (giorno, installazione, versione, sistema, persona) VALUES (?1, ?2, ?3, ?4, ?5) ON CONFLICT (giorno, installazione) DO UPDATE SET versione = excluded.versione, sistema = excluded.sistema, persona = COALESCE(excluded.persona, attivi.persona)')
    .bind(oggi(), id, corto(dati.versione, 20), corto(dati.sistema, 60), chi)
    .run();
  // la nazione la dice Cloudflare (`cf.country`, sigla di due lettere): ne' l'indirizzo IP ne' la citta' si salvano
  const paese = corto((req as Request & { cf?: { country?: string } }).cf?.country, 2).toUpperCase() || 'XX';
  // il computer (dalla 0.11.220): modello del processore, processori logici, memoria in GB. Null per i client vecchi
  const cpu = corto(dati.cpu, 80) || null;
  const numero = (v: unknown, max: number) => (typeof v === 'number' && Number.isInteger(v) && v >= 1 && v <= max ? v : null);
  const core = numero(dati.core, 1024);
  const ram = numero(dati.ram_gb, 65536);
  // l'antivirus (dalla 0.11.276): il nome dei prodotti registrati in Windows; null per i client vecchi o se non si legge (resta quello di prima)
  const antivirus = corto(dati.antivirus, 120) || null;
  await env.INDICE.prepare('INSERT INTO installazioni (installazione, prima, ultima, paese, persona, cpu, core, ram_gb, antivirus) VALUES (?1, ?2, ?2, ?3, ?4, ?5, ?6, ?7, ?8) ON CONFLICT (installazione) DO UPDATE SET ultima = excluded.ultima, paese = excluded.paese, persona = COALESCE(excluded.persona, installazioni.persona), cpu = COALESCE(excluded.cpu, installazioni.cpu), core = COALESCE(excluded.core, installazioni.core), ram_gb = COALESCE(excluded.ram_gb, installazioni.ram_gb), antivirus = COALESCE(excluded.antivirus, installazioni.antivirus)')
    .bind(id, oggi(), paese, chi, cpu, core, ram, antivirus)
    .run();
  return risposta(200, { ok: true });
}

/** Ogni quanto conta al massimo un battito della stessa installazione (i piu' fitti rispondono 200 ma non si contano). */
const BATTITO_MINIMO_MS = 5 * 60_000;
/** Minuti fra due battiti del programma: servono per stimare le ore di apertura. */
const MINUTI_BATTITO = 40;

/** I campi di un battito validati: null se il corpo non va bene. */
export function validaBattito(dati: Record<string, unknown>): { id: string; versione: string; uso: number } | null {
  const id = typeof dati.installazione === 'string' ? dati.installazione : '';
  if (!/^[0-9a-f-]{36}$/.test(id)) return null;
  const versione = typeof dati.versione === 'string' ? dati.versione : '';
  if (!/^[0-9A-Za-z.+-]{1,20}$/.test(versione)) return null;
  const uso = dati.uso;
  if (typeof uso !== 'number' || !Number.isInteger(uso) || uso < 0 || uso > 2) return null;
  return { id, versione, uso };
}

/**
 * Il battito di un'installazione aperta (ogni circa 40 minuti): conta i battiti del giorno, il primo e l'ultimo, il livello d'uso piu' alto.
 * Vale anche come «attiva oggi» (stesse righe di `attivi` e `installazioni` di `attivo`). Nessun IP salvato.
 */
async function battito(req: Request, env: Env): Promise<Response> {
  const corpo = await leggiCorpo(req, 512);
  if (!corpo) return risposta(413, { error: 'troppo grande' });
  let dati: Record<string, unknown>;
  try {
    const letto: unknown = JSON.parse(new TextDecoder().decode(corpo));
    if (typeof letto !== 'object' || letto === null || Array.isArray(letto)) return risposta(400, { error: 'json' });
    dati = letto as Record<string, unknown>;
  } catch {
    return risposta(400, { error: 'json' });
  }
  const b = validaBattito(dati);
  if (!b) return risposta(400, { error: 'battito' });
  const ora = Date.now();
  const giorno = oggi();
  const paese = corto((req as Request & { cf?: { country?: string } }).cf?.country, 2).toUpperCase() || 'XX';
  // un battito troppo vicino al precedente non cambia la riga (la condizione del DO UPDATE lo scarta)
  await env.INDICE.batch([
    env.INDICE.prepare(
      `INSERT INTO battiti (giorno, installazione, versione, paese, battiti, primo_ms, ultimo_ms, uso) VALUES (?1, ?2, ?3, ?4, 1, ?5, ?5, ?6)
       ON CONFLICT (giorno, installazione) DO UPDATE SET battiti = battiti.battiti + 1, ultimo_ms = excluded.ultimo_ms, versione = excluded.versione,
       paese = excluded.paese, uso = MAX(battiti.uso, excluded.uso) WHERE excluded.ultimo_ms - battiti.ultimo_ms >= ?7`,
    ).bind(giorno, b.id, b.versione, paese, ora, b.uso, BATTITO_MINIMO_MS),
    // «attiva oggi» come `attivo`: il sistema e la persona restano quelli mandati da `attivo`
    env.INDICE.prepare("INSERT INTO attivi (giorno, installazione, versione, sistema, persona) VALUES (?1, ?2, ?3, '', NULL) ON CONFLICT (giorno, installazione) DO UPDATE SET versione = excluded.versione")
      .bind(giorno, b.id, b.versione),
    env.INDICE.prepare('INSERT INTO installazioni (installazione, prima, ultima, paese) VALUES (?1, ?2, ?2, ?3) ON CONFLICT (installazione) DO UPDATE SET ultima = excluded.ultima, paese = excluded.paese')
      .bind(b.id, giorno, paese),
  ]);
  return risposta(200, { ok: true });
}

const intero = (v: unknown): number => (typeof v === 'number' && Number.isFinite(v) ? v : Number(v) || 0);
const unDecimale = (v: unknown): number => Math.round(intero(v) * 10) / 10;

/**
 * Cache delle risposte pesanti dell'amministratore, nello stesso D1: una sola riga letta (e una scritta) invece delle centinaia di migliaia di
 * righe che le scansioni di `battiti`, `attivi` e `installazioni` leggono a ogni richiesta (tetto gratuito di D1: 5.000.000 di righe lette al
 * giorno). Se la tabella manca o D1 sbaglia, si calcola come prima senza cache.
 */
async function conCache(env: Env, chiave: string, ttlMs: number, calcola: () => Promise<unknown>): Promise<unknown> {
  const adesso = Date.now();
  try {
    const riga = await env.INDICE.prepare('SELECT scade_ms, corpo FROM cache_risposte WHERE chiave = ?1').bind(chiave).first<{ scade_ms: number; corpo: string }>();
    if (riga && riga.scade_ms > adesso) return JSON.parse(riga.corpo);
  } catch {
    // niente cache: si calcola
  }
  const nuovo = await calcola();
  try {
    await env.INDICE.prepare('INSERT INTO cache_risposte (chiave, scade_ms, corpo) VALUES (?1, ?2, ?3) ON CONFLICT (chiave) DO UPDATE SET scade_ms = excluded.scade_ms, corpo = excluded.corpo')
      .bind(chiave, adesso + ttlMs, JSON.stringify(nuovo))
      .run();
  } catch {
    // la cache non deve impedire la risposta
  }
  return nuovo;
}

/** Per quanto tempo si tengono le risposte di `/v1/utilizzo` e `/v1/attivi`: i dati cambiano piano e il portale li legge raramente. */
const CACHE_UTILIZZO_MS = 20 * 60_000;
const CACHE_ATTIVI_MS = 30 * 60_000;

/** Uso di oggi e dei giorni passati dai battiti: aperte, usate, ore medie, online ora, per versione, paese e installazione (niente IP ne' nominativi). */
async function utilizzo(url: URL, env: Env): Promise<Response> {
  const richiesti = Number.parseInt(url.searchParams.get('giorni') ?? '30', 10);
  const giorniChiesti = Number.isFinite(richiesti) ? Math.min(90, Math.max(1, richiesti)) : 30;
  const corpo = await conCache(env, `utilizzo:${giorniChiesti}:${new Date().toISOString().slice(0, 10)}`, CACHE_UTILIZZO_MS, () => calcolaUtilizzo(url, env));
  return risposta(200, corpo);
}

async function calcolaUtilizzo(url: URL, env: Env): Promise<unknown> {
  const richiesti = Number.parseInt(url.searchParams.get('giorni') ?? '30', 10);
  const giorni = Number.isFinite(richiesti) ? Math.min(90, Math.max(1, richiesti)) : 30;
  const ora = Date.now();
  const giornoDa = (k: number) => new Date(ora - k * 86_400_000).toISOString().slice(0, 10);
  const oggiG = giornoDa(0);
  const dal = giornoDa(giorni - 1);
  const dal30 = giornoDa(29);
  const unOra = ora - 3_600_000;
  const media = `ROUND(AVG(battiti * ${MINUTI_BATTITO}.0 / 60), 1)`;
  const db = env.INDICE;
  const [online, perGiorno, perVersione, perVersioneGiorno, perPaese, inst, perPaeseTotale] = await db.batch([
    db.prepare('SELECT COUNT(DISTINCT installazione) AS n FROM battiti WHERE ultimo_ms >= ?1').bind(unOra),
    db.prepare(`SELECT giorno, COUNT(*) AS aperte, SUM(uso >= 1) AS usate, ${media} AS ore_medie FROM battiti WHERE giorno >= ?1 GROUP BY giorno ORDER BY giorno`).bind(dal),
    db.prepare('SELECT versione, COUNT(*) AS aperte, SUM(uso >= 1) AS usate, SUM(ultimo_ms >= ?2) AS online FROM battiti WHERE giorno = ?1 GROUP BY versione ORDER BY aperte DESC, versione').bind(oggiG, unOra),
    db.prepare('SELECT giorno, versione, COUNT(*) AS aperte, SUM(uso >= 1) AS usate FROM battiti WHERE giorno >= ?1 GROUP BY giorno, versione ORDER BY giorno, aperte DESC').bind(dal),
    db.prepare('SELECT paese, COUNT(*) AS aperte, SUM(uso >= 1) AS usate FROM battiti WHERE giorno = ?1 GROUP BY paese ORDER BY aperte DESC, paese').bind(oggiG),
    db.prepare(
      `SELECT substr(b.installazione, 1, 8) AS codice, b.versione, b.paese,
         COALESCE(i.prima, (SELECT MIN(x.giorno) FROM battiti x WHERE x.installazione = b.installazione)) AS prima,
         b.ultimo_ms AS ultimo_battito_ms, b.uso, b.battiti AS battiti_oggi,
         (SELECT COUNT(DISTINCT y.giorno) FROM battiti y WHERE y.installazione = b.installazione AND y.giorno >= ?2) AS giorni_attivi_30
       FROM battiti b LEFT JOIN installazioni i ON i.installazione = b.installazione WHERE b.giorno = ?1 ORDER BY b.ultimo_ms DESC LIMIT 2000`,
    ).bind(oggiG, dal30),
    // tutte le installazioni, non solo chi ha aperto oggi: i paesi di chi non apre Aurora nei giorni della sincronizzazione del portale
    db.prepare("SELECT COALESCE(paese, 'XX') AS paese, COUNT(*) AS installazioni, MIN(prima) AS prima FROM installazioni GROUP BY COALESCE(paese, 'XX') ORDER BY installazioni DESC, paese"),
  ]);
  type Riga = Record<string, unknown>;
  const righe = (r: D1Result<unknown> | undefined) => (r?.results ?? []) as Riga[];
  const giorniOut = righe(perGiorno).map((r) => ({ giorno: String(r.giorno), aperte: intero(r.aperte), usate: intero(r.usate), ore_medie: unDecimale(r.ore_medie) }));
  const diOggi = giorniOut.find((g) => g.giorno === oggiG);
  return {
    generato: new Date(ora).toISOString(),
    online_ora: intero((righe(online)[0] ?? {}).n),
    oggi: { aperte: diOggi?.aperte ?? 0, usate: diOggi?.usate ?? 0, ore_medie: diOggi?.ore_medie ?? 0 },
    per_giorno: giorniOut,
    per_versione: righe(perVersione).map((r) => ({ versione: String(r.versione), aperte: intero(r.aperte), usate: intero(r.usate), online: intero(r.online) })),
    per_versione_giorno: righe(perVersioneGiorno).map((r) => ({ giorno: String(r.giorno), versione: String(r.versione), aperte: intero(r.aperte), usate: intero(r.usate) })),
    per_paese_totale: righe(perPaeseTotale).map((r) => ({ paese: String(r.paese), installazioni: intero(r.installazioni), prima: String(r.prima ?? '') })),
    per_paese: righe(perPaese).map((r) => ({ paese: String(r.paese), aperte: intero(r.aperte), usate: intero(r.usate) })),
    installazioni: righe(inst).map((r) => ({
      codice: String(r.codice),
      versione: String(r.versione),
      paese: String(r.paese),
      prima: String(r.prima ?? ''),
      ultimo_battito_ms: intero(r.ultimo_battito_ms),
      uso: intero(r.uso),
      battiti_oggi: intero(r.battiti_oggi),
      giorni_attivi_30: intero(r.giorni_attivi_30),
    })),
  };
}

/** Quante installazioni sono attive: oggi, ultimi 7 e 30 giorni, per versione e per giorno. */
async function attivi(env: Env): Promise<Response> {
  return risposta(200, await conCache(env, `attivi:${new Date().toISOString().slice(0, 10)}`, CACHE_ATTIVI_MS, () => calcolaAttivi(env)));
}

async function calcolaAttivi(env: Env): Promise<unknown> {
  const giorni = (n: number) => new Date(Date.now() - n * 86_400_000).toISOString().slice(0, 10);
  // le persone, non i PC: chi ha il nominativo conta una volta sola anche con piu' installazioni
  const conta = async (dal: string) => (await env.INDICE.prepare('SELECT COUNT(DISTINCT COALESCE(persona, installazione)) AS n FROM attivi WHERE giorno >= ?1').bind(dal).first<{ n: number }>())?.n ?? 0;
  const perGiorno = await env.INDICE.prepare('SELECT giorno, COUNT(*) AS n FROM attivi WHERE giorno >= ?1 GROUP BY giorno ORDER BY giorno DESC').bind(giorni(30)).all();
  const perVersione = await env.INDICE.prepare('SELECT versione, COUNT(DISTINCT installazione) AS n FROM attivi WHERE giorno >= ?1 GROUP BY versione ORDER BY n DESC').bind(giorni(7)).all();
  // il totale di sempre: tutte le installazioni viste dall'inizio
  const totale = (await env.INDICE.prepare('SELECT COUNT(DISTINCT COALESCE(persona, installazione)) AS n FROM installazioni').first<{ n: number }>())?.n ?? 0;
  const installazioniTotali = (await env.INDICE.prepare('SELECT COUNT(*) AS n FROM installazioni').first<{ n: number }>())?.n ?? 0;
  // giorni oltre i 90 di `attivi`: dallo storico
  const storico = await env.INDICE.prepare('SELECT giorno, SUM(attivi) AS n FROM storico GROUP BY giorno ORDER BY giorno DESC').all();
  const nuove = await env.INDICE.prepare('SELECT prima AS giorno, COUNT(*) AS n FROM installazioni WHERE prima >= ?1 GROUP BY prima ORDER BY prima DESC').bind(giorni(30)).all();
  const perPaese = await env.INDICE.prepare("SELECT COALESCE(paese, 'XX') AS paese, COUNT(*) AS n FROM installazioni GROUP BY paese ORDER BY n DESC").all();
  return { totale, installazioni: installazioniTotali, per_paese: perPaese.results, storico_per_giorno: storico.results, oggi: await conta(oggi()), settimana: await conta(giorni(6)), mese: await conta(giorni(29)), nuove_per_giorno: nuove.results, per_giorno: perGiorno.results, per_versione: perVersione.results };
}

const CORS_ADMIN: Record<string, string> = {
  'Access-Control-Allow-Origin': '*',
  'Access-Control-Allow-Methods': 'GET, POST, DELETE, OPTIONS',
  'Access-Control-Allow-Headers': 'Authorization, Content-Type',
  'Access-Control-Max-Age': '600',
};

/** Le risposte delle operazioni sui messaggi leggibili anche dalla scheda di Aurora (il segreto resta comunque obbligatorio). */
function conCors(r: Response): Response {
  for (const [k, v] of Object.entries(CORS_ADMIN)) r.headers.set(k, v);
  return r;
}

export default {
  async fetch(req: Request, env: Env): Promise<Response> {
    const url = new URL(req.url);
    try {
      if (req.method === 'POST' && url.pathname === '/v1/attivo') {
        const no = await ingresso(req, env);
        if (no) return no;
        return await attivo(req, env);
      }
      if (req.method === 'POST' && url.pathname === '/v1/battito') {
        const no = await ingresso(req, env);
        if (no) return no;
        return await battito(req, env);
      }
      // il portale Analytics legge da un'altra origine: domanda preventiva del browser
      if (req.method === 'OPTIONS' && url.pathname === '/v1/utilizzo') {
        return new Response(null, { status: 204, headers: CORS_ADMIN });
      }
      if (req.method === 'GET' && url.pathname === '/v1/utilizzo') {
        return conCors(amministratore(req, env) ? await utilizzo(url, env) : risposta(401, { error: 'segreto' }));
      }
      // messaggi del proprietario: pubblici da leggere, solo l'amministratore li scrive e li toglie
      if (req.method === 'GET' && url.pathname === '/v1/messaggi') {
        const ver = (url.searchParams.get('v') ?? '').slice(0, 20);
        // ?l=lingua dell'interfaccia (dalla 1.5.3): i messaggi per lingua arrivano solo a chi la dice
        const lang = (url.searchParams.get('l') ?? '').slice(0, 2).toLowerCase();
        const r = risposta(200, { messaggi: await messaggi.attivi(env.INDICE, ver, /^[a-z]{2}$/.test(lang) ? lang : '') });
        // la finestra di Aurora (pagina locale) li legge direttamente: lettura pubblica, nessun dato personale
        r.headers.set('Access-Control-Allow-Origin', '*');
        r.headers.set('Cache-Control', 'public, max-age=300');
        return r;
      }
      // il pulsante di un messaggio passa di qui: si conta il clic (messaggio e giorno, niente altro: nessun IP, nessun codice) e si rimanda
      // all'indirizzo, che puo' essere solo la pagina di Aurora su GitHub o il sito (niente rimandi aperti verso altri siti)
      const vai = /^\/v1\/vai\/([0-9A-Za-z._-]{1,40})$/.exec(url.pathname);
      if (vai && req.method === 'GET') {
        const dest = destinazioneSicura(url.searchParams.get('a'));
        if (!dest) return risposta(400, { error: 'destinazione' });
        try {
          await env.INDICE.prepare('INSERT INTO messaggi_clic (messaggio, giorno, n) VALUES (?1, ?2, 1) ON CONFLICT (messaggio, giorno) DO UPDATE SET n = n + 1')
            .bind(vai[1], new Date().toISOString().slice(0, 10))
            .run();
        } catch {
          // il conteggio non deve impedire di arrivare alla pagina
        }
        return new Response(null, { status: 302, headers: { Location: dest, 'Cache-Control': 'no-store' } });
      }
      // «ho mostrato la cartolina del messaggio X»: da Aurora (pagina locale, quindi con la domanda preventiva del browser) e dall'agente;
      // solo il codice anonimo dell'installazione, una riga per messaggio, per contare quanti l'hanno visto
      const vistoRotta = /^\/v1\/messaggi\/([0-9a-f]{8})\/visto$/.exec(url.pathname);
      if (vistoRotta && req.method === 'OPTIONS') {
        return new Response(null, { status: 204, headers: { ...CORS_ADMIN, 'Access-Control-Allow-Headers': 'Content-Type, X-Aurora-Key' } });
      }
      if (vistoRotta && req.method === 'POST') {
        const aperto = { 'Access-Control-Allow-Origin': '*' };
        const no = await ingresso(req, env);
        if (no) {
          no.headers.set('Access-Control-Allow-Origin', '*');
          return no;
        }
        const corpo = await leggiCorpo(req, 512);
        let inst = '';
        try {
          inst = String((JSON.parse(new TextDecoder().decode(corpo ?? new Uint8Array())) as { installazione?: unknown }).installazione ?? '');
        } catch {
          // corpo non valido: niente da contare
        }
        const ok = await messaggi.visto(env.INDICE, vistoRotta[1], inst);
        const r = risposta(ok ? 200 : 400, ok ? { ok: true } : { error: 'visto' });
        for (const [k, v] of Object.entries(aperto)) r.headers.set(k, v);
        return r;
      }
      // la pagina web per scrivere i messaggi non c'e' piu': si scrivono solo da Aurora sul PC dell'autore
      // la scheda «Messaggi agli utenti» di Aurora chiama da un'altra origine (la pagina locale): domanda preventiva del browser
      if (req.method === 'OPTIONS' && url.pathname.startsWith('/v1/messaggi')) {
        return new Response(null, { status: 204, headers: CORS_ADMIN });
      }
      // scrivere, togliere ed elencare i messaggi: prima il freno ai tentativi (stesso limite per indirizzo dei rapporti),
      // cosi' nessuno puo' provare il segreto a raffica
      if (url.pathname.startsWith('/v1/messaggi/') || (req.method === 'POST' && url.pathname === '/v1/messaggi')) {
        const ip = req.headers.get('CF-Connecting-IP') ?? 'sconosciuto';
        const { success } = await env.LIMITE.limit({ key: `admin:${ip}` });
        if (!success) return conCors(risposta(429, { error: 'troppe richieste' }));
      }
      if (req.method === 'GET' && url.pathname === '/v1/messaggi/tutti') {
        return conCors(amministratore(req, env) ? risposta(200, { messaggi: await messaggi.tutti(env.INDICE) }) : risposta(401, { error: 'segreto' }));
      }
      if (req.method === 'POST' && url.pathname === '/v1/messaggi') {
        if (!amministratore(req, env)) return conCors(risposta(401, { error: 'segreto' }));
        const corpo = await leggiCorpo(req, 32_000);
        if (!corpo) return conCors(risposta(413, { error: 'troppo grande' }));
        let dati: unknown;
        try {
          dati = JSON.parse(new TextDecoder().decode(corpo));
        } catch {
          return conCors(risposta(400, { error: 'json' }));
        }
        const fatto = await messaggi.crea(env.INDICE, dati);
        return conCors(typeof fatto === 'string' ? risposta(400, { error: fatto }) : risposta(200, { messaggio: fatto }));
      }
      // traduzione automatica dei messaggi (solo l'autore): dall'italiano alle altre cinque lingue, da ricontrollare prima di pubblicare
      if (req.method === 'POST' && url.pathname === '/v1/messaggi/traduci') {
        if (!amministratore(req, env)) return conCors(risposta(401, { error: 'segreto' }));
        const corpo = await leggiCorpo(req, 8_000);
        if (!corpo) return conCors(risposta(413, { error: 'troppo grande' }));
        let dati: { titolo?: unknown; testo?: unknown };
        try {
          dati = JSON.parse(new TextDecoder().decode(corpo)) as typeof dati;
        } catch {
          return conCors(risposta(400, { error: 'json' }));
        }
        return conCors(risposta(200, await messaggi.traduci(env.AI, String(dati.titolo ?? '').slice(0, 120), String(dati.testo ?? '').slice(0, 1200))));
      }
      if (req.method === 'GET' && url.pathname === '/v1/messaggi/registro') {
        return conCors(amministratore(req, env) ? risposta(200, { registro: await messaggi.registro(env.INDICE) }) : risposta(401, { error: 'segreto' }));
      }
      // ritiro rapido: il messaggio smette subito di comparire (resta nell'elenco e nel registro)
      const ritiro = /^\/v1\/messaggi\/([0-9a-f]{8})\/ritira$/.exec(url.pathname);
      if (req.method === 'POST' && ritiro) {
        if (!amministratore(req, env)) return conCors(risposta(401, { error: 'segreto' }));
        return conCors(risposta(200, { ok: await messaggi.ritira(env.INDICE, ritiro[1]) }));
      }
      const togli = /^\/v1\/messaggi\/([0-9a-f]{8})$/.exec(url.pathname);
      if (req.method === 'DELETE' && togli) {
        if (!amministratore(req, env)) return conCors(risposta(401, { error: 'segreto' }));
        await messaggi.togli(env.INDICE, togli[1]);
        return conCors(risposta(200, { ok: true }));
      }
      if (req.method === 'GET' && url.pathname === '/v1/attivi') {
        return amministratore(req, env) ? await attivi(env) : risposta(401, { error: 'segreto' });
      }
      if (req.method === 'POST' && (url.pathname === '/v1/report' || url.pathname === '/v1/bundle')) {
        const no = await ingresso(req, env);
        if (no) return no;
        return url.pathname === '/v1/report' ? await report(req, env) : await bundle(req, env);
      }
      if (req.method === 'GET' && url.pathname === '/v1/summary') {
        return amministratore(req, env) ? await summary(url, env) : risposta(401, { error: 'segreto' });
      }
      const pacchetto = /^\/v1\/bundle\/([0-9A-Fa-f]{8})$/.exec(url.pathname);
      if (req.method === 'GET' && pacchetto) {
        return amministratore(req, env) ? await scaricaPacchetto(pacchetto[1], env) : risposta(401, { error: 'segreto' });
      }
      return risposta(404, { error: 'non trovato' });
    } catch {
      // niente dettagli (e niente IP) nei log
      return risposta(500, { error: 'interno' });
    }
  },

  async scheduled(_event: ScheduledController, env: Env, ctx: ExecutionContext): Promise<void> {
    ctx.waitUntil(pulizia(env));
  },
} satisfies ExportedHandler<Env>;
