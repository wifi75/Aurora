import { useEffect, useRef } from 'react';
import { useLang, useT } from '../i18n';
import { browserStorage } from '../lib/theme';
import { showAgentPopup, type AgentNotice } from './AgentPopup';
import { cardSize, forLang, inLang as inLang8, MESSAGES_PUBLIC_KEY, parseSigned, UNSIGNED_UNTIL, verifySigned } from '../lib/ownerMessage';
import { getReports } from '../api/client';

/** Il servizio dei messaggi del proprietario (lo stesso dei rapporti degli errori). */
const URL_MESSAGGI = 'https://aurora-rapporti.tizianocassone.workers.dev/v1/messaggi';
/** Gli stessi messaggi dal sito di Aurora, provato per primo: raggiungibile anche dove workers.dev e' bloccato (Cina). */
const URL_MESSAGGI_SITO = 'https://aurora.iu3wjq.com/rapporti/v1/messaggi';
/** Il sito di Aurora e poi il Worker: vale la prima risposta buona. */
async function conRiserva(percorso: string, init?: RequestInit): Promise<Response> {
  try {
    const r = await fetch(`${URL_MESSAGGI_SITO}${percorso}`, init);
    if (r.ok) return r;
  } catch {
    // il sito non risponde: si passa al Worker
  }
  return fetch(`${URL_MESSAGGI}${percorso}`, init);
}
const SEEN_KEY = 'aurora-messaggi-visti';

/**
 * Dice al servizio «ho mostrato il messaggio X» con il codice anonimo dell'installazione, per contare quante l'hanno visto.
 * Solo se in Impostazioni → Assistenza il conteggio delle installazioni attive e' acceso (lo stesso codice e lo stesso interruttore).
 */
function reportSeen(id: string): void {
  void getReports()
    .then((r) => {
      if (r.count_active === false || !r.configured || !/^[0-9a-f-]{36}$/.test(r.install_id)) return;
      return conRiserva(`/${id}/visto`, {
        method: 'POST',
        headers: { 'Content-Type': 'application/json', 'X-Aurora-Key': 'aurora-rapporti-v1' },
        body: JSON.stringify({ installazione: r.install_id }),
      });
    })
    .catch(() => undefined);
}
const EVERY_MS = 60 * 60_000;

declare const __AURORA_UI_VERSION__: string;

type Testi = Partial<Record<'it' | 'en' | 'de' | 'fr' | 'es' | 'pt', string>>;
export interface Messaggio {
  id: string;
  titolo: Testi;
  testo: Testi;
  link: string;
  tema: 'normale' | 'festa';
  /** Tema grafico (natale, anno, pasqua, aggiorna, servizio); assente nei messaggi vecchi. */
  stile?: string;
  creato?: string;
  /** Formato 2 (dalla 1.5.3): il messaggio intero firmato dall'autore e la firma Ed25519. */
  firmato?: string;
  firma?: string;
}

const NEVER_KEY = 'aurora-messaggi-serie-nascoste';

function hiddenSeries(): string[] {
  try {
    const v: unknown = JSON.parse(browserStorage()?.getItem(NEVER_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

function hideSeries(serie: string): void {
  try {
    browserStorage()?.setItem(NEVER_KEY, JSON.stringify([...new Set([...hiddenSeries(), serie])].slice(-100)));
  } catch {
    // senza archivio la serie potra' tornare
  }
}

type Tr = (key: 'agent.msg.open' | 'upd.poster.ok' | 'agent.msg.never') => string;

/**
 * La cartolina di un messaggio, oppure null se non va mostrata: formato 2 solo con la firma dell'autore verificata (e solo per la lingua
 * di chi legge, senza la serie nascosta); formato vecchio senza firma solo se creato prima del 2026-12-08.
 */
export async function noticeFor(m: Messaggio, lang: string, t: Tr, publicKey = MESSAGES_PUBLIC_KEY): Promise<AgentNotice | null> {
  if (m.firmato || m.firma) {
    if (!m.firmato || !m.firma || !(await verifySigned(m.firmato, m.firma, publicKey))) return null;
    const s = parseSigned(m.firmato);
    if (typeof s === 'string' || !forLang(s, lang)) return null;
    if (s.serie && hiddenSeries().includes(s.serie)) return null;
    const buttons = s.pulsanti.map((b) => ({ label: inLang8(b.testo, lang), link: b.link }));
    return {
      kind: s.festa ? '✦ IU3WJQ' : 'IU3WJQ',
      title: inLang8(s.titolo, lang),
      text: inLang8(s.testo, lang),
      primary: t('upd.poster.ok'),
      secondary: buttons.length > 0 ? t('upd.poster.ok') : '',
      buttons,
      festive: s.festa,
      theme: s.stile || undefined,
      icon: s.icona || undefined,
      position: s.posizione,
      size: cardSize(s),
      never: s.serie ? { label: t('agent.msg.never'), onClick: () => hideSeries(s.serie) } : undefined,
    };
  }
  if (!m.creato || m.creato >= UNSIGNED_UNTIL) return null;
  return {
    kind: m.tema === 'festa' ? '✦ IU3WJQ' : 'IU3WJQ',
    title: inLang(m.titolo, lang),
    text: inLang(m.testo, lang),
    primary: m.link ? t('agent.msg.open') : t('upd.poster.ok'),
    secondary: m.link ? t('upd.poster.ok') : '',
    link: m.link || undefined,
    festive: m.tema === 'festa',
    theme: /^(natale|anno|pasqua|aggiorna|servizio)$/.test(m.stile ?? '') ? m.stile : undefined,
  };
}

function seen(): string[] {
  try {
    const v: unknown = JSON.parse(browserStorage()?.getItem(SEEN_KEY) ?? '[]');
    return Array.isArray(v) ? v.filter((x): x is string => typeof x === 'string') : [];
  } catch {
    return [];
  }
}

function markSeen(id: string): void {
  try {
    browserStorage()?.setItem(SEEN_KEY, JSON.stringify([...seen(), id].slice(-200)));
  } catch {
    // senza archivio il messaggio potrebbe tornare al prossimo avvio
  }
}

/** Il testo nella lingua di chi legge; altrimenti inglese, poi italiano. */
function inLang(t: Testi, lang: string): string {
  const key = lang.slice(0, 2) as keyof Testi;
  return t[key] ?? t.en ?? t.it ?? '';
}

/**
 * I messaggi scritti dal proprietario (auguri, avvisi): si leggono all'avvio e poi ogni ora e ognuno compare una volta sola, come
 * cartolina con il suono. Sempre accesi (scelta del proprietario). Solo nella finestra principale del PC.
 */
export function OwnerMessages() {
  const lang = useLang((s) => s.lang);
  const t = useT();
  // lingua e testi letti al momento: il controllo parte una volta sola, non a ogni cambio
  const now = useRef({ lang, t });
  now.current = { lang, t };
  useEffect(() => {
    let stop = false;
    const version = typeof __AURORA_UI_VERSION__ === 'string' ? __AURORA_UI_VERSION__ : '';
    const check = async () => {
      try {
        const r = await conRiserva(`?v=${encodeURIComponent(version)}&l=${encodeURIComponent(now.current.lang.slice(0, 2))}`, { cache: 'no-store' });
        if (!r.ok) return;
        const { messaggi } = (await r.json()) as { messaggi?: Messaggio[] };
        const done = new Set(seen());
        // uno alla volta: il piu' recente non ancora visto e che va mostrato (firma, lingua, serie)
        const { lang, t } = now.current;
        for (const m of messaggi ?? []) {
          if (done.has(m.id) || stop) continue;
          const notice = await noticeFor(m, lang, t);
          if (!notice || stop) continue;
          markSeen(m.id);
          showAgentPopup(notice, 20);
          reportSeen(m.id);
          return;
        }
      } catch {
        // senza internet si riprova al giro dopo
      }
    };
    void check();
    const timer = window.setInterval(() => void check(), EVERY_MS);
    return () => {
      stop = true;
      window.clearInterval(timer);
    };
  }, []);
  return null;
}
