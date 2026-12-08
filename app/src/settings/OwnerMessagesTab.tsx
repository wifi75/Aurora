import { useCallback, useEffect, useMemo, useState } from 'react';
import { createPortal } from 'react-dom';
import { askConfirm } from '../components/ConfirmHost';
import { AgentCard, showAgentPopup, type AgentNotice } from '../components/AgentPopup';
import {
  canonical, cardSize, importSigningKey, inLang, MESSAGES_PUBLIC_KEY, MSG_LANGS, MSG_LIMITS, MSG_MAX_DAYS, MSG_SIZES, MSG_STYLES, parseSigned, signText, validIcon, verifySigned,
  type MsgLang, type MsgPosition, type MsgSize, type MsgStyle, type MsgTexts, type SignedMessage,
} from '../lib/ownerMessage';
import { useT } from '../i18n';
import { useLang } from '../i18n/lang';
import { Help } from './common';
import { Group, Notes, Page } from './layout';

/** Il servizio dei messaggi (lo stesso che li manda ad Aurora e all'agente). */
const BASE = 'https://aurora-rapporti.tizianocassone.workers.dev/v1/messaggi';
/** Il segreto resta solo su questo PC: chiave senza il prefisso «aurora-», quindi non va nel file delle impostazioni ne' al telefono. */
const TOKEN_KEY = 'auroraOwnerToken';

/** Lingue dei modelli pronti (olandese e russo si scrivono a mano o restano in inglese). */
type Lang = 'it' | 'en' | 'de' | 'fr' | 'es' | 'pt';

interface Msg {
  id: string;
  titolo: MsgTexts;
  testo: MsgTexts;
  dal: string;
  al: string;
  prima_di: string;
  link: string;
  tema: 'normale' | 'festa';
  stile?: string;
  /** Formato 2 (dalla 1.5.3): testo firmato; data del ritiro rapido (vuota se attivo). */
  firmato?: string;
  ritirato?: string;
  /** Installazioni che hanno mostrato la cartolina (dalla 0.11.182) e installazioni attive che potevano riceverlo. */
  visti?: number;
  raggiungibili?: number;
}

/** Modelli pronti, gia' scritti in tutte le lingue: riempiono il modulo (si possono poi cambiare). Date: da oggi per qualche giorno. */
type L6 = Record<Lang, string>;
/** Temi grafici della cartolina (lo stesso nome del modello). */
type Theme = MsgStyle;

const TEMPLATES: readonly { id: Theme; days: number; festive: boolean; title: L6; text: L6; before?: 'current' }[] = [
  {
    id: 'natale', days: 3, festive: true,
    title: { it: 'Buon Natale!', en: 'Merry Christmas!', de: 'Frohe Weihnachten!', fr: 'Joyeux Noël !', es: '¡Feliz Navidad!', pt: 'Feliz Natal!' },
    text: {
      it: 'Auguri di buon Natale a te e alla tua famiglia, e buoni DX!',
      en: 'Merry Christmas to you and your family, and good DX!',
      de: 'Frohe Weihnachten dir und deiner Familie, und gute DX!',
      fr: 'Joyeux Noël à toi et à ta famille, et bons DX !',
      es: '¡Feliz Navidad a ti y a tu familia, y buenos DX!',
      pt: 'Feliz Natal para ti e para a tua família, e bons DX!',
    },
  },
  {
    id: 'anno', days: 2, festive: true,
    title: { it: 'Buon anno!', en: 'Happy New Year!', de: 'Frohes neues Jahr!', fr: 'Bonne année !', es: '¡Feliz año nuevo!', pt: 'Feliz ano novo!' },
    text: {
      it: 'Felice anno nuovo: che sia pieno di paesi nuovi e di bande aperte!',
      en: 'Happy New Year: may it be full of new countries and open bands!',
      de: 'Frohes neues Jahr: möge es voller neuer Länder und offener Bänder sein!',
      fr: 'Bonne année : qu\'elle soit pleine de nouveaux pays et de bandes ouvertes !',
      es: '¡Feliz año nuevo: que esté lleno de países nuevos y bandas abiertas!',
      pt: 'Feliz ano novo: que seja cheio de países novos e bandas abertas!',
    },
  },
  {
    id: 'pasqua', days: 2, festive: true,
    title: { it: 'Buona Pasqua!', en: 'Happy Easter!', de: 'Frohe Ostern!', fr: 'Joyeuses Pâques !', es: '¡Feliz Pascua!', pt: 'Feliz Páscoa!' },
    text: {
      it: 'Auguri di buona Pasqua e buoni collegamenti!',
      en: 'Happy Easter and good contacts!',
      de: 'Frohe Ostern und gute Verbindungen!',
      fr: 'Joyeuses Pâques et bons contacts !',
      es: '¡Feliz Pascua y buenos contactos!',
      pt: 'Feliz Páscoa e bons contactos!',
    },
  },
  {
    id: 'aggiorna', days: 7, festive: false, before: 'current',
    title: { it: 'Aggiorna Aurora', en: 'Update Aurora', de: 'Aurora aktualisieren', fr: 'Mets Aurora à jour', es: 'Actualiza Aurora', pt: 'Atualiza a Aurora' },
    text: {
      it: 'La tua versione ha un problema corretto nella nuova: aggiorna da Impostazioni → Aggiornamenti.',
      en: 'Your version has a problem fixed in the new one: update from Settings → Updates.',
      de: 'Deine Version hat ein Problem, das in der neuen behoben ist: aktualisiere über Einstellungen → Updates.',
      fr: 'Ta version a un problème corrigé dans la nouvelle : mets à jour depuis Réglages → Mises à jour.',
      es: 'Tu versión tiene un problema corregido en la nueva: actualiza desde Ajustes → Actualizaciones.',
      pt: 'A tua versão tem um problema corrigido na nova: atualiza em Definições → Atualizações.',
    },
  },
  {
    id: 'servizio', days: 1, festive: false,
    title: { it: 'Avviso di servizio', en: 'Service notice', de: 'Servicehinweis', fr: 'Avis de service', es: 'Aviso de servicio', pt: 'Aviso de serviço' },
    text: {
      it: 'Oggi alcuni servizi online di Aurora potrebbero non rispondere per qualche ora.',
      en: 'Today some of Aurora\'s online services may not respond for a few hours.',
      de: 'Heute könnten einige Online-Dienste von Aurora für ein paar Stunden nicht antworten.',
      fr: 'Aujourd\'hui certains services en ligne d\'Aurora pourraient ne pas répondre pendant quelques heures.',
      es: 'Hoy algunos servicios en línea de Aurora podrían no responder durante unas horas.',
      pt: 'Hoje alguns serviços online da Aurora podem não responder durante algumas horas.',
    },
  },
];


declare const __AURORA_UI_VERSION__: string;

function readToken(): string {
  try {
    return localStorage.getItem(TOKEN_KEY) ?? '';
  } catch {
    return '';
  }
}

/** `datetime-local` vuole l'ora del PC senza fuso. */
function localInput(d: Date): string {
  return new Date(d.getTime() - d.getTimezoneOffset() * 60_000).toISOString().slice(0, 16);
}

function isoOf(v: string): string {
  const d = new Date(v);
  return Number.isNaN(d.getTime()) ? '' : d.toISOString();
}

function clean(t: MsgTexts): MsgTexts {
  const out: MsgTexts = {};
  for (const l of MSG_LANGS) {
    const v = (t[l] ?? '').trim();
    if (v) out[l] = v;
  }
  return out;
}

type LangMode = 'all' | 'only' | 'except';
interface Btn {
  testo: MsgTexts;
  link: string;
}
interface LogRow {
  quando: string;
  azione: string;
  messaggio: string;
  dettaglio: string;
}

/** Cartolina come la vedranno gli utenti in questa lingua (stessa conversione di Aurora e dell'agente). */
function noticeOf(m: SignedMessage, lang: string, t: ReturnType<typeof useT>): AgentNotice {
  const buttons = m.pulsanti.map((b) => ({ label: inLang(b.testo, lang), link: b.link }));
  return {
    kind: m.festa ? '✦ IU3WJQ' : 'IU3WJQ',
    title: inLang(m.titolo, lang),
    text: inLang(m.testo, lang),
    primary: t('upd.poster.ok'),
    secondary: buttons.length > 0 ? t('upd.poster.ok') : '',
    buttons,
    festive: m.festa,
    theme: m.stile || undefined,
    icon: m.icona || undefined,
    position: m.posizione,
    size: cardSize(m),
    never: m.serie ? { label: t('agent.msg.never'), onClick: () => undefined } : undefined,
  };
}

/**
 * «Messaggi agli utenti» (solo per l'autore): dalla 1.5.3 ogni messaggio e' firmato con la chiave privata dell'autore (file .pem, tenuto
 * solo in memoria); il servizio e Aurora controllano la firma. Le operazioni chiedono anche il segreto dell'amministratore, che resta su questo PC.
 */
/** La cartolina ingrandita sopra la pagina: un clic fuori, sulla cartolina o Esc la chiudono. */
function BigPreview({ children, onClose, hint }: { children: React.ReactNode; onClose: () => void; hint: string }) {
  useEffect(() => {
    const k = (e: KeyboardEvent) => e.key === 'Escape' && onClose();
    window.addEventListener('keydown', k);
    return () => window.removeEventListener('keydown', k);
  }, [onClose]);
  return createPortal(
    <div className="own-big" role="dialog" aria-modal="true" onClick={onClose}>
      <div className="own-big-card">{children}</div>
      <p className="own-big-hint">{hint}</p>
    </div>,
    document.body,
  );
}

export function OwnerMessagesTab() {
  const t = useT();
  const uiLang = useLang((st) => st.lang) as Lang;
  const [token, setToken] = useState(readToken);
  const [key, setKey] = useState<CryptoKey | null>(null);
  const [keyNote, setKeyNote] = useState('');
  const [list, setList] = useState<Msg[] | null>(null);
  const [log, setLog] = useState<LogRow[]>([]);
  const [note, setNote] = useState('');
  const [title, setTitle] = useState<MsgTexts>({});
  const [text, setText] = useState<MsgTexts>({});
  const [from, setFrom] = useState(() => localInput(new Date()));
  const [to, setTo] = useState(() => localInput(new Date(Date.now() + 3 * 86_400_000)));
  const [before, setBefore] = useState('');
  const [festive, setFestive] = useState(false);
  const [theme, setTheme] = useState<Theme>('');
  // grafica aperta in grande (clic su una miniatura); null = chiusa
  const [big, setBig] = useState<Theme | null>(null);
  const [mode, setMode] = useState<LangMode>('all');
  const [langs, setLangs] = useState<MsgLang[]>([]);
  const [position, setPosition] = useState<MsgPosition>('tray');
  const [size, setSize] = useState<MsgSize>('media');
  const [w, setW] = useState<number>(MSG_SIZES.media.w);
  const [h, setH] = useState<number>(MSG_SIZES.media.h);
  const [icon, setIcon] = useState('');
  const [buttons, setButtons] = useState<Btn[]>([]);
  const [series, setSeries] = useState('');
  const [busy, setBusy] = useState(false);
  // esito dell'ultimo controllo del segreto presso il servizio: nessuno, in corso, accettato, rifiutato, servizio non raggiungibile
  const [tokenState, setTokenState] = useState<'none' | 'checking' | 'ok' | 'bad' | 'offline'>('none');
  const [confirming, setConfirming] = useState(false);
  const [translating, setTranslating] = useState(false);
  const [langsOpen, setLangsOpen] = useState(false);
  const [shown, setShown] = useState<MsgLang>('it');

  const headers = useCallback(() => ({ Authorization: `Bearer ${token}`, 'Content-Type': 'application/json' }), [token]);

  const load = useCallback(async () => {
    if (token.length < 16) {
      setTokenState('none');
      return;
    }
    setTokenState('checking');
    try {
      const r = await fetch(`${BASE}/tutti`, { headers: headers() });
      if (r.status === 401) {
        setNote(t('own.badToken'));
        setList(null);
        setTokenState('bad');
        return;
      }
      const j = (await r.json()) as { messaggi: Msg[] };
      setList(j.messaggi);
      setNote('');
      setTokenState('ok');
      const g = await fetch(`${BASE}/registro`, { headers: headers() });
      if (g.ok) setLog(((await g.json()) as { registro?: LogRow[] }).registro ?? []);
    } catch {
      setNote(t('own.offline'));
      setTokenState('offline');
    }
  }, [token, headers, t]);

  useEffect(() => {
    void load();
  }, [load]);

  const saveToken = (v: string) => {
    setToken(v);
    try {
      localStorage.setItem(TOKEN_KEY, v);
    } catch {
      // senza archivio il segreto vale finche' la finestra resta aperta
    }
  };

  // la chiave privata: letta dal file scelto, tenuta solo in memoria; deve corrispondere alla chiave pubblica di Aurora
  const loadKey = async (file: File | undefined) => {
    setKey(null);
    if (!file) return;
    try {
      const k = await importSigningKey(await file.text());
      const probe = 'aurora-prova-chiave';
      const ok = await verifySigned(probe, await signText(k, probe), MESSAGES_PUBLIC_KEY);
      setKey(ok ? k : null);
      setKeyNote(ok ? t('own.keyOk') : t('own.keyBad'));
    } catch {
      setKeyNote(t('own.keyBad'));
    }
  };

  const applyTemplate = (id: string) => {
    const m = TEMPLATES.find((x) => x.id === id);
    if (!m) return;
    setTitle({ ...m.title });
    setText({ ...m.text });
    setFestive(m.festive);
    setTheme(m.id);
    setFrom(localInput(new Date()));
    setTo(localInput(new Date(Date.now() + m.days * 86_400_000)));
    setBefore(m.before === 'current' && typeof __AURORA_UI_VERSION__ === 'string' ? __AURORA_UI_VERSION__ : '');
  };

  // il messaggio come verra' firmato, con gli stessi controlli di Aurora e del servizio
  const built = useMemo((): SignedMessage | string => {
    const d = {
      v: 2,
      titolo: clean(title),
      testo: clean(text),
      dal: isoOf(from),
      al: isoOf(to),
      prima_di: before.trim(),
      lingue: mode === 'only' ? langs : [],
      escludi: mode === 'except' ? langs : [],
      stile: theme,
      festa: festive,
      posizione: position,
      misura: size,
      larghezza: w,
      altezza: h,
      icona: icon.trim(),
      pulsanti: buttons.map((b) => ({ testo: clean(b.testo), link: b.link.trim() })),
      serie: series.trim(),
    };
    return parseSigned(JSON.stringify(d));
  }, [title, text, from, to, before, mode, langs, theme, festive, position, size, w, h, icon, buttons, series]);
  const draft = typeof built === 'string' ? null : built;
  const problem = typeof built === 'string' ? built : mode !== 'all' && langs.length === 0 ? t('own.langMode') : '';

  const preview = () => {
    if (draft) showAgentPopup(noticeOf(draft, shown, t), 12);
  };

  const translate = async () => {
    const others = MSG_LANGS.filter((l) => l !== 'it');
    const already = others.some((l) => (title[l] ?? '').trim() || (text[l] ?? '').trim());
    if (already && !(await askConfirm(t('own.translateAsk')))) return;
    setTranslating(true);
    setNote('');
    try {
      const r = await fetch(`${BASE}/traduci`, { method: 'POST', headers: headers(), body: JSON.stringify({ titolo: title.it ?? '', testo: text.it ?? '' }) });
      if (r.status === 401) {
        setNote(t('own.badToken'));
        return;
      }
      const j = (await r.json()) as { titolo?: MsgTexts; testo?: MsgTexts };
      const got = others.filter((l) => j.titolo?.[l] || j.testo?.[l]);
      if (got.length === 0) {
        setNote(t('own.translateFail'));
        return;
      }
      setTitle((cur) => ({ ...cur, ...Object.fromEntries(got.map((l) => [l, j.titolo?.[l] ?? cur[l] ?? ''])) }));
      setText((cur) => ({ ...cur, ...Object.fromEntries(got.map((l) => [l, j.testo?.[l] ?? cur[l] ?? ''])) }));
      setLangsOpen(true);
      setNote(t('own.translated', { n: got.length }));
    } catch {
      setNote(t('own.offline'));
    } finally {
      setTranslating(false);
    }
  };

  const duplicate = (m: Msg) => {
    const s = m.firmato ? parseSigned(m.firmato) : null;
    if (s && typeof s !== 'string') {
      setTitle(s.titolo);
      setText(s.testo);
      setFestive(s.festa);
      setTheme(s.stile);
      setBefore(s.prima_di);
      setMode(s.lingue.length ? 'only' : s.escludi.length ? 'except' : 'all');
      setLangs(s.lingue.length ? s.lingue : s.escludi);
      setPosition(s.posizione);
      setSize(s.misura);
      setW(s.larghezza);
      setH(s.altezza);
      setIcon(s.icona);
      setButtons(s.pulsanti);
      setSeries(s.serie);
    } else {
      setTitle(m.titolo);
      setText(m.testo);
      setFestive(m.tema === 'festa');
      setTheme((MSG_STYLES as readonly string[]).includes(m.stile ?? '') ? (m.stile as Theme) : '');
      setBefore(m.prima_di);
      setButtons(m.link ? [{ testo: { it: 'Apri', en: 'Open' }, link: m.link }] : []);
    }
    setFrom(localInput(new Date()));
    setTo(localInput(new Date(Date.now() + 3 * 86_400_000)));
    setConfirming(false);
    window.scrollTo({ top: 0, behavior: 'smooth' });
  };

  // secondo passo della conferma: si firma il testo esatto e si manda solo { firmato, firma }
  const publish = async () => {
    if (!draft || !key) return;
    setBusy(true);
    try {
      const firmato = canonical(draft);
      const firma = await signText(key, firmato);
      const r = await fetch(BASE, { method: 'POST', headers: headers(), body: JSON.stringify({ firmato, firma }) });
      const j = (await r.json().catch(() => ({}))) as { error?: string };
      if (r.ok) {
        setNote(t('own.published'));
        setTitle({});
        setText({});
        setTheme('');
        setFestive(false);
        setButtons([]);
        setIcon('');
        setSeries('');
        void load();
      } else {
        setNote(r.status === 401 ? t('own.badToken') : (j.error ?? `${r.status}`));
      }
    } catch {
      setNote(t('own.offline'));
    } finally {
      setBusy(false);
      setConfirming(false);
    }
  };

  const withdraw = async (m: Msg) => {
    if (!(await askConfirm(t('own.withdrawAsk', { title: m.titolo.it ?? m.titolo.en ?? '' })))) return;
    await fetch(`${BASE}/${m.id}/ritira`, { method: 'POST', headers: headers() }).catch(() => undefined);
    void load();
  };

  const remove = async (m: Msg) => {
    if (!(await askConfirm(t('own.removeAsk', { title: m.titolo.it ?? m.titolo.en ?? '' })))) return;
    await fetch(`${BASE}/${m.id}`, { method: 'DELETE', headers: headers() }).catch(() => undefined);
    void load();
  };

  const now = new Date().toISOString();
  const who = before ? t('own.whoOld', { v: before }) : t('own.whoAll');
  const whoLangs = mode === 'all' ? '' : ` · ${mode === 'only' ? '' : '≠ '}${langs.join(', ').toUpperCase()}`;
  const when = (v: string) => (v ? new Date(v).toLocaleString([], { day: '2-digit', month: '2-digit', hour: '2-digit', minute: '2-digit' }) : '');
  const setBtn = (i: number, b: Partial<Btn>) => setButtons((cur) => cur.map((x, j) => (j === i ? { ...x, ...b } : x)));
  const canPublish = !!draft && !problem && !!key && token.length >= 16 && !busy;
  return (
    <Page className="own-page">
      <Group title={t('own.token')} className="own-g-token">
        <div className="own-row">
          <input className="agent-input own-token own-input" type="password" autoComplete="off" value={token} placeholder="ADMIN_TOKEN" onChange={(e) => saveToken(e.target.value)} />
          <button type="button" className="glass" disabled={token.length < 16 || tokenState === 'checking'} onClick={() => void load()}>
            {t('own.verify')}
          </button>
          <span className={`own-token-state own-token-state--${tokenState}`} role="status">
            {tokenState === 'none' ? t('own.tokenShort') : t(`own.token.${tokenState}` as 'own.token.ok')}
          </span>
        </div>
        <div className="own-row">
          <span className="muted own-hint">{t('own.tokenHint')}</span>
        </div>
        <div className="own-row">
          <label>
            <span>{t('own.key')}</span>
            <input type="file" accept=".pem" onChange={(e) => void loadKey(e.target.files?.[0])} />
          </label>
          <span className="muted own-hint">{keyNote || t('own.keyHint')}</span>
        </div>
      </Group>

      <Group title={t('own.new')} className="own-g-new">
        <div className="own-form">
          <div className="own-templates">
            <span className="muted">{t('own.templates')}</span>
            {TEMPLATES.map((m) => (
              <button key={m.id} type="button" className="glass chip" onClick={() => applyTemplate(m.id)}>
                {m.title[uiLang] ?? m.title.it}
              </button>
            ))}
          </div>
          <label>
            <span>
              {t('own.title')} <small className="muted">{(title.it ?? '').length}/120</small>
            </span>
            <input className="agent-input own-wide" maxLength={120} value={title.it ?? ''} onChange={(e) => setTitle({ ...title, it: e.target.value })} />
          </label>
          <label>
            <span>
              {t('own.text')} <small className="muted">{(text.it ?? '').length}/1200</small>
            </span>
            <textarea className="own-text" maxLength={1200} rows={3} value={text.it ?? ''} onChange={(e) => setText({ ...text, it: e.target.value })} />
          </label>
          <div className="own-translate">
            <button type="button" className="glass" disabled={translating || token.length < 16 || !(title.it ?? '').trim()} onClick={() => void translate()} title={t('own.translateTip')}>
              {translating ? t('own.translating') : t('own.translate')}
            </button>
            <span className="muted">{t('own.translateHint')}</span>
          </div>
          <details className="own-langs" open={langsOpen} onToggle={(e) => setLangsOpen((e.currentTarget as HTMLDetailsElement).open)}>
            <summary className="muted">{t('own.otherLangs')}</summary>
            {MSG_LANGS.filter((l) => l !== 'it').map((l) => (
              <div key={l} className="own-lang">
                <b>{l.toUpperCase()}</b>
                <input className="agent-input own-wide" placeholder={t('own.title')} value={title[l] ?? ''} onChange={(e) => setTitle({ ...title, [l]: e.target.value })} />
                <textarea className="own-text" rows={2} placeholder={t('own.text')} value={text[l] ?? ''} onChange={(e) => setText({ ...text, [l]: e.target.value })} />
              </div>
            ))}
          </details>
          <div className="own-grid">
            <label>
              <span>{t('own.from')}</span>
              <input className="agent-input" type="datetime-local" value={from} onChange={(e) => setFrom(e.target.value)} />
            </label>
            <label>
              <span>{t('own.to')}</span>
              <input className="agent-input" type="datetime-local" required value={to} onChange={(e) => setTo(e.target.value)} title={t('own.maxDays', { n: MSG_MAX_DAYS })} />
            </label>
            <label>
              <span>{t('own.before')}</span>
              <input className="agent-input" placeholder="0.11.169" value={before} onChange={(e) => setBefore(e.target.value)} />
            </label>
            <label className="own-check">
              <input type="checkbox" checked={festive} onChange={(e) => setFestive(e.target.checked)} />
              <span>{t('own.festive')}</span>
            </label>
            <label>
              <span>{t('own.theme')}</span>
              <select className="agent-input own-select" value={theme} onChange={(e) => setTheme(e.target.value as Theme)}>
                {MSG_STYLES.map((th) => (
                  <option key={th || 'none'} value={th}>
                    {th ? t(`own.theme.${th}` as 'own.theme.natale') : t('own.theme.none')}
                  </option>
                ))}
              </select>
            </label>
            <label>
              <span>{t('own.position')}</span>
              <select className="agent-input own-select" value={position} onChange={(e) => setPosition(e.target.value as MsgPosition)}>
                <option value="tray">{t('own.pos.tray')}</option>
                <option value="centro">{t('own.pos.centro')}</option>
              </select>
            </label>
            <label>
              <span>{t('own.size')}</span>
              <select className="agent-input own-select" value={size} onChange={(e) => setSize(e.target.value as MsgSize)}>
                {(['piccola', 'media', 'grande', 'libera'] as const).map((s) => (
                  <option key={s} value={s}>
                    {t(`own.size.${s}`)}
                    {s !== 'libera' ? ` ${MSG_SIZES[s].w}×${MSG_SIZES[s].h}` : ''}
                  </option>
                ))}
              </select>
            </label>
            {size === 'libera' ? (
              <>
                <label>
                  <span>
                    W {MSG_LIMITS.wMin}–{MSG_LIMITS.wMax}
                  </span>
                  <input className="agent-input" type="number" min={MSG_LIMITS.wMin} max={MSG_LIMITS.wMax} value={w} onChange={(e) => setW(Number(e.target.value) || MSG_LIMITS.wMin)} />
                </label>
                <label>
                  <span>
                    H {MSG_LIMITS.hMin}–{MSG_LIMITS.hMax}
                  </span>
                  <input className="agent-input" type="number" min={MSG_LIMITS.hMin} max={MSG_LIMITS.hMax} value={h} onChange={(e) => setH(Number(e.target.value) || MSG_LIMITS.hMin)} />
                </label>
              </>
            ) : null}
          </div>
          <div className="own-row">
            <label>
              <span>{t('own.langMode')}</span>
              <select className="agent-input own-select" value={mode} onChange={(e) => setMode(e.target.value as LangMode)}>
                <option value="all">{t('own.langMode.all')}</option>
                <option value="only">{t('own.langMode.only')}</option>
                <option value="except">{t('own.langMode.except')}</option>
              </select>
            </label>
            {mode !== 'all'
              ? MSG_LANGS.map((l) => (
                  <label key={l} className="own-check">
                    <input type="checkbox" checked={langs.includes(l)} onChange={(e) => setLangs((cur) => (e.target.checked ? [...cur, l] : cur.filter((x) => x !== l)))} />
                    <span>{l.toUpperCase()}</span>
                  </label>
                ))
              : null}
          </div>
          <label>
            <span>{t('own.icon')}</span>
            <input className="agent-input own-wide" placeholder="🎄 / https://aurora.iu3wjq.com/…" value={icon} onChange={(e) => setIcon(e.target.value)} />
            {icon.trim() && !validIcon(icon.trim()) ? <small className="muted">{t('own.iconBad')}</small> : null}
          </label>
          <div className="own-buttons">
            <span>{t('own.buttons')}</span>
            {buttons.map((b, i) => (
              <div key={i} className="own-row">
                <input className="agent-input" placeholder={`${t('own.btnText')} (IT)`} value={b.testo.it ?? ''} onChange={(e) => setBtn(i, { testo: { ...b.testo, it: e.target.value } })} />
                <input className="agent-input" placeholder={`${t('own.btnText')} (EN)`} value={b.testo.en ?? ''} onChange={(e) => setBtn(i, { testo: { ...b.testo, en: e.target.value } })} />
                <input className="agent-input own-wide" placeholder="https://" value={b.link} onChange={(e) => setBtn(i, { link: e.target.value })} />
                <button type="button" className="glass" onClick={() => setButtons((cur) => cur.filter((_, j) => j !== i))}>
                  {t('own.delBtn')}
                </button>
              </div>
            ))}
            {buttons.length < 3 ? (
              <button type="button" className="glass chip" onClick={() => setButtons((cur) => [...cur, { testo: {}, link: '' }])}>
                {t('own.addBtn')}
              </button>
            ) : null}
          </div>
          <label>
            <span>{t('own.series')}</span>
            <input className="agent-input" maxLength={40} placeholder="donazioni-2026" value={series} onChange={(e) => setSeries(e.target.value)} />
          </label>
          <div className="own-actions">
            {confirming ? (
              <>
                <span>{t('own.publishAsk', { title: title.it ?? '', who: who + whoLangs, until: new Date(to).toLocaleString() })}</span>
                <button type="button" className="glass own-publish" disabled={!canPublish} onClick={() => void publish()}>
                  {t('own.publish2')}
                </button>
                <button type="button" className="glass" onClick={() => setConfirming(false)}>
                  {t('own.cancel')}
                </button>
              </>
            ) : (
              <button type="button" className="glass own-publish" disabled={!canPublish} onClick={() => setConfirming(true)}>
                {t('own.publish')}
              </button>
            )}
            {problem ? <span className="muted">{problem}</span> : note ? <span className="muted">{note}</span> : !key ? <span className="muted">{t('own.key')}: {t('own.keyHint')}</span> : null}
          </div>
        </div>
      </Group>

      <Group title={t('own.previewTitle')} className="own-g-preview">
        <div className="own-preview">
          <div className="own-preview-langs" role="group" aria-label={t('own.otherLangs')}>
            {MSG_LANGS.map((l) => (
              <button key={l} type="button" className={`glass chip${shown === l ? ' own-chip--on' : ''}`} aria-pressed={shown === l} onClick={() => setShown(l)}>
                {l.toUpperCase()}
                {l !== 'it' && !(title[l] ?? '').trim() ? <small> ↺</small> : null}
              </button>
            ))}
          </div>
          {draft ? <AgentCard notice={noticeOf(draft, shown, t)} still onLeave={() => undefined} /> : <p className="own-preview-empty muted">{t('own.previewEmpty')}</p>}
          <p className="own-preview-who muted">{t('own.previewWho', { who: who + whoLangs, from: when(from), to: when(to) })}</p>
          <button type="button" className="glass" disabled={!draft} onClick={preview}>
            {t('own.previewSound')}
          </button>
        </div>
      </Group>

      <Group title={t('own.styles')} className="own-g-styles">
        {/* una miniatura vera (la stessa cartolina, rimpicciolita) per ogni grafica: un clic la sceglie */}
        <div className="own-styles" role="radiogroup" aria-label={t('own.styles')}>
          {MSG_STYLES.map((th) => {
            const name = th ? t(`own.theme.${th}` as 'own.theme.natale') : t('own.theme.none');
            const pick = () => {
              setTheme(th);
              setBig(th);
            };
            return (
              <div
                key={th || 'none'}
                role="radio"
                tabIndex={0}
                aria-checked={theme === th}
                className={`own-style${theme === th ? ' own-style--on' : ''}`}
                onClick={pick}
                onKeyDown={(e) => {
                  if (e.key === 'Enter' || e.key === ' ') {
                    e.preventDefault();
                    pick();
                  }
                }}
              >
                <span className="own-style-mini" aria-hidden="true" inert>
                  <AgentCard notice={{ kind: 'IU3WJQ', title: draft ? inLang(draft.titolo, shown) : name, text: draft ? inLang(draft.testo, shown) : '', primary: 'OK', secondary: '', theme: th || undefined, festive: festive }} still onLeave={() => undefined} />
                </span>
                <small>{name}</small>
              </div>
            );
          })}
        </div>
      </Group>

      {big !== null && (
        <BigPreview onClose={() => setBig(null)} hint={t('own.bigClose')}>
          <AgentCard notice={{ kind: 'IU3WJQ', title: draft ? inLang(draft.titolo, shown) : big ? t(`own.theme.${big}` as 'own.theme.natale') : t('own.theme.none'), text: draft ? inLang(draft.testo, shown) : '', primary: 'OK', secondary: '', theme: big || undefined, festive: festive }} still onLeave={() => undefined} />
        </BigPreview>
      )}

      <Group title={t('own.list')} className="own-g-list">
        {list === null ? (
          <p className="muted">{t('own.needToken')}</p>
        ) : list.length === 0 ? (
          <p className="muted">{t('own.none')}</p>
        ) : (
          <div className="agent-opts">
            {list.map((m) => {
              const state = m.ritirato ? 'withdrawn' : m.dal <= now && m.al >= now ? 'on' : m.al < now ? 'done' : 'wait';
              return (
                <div key={m.id} className="agent-opt">
                  <span>
                    <b>
                      {m.titolo.it ?? m.titolo.en} <span className={`own-state own-state--${state}`}>{t(`own.state.${state}`)}</span>
                    </b>
                    <small className="muted">
                      {new Date(m.dal).toLocaleString()} – {new Date(m.al).toLocaleString()}
                      {m.prima_di ? ` · < ${m.prima_di}` : ''}
                      {m.tema === 'festa' ? ' · ✦' : ''}
                      {m.firmato ? ` · ${t('own.signed')}` : ''}
                    </small>
                    {m.raggiungibili !== undefined ? (
                      <small className="own-reach" title={t('own.reachTip')}>
                        {t('own.reach', { seen: m.visti ?? 0, reach: m.raggiungibili })}
                      </small>
                    ) : null}
                  </span>
                  <span className="agent-opt-ctl">
                    <button type="button" className="glass" onClick={() => duplicate(m)}>
                      {t('own.duplicate')}
                    </button>
                    {state === 'on' || state === 'wait' ? (
                      <button type="button" className="glass" onClick={() => void withdraw(m)}>
                        {t('own.withdraw')}
                      </button>
                    ) : null}
                    <button type="button" className="glass" onClick={() => void remove(m)}>
                      {t('own.remove')}
                    </button>
                  </span>
                </div>
              );
            })}
          </div>
        )}
      </Group>

      {log.length > 0 ? (
        <Group title={t('own.log')} className="own-g-log">
          <div className="agent-opts">
            {log.slice(0, 50).map((r, i) => (
              <small key={i} className="muted">
                {new Date(r.quando).toLocaleString()} · {r.azione} · {r.messaggio}
                {r.dettaglio ? ` · ${r.dettaglio}` : ''}
              </small>
            ))}
          </div>
        </Group>
      ) : null}

      <Notes>
        <Help>{t('own.intro')}</Help>
      </Notes>
    </Page>
  );
}
