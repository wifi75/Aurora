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
type L6 = Record<Lang, string> & Partial<Record<'nl' | 'ru', string>>;
/** Temi grafici della cartolina (lo stesso nome del modello). */
type Theme = MsgStyle;

/** Il collegamento delle offerte (lo stesso del sito e delle risposte agli utenti). */
const DONATE_URL = 'https://www.paypal.com/donate/?hosted_button_id=MY55Q6GDQEH8L';

export interface Template {
  id: Theme;
  days: number;
  festive: boolean;
  title: L6;
  text: L6;
  before?: 'current';
  /** Solo i modelli con una grafica completa (donazioni): icona, posizione, misura, serie e pulsanti gia' pronti. */
  extras?: { icon: string; position: MsgPosition; size: MsgSize; w?: number; h?: number; series: (year: number) => string; buttons: { testo: MsgTexts; link: string }[] };
}

export const TEMPLATES: readonly Template[] = [
  {
    id: 'donazioni', days: 8, festive: false,
    title: {
      it: 'Buone feste da Aurora, e un piccolo grazie',
      en: 'Season\'s greetings from Aurora, and a small thank you',
      de: 'Frohe Feiertage von Aurora und ein kleines Dankeschön',
      fr: 'Joyeuses fêtes d\'Aurora, et un petit merci',
      es: 'Felices fiestas de Aurora, y un pequeño gracias',
      pt: 'Boas festas do Aurora, e um pequeno obrigado',
      nl: 'Fijne feestdagen van Aurora, en een klein dankjewel',
      ru: 'С праздниками от Aurora и маленькое спасибо',
    },
    text: {
      it: 'Cari amici radioamatori,\n\ngrazie per usare Aurora e per le vostre segnalazioni: ogni idea e ogni prova sono servite a migliorarla.\n\nAurora è gratuita e lo resterà. La scrivo e la tengo aggiornata nel mio tempo libero. Se vi è utile e volete aiutarmi a sostenerla (per esempio per i costi del sito e del servizio dei rapporti), potete fare una piccola offerta: è del tutto facoltativa, e non cambia nulla nel programma se non la fate.',
      en: 'Dear fellow hams,\n\nthank you for using Aurora and for your feedback: every idea and every test helped to make it better.\n\nAurora is free and will stay free. I write it and keep it up to date in my spare time. If it is useful to you and you would like to help me support it (for example the costs of the website and of the reports service), you can make a small donation: it is entirely optional, and nothing changes in the program if you do not.',
      de: 'Liebe Funkamateure,\n\ndanke, dass ihr Aurora nutzt, und für eure Rückmeldungen: Jede Idee und jeder Test haben geholfen, sie zu verbessern.\n\nAurora ist kostenlos und bleibt es. Ich schreibe und pflege sie in meiner Freizeit. Wenn sie euch nützt und ihr mir helfen möchtet, sie weiter zu tragen (zum Beispiel für die Kosten der Webseite und des Berichtsdienstes), könnt ihr eine kleine Spende geben: Sie ist völlig freiwillig, und am Programm ändert sich nichts, wenn ihr es nicht tut.',
      fr: 'Chers amis radioamateurs,\n\nmerci d\'utiliser Aurora et pour vos retours : chaque idée et chaque essai ont aidé à l\'améliorer.\n\nAurora est gratuite et le restera. Je l\'écris et la tiens à jour sur mon temps libre. Si elle vous est utile et que vous voulez m\'aider à la soutenir (par exemple pour les frais du site et du service des rapports), vous pouvez faire un petit don : il est tout à fait facultatif et rien ne change dans le programme si vous n\'en faites pas.',
      es: 'Queridos radioaficionados,\n\ngracias por usar Aurora y por vuestros comentarios: cada idea y cada prueba han servido para mejorarla.\n\nAurora es gratuita y lo seguirá siendo. La escribo y la mantengo al día en mi tiempo libre. Si os es útil y queréis ayudarme a sostenerla (por ejemplo para los costes de la web y del servicio de informes), podéis hacer una pequeña donación: es totalmente voluntaria y no cambia nada en el programa si no la hacéis.',
      pt: 'Caros radioamadores,\n\nobrigado por usarem o Aurora e pelos vossos comentários: cada ideia e cada teste ajudaram a melhorá-lo.\n\nO Aurora é gratuito e continuará a ser. Escrevo-o e mantenho-o atualizado no meu tempo livre. Se vos é útil e querem ajudar-me a sustentá-lo (por exemplo nos custos do site e do serviço de relatórios), podem fazer uma pequena doação: é totalmente facultativa e nada muda no programa se não a fizerem.',
      nl: 'Beste zendamateurs,\n\nbedankt voor het gebruik van Aurora en voor jullie reacties: elk idee en elke test heeft geholpen het beter te maken.\n\nAurora is gratis en blijft gratis. Ik schrijf en onderhoud het in mijn vrije tijd. Als het jullie van nut is en jullie me willen helpen het draaiende te houden (bijvoorbeeld voor de kosten van de website en van de rapportendienst), kunnen jullie een kleine gift doen: die is geheel vrijwillig en er verandert niets aan het programma als je het niet doet.',
      ru: 'Дорогие радиолюбители,\n\nспасибо, что пользуетесь Aurora, и за ваши отзывы: каждая идея и каждая проверка помогли сделать её лучше.\n\nAurora бесплатна и останется такой. Я пишу её и поддерживаю в свободное время. Если она вам полезна и вы хотите помочь её поддерживать (например, оплатой сайта и службы отчётов), можно сделать небольшое пожертвование: оно совершенно добровольное, и в программе ничего не изменится, если вы его не сделаете.',
    },
    extras: {
      icon: '❤️',
      position: 'centro',
      // piu' grande di «Grande»: il testo delle donazioni e' lungo e non deve avere la barra di scorrimento
      size: 'libera',
      w: 560,
      h: 420,
      series: (year) => `donazioni-${year}`,
      buttons: [
        {
          testo: {
            it: 'Fai un\'offerta', en: 'Make a donation', de: 'Spenden', fr: 'Faire un don', es: 'Hacer una donación', pt: 'Fazer uma doação', nl: 'Doe een gift', ru: 'Сделать пожертвование',
          },
          link: DONATE_URL,
        },
      ],
    },
  },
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
    // icona, posizione, misura, serie e pulsanti: quelli del modello, o i valori di base (cosi' un modello non lascia in giro quelli del precedente)
    const x = m.extras;
    setIcon(x?.icon ?? '');
    setPosition(x?.position ?? 'tray');
    setSize(x?.size ?? 'media');
    if (x?.size && x.size !== 'libera') {
      setW(MSG_SIZES[x.size].w);
      setH(MSG_SIZES[x.size].h);
    } else if (x?.w && x.h) {
      setW(x.w);
      setH(x.h);
    }
    setSeries(x?.series(new Date().getFullYear()) ?? '');
    setButtons(x ? x.buttons.map((b) => ({ testo: { ...b.testo }, link: b.link })) : []);
    setMode('all');
    setLangs([]);
    setShown('it');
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
  const L = (l: MsgLang) => l.toUpperCase();
  const langTabs = (
    <div className="own-preview-langs" role="tablist" aria-label={t('own.editLang')}>
      {MSG_LANGS.map((l) => (
        <button key={l} type="button" role="tab" aria-selected={shown === l} className={`glass chip${shown === l ? ' own-chip--on' : ''}`} onClick={() => setShown(l)}>
          {L(l)}
          {l !== 'it' && !(title[l] ?? '').trim() ? <small> ↺</small> : null}
        </button>
      ))}
    </div>
  );
  return (
    <Page className="own-page">
      <Group title={`1 · ${t('own.s1')}`} className="own-g-token">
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

      <Group title={`2 · ${t('own.s2')}`} className="own-g-new">
        <div className="own-form">
          <div className="own-templates">
            <span className="muted">{t('own.templates')}</span>
            {TEMPLATES.map((m) => (
              <button key={m.id} type="button" className={`glass chip${m.extras ? ' own-chip--main' : ''}`} onClick={() => applyTemplate(m.id)}>
                {m.extras ? t(`own.theme.${m.id}` as 'own.theme.natale') : (m.title[uiLang] ?? m.title.it)}
              </button>
            ))}
          </div>
          <div className="own-editlang">
            <span className="muted">{t('own.editLang')}</span>
            {langTabs}
          </div>
          <label>
            <span>
              {t('own.title')} ({L(shown)}) <small className="muted">{(title[shown] ?? '').length}/120</small>
            </span>
            <input className="agent-input own-wide" maxLength={120} value={title[shown] ?? ''} onChange={(e) => setTitle({ ...title, [shown]: e.target.value })} />
          </label>
          <label>
            <span>
              {t('own.text')} ({L(shown)}) <small className="muted">{(text[shown] ?? '').length}/1200</small>
            </span>
            <textarea className="own-text" maxLength={1200} rows={8} value={text[shown] ?? ''} onChange={(e) => setText({ ...text, [shown]: e.target.value })} />
          </label>
          {shown !== 'it' && !(title[shown] ?? '').trim() && !(text[shown] ?? '').trim() ? <p className="muted own-hint">{t('own.langEmpty')}</p> : null}
          <div className="own-translate">
            <button type="button" className="glass" disabled={translating || token.length < 16 || !(title.it ?? '').trim()} onClick={() => void translate()} title={t('own.translateTip')}>
              {translating ? t('own.translating') : t('own.translate')}
            </button>
            <span className="muted">{token.length < 16 ? t('own.translateNeedsToken') : t('own.translateHint')}</span>
          </div>
        </div>
      </Group>

      <Group title={`3 · ${t('own.s3')}`} className="own-g-look">
        <div className="own-form">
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
          <div className="own-grid">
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
                {(['piccola', 'media', 'grande', 'libera'] as const).map((sz) => (
                  <option key={sz} value={sz}>
                    {t(`own.size.${sz}`)}
                    {sz !== 'libera' ? ` ${MSG_SIZES[sz].w}×${MSG_SIZES[sz].h}` : ''}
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
            <label className="own-check">
              <input type="checkbox" checked={festive} onChange={(e) => setFestive(e.target.checked)} />
              <span>{t('own.festive')}</span>
            </label>
          </div>
          <label>
            <span>{t('own.icon')}</span>
            <input className="agent-input own-wide" placeholder="🎄 / https://aurora.iu3wjq.com/…" value={icon} onChange={(e) => setIcon(e.target.value)} />
            {icon.trim() && !validIcon(icon.trim()) ? <small className="muted">{t('own.iconBad')}</small> : null}
          </label>
        </div>
      </Group>

      <Group title={`4 · ${t('own.buttons')}`} className="own-g-btn">
        <div className="own-buttons">
          {buttons.map((b, i) => (
            <div key={i} className="own-btnbox">
              <div className="own-row">
                <input className="agent-input" placeholder={`${t('own.btnText')} (IT)`} value={b.testo.it ?? ''} onChange={(e) => setBtn(i, { testo: { ...b.testo, it: e.target.value } })} />
                <input className="agent-input" placeholder={`${t('own.btnText')} (EN)`} value={b.testo.en ?? ''} onChange={(e) => setBtn(i, { testo: { ...b.testo, en: e.target.value } })} />
                <input className="agent-input own-wide" placeholder="https://" value={b.link} onChange={(e) => setBtn(i, { link: e.target.value })} />
                <button type="button" className="glass" onClick={() => setButtons((cur) => cur.filter((_, j) => j !== i))}>
                  {t('own.delBtn')}
                </button>
              </div>
              <details className="own-langs">
                <summary className="muted">{t('own.btnOther')}</summary>
                <div className="own-grid">
                  {MSG_LANGS.filter((l) => l !== 'it' && l !== 'en').map((l) => (
                    <label key={l}>
                      <span>{L(l)}</span>
                      <input className="agent-input" value={b.testo[l] ?? ''} onChange={(e) => setBtn(i, { testo: { ...b.testo, [l]: e.target.value } })} />
                    </label>
                  ))}
                </div>
              </details>
            </div>
          ))}
          {buttons.length < 3 ? (
            <button type="button" className="glass chip" onClick={() => setButtons((cur) => [...cur, { testo: {}, link: '' }])}>
              {t('own.addBtn')}
            </button>
          ) : null}
        </div>
      </Group>

      <Group title={`5 · ${t('own.s5')}`} className="own-g-when">
        <div className="own-form">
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
            <label>
              <span>{t('own.series')}</span>
              <input className="agent-input" maxLength={40} placeholder="donazioni-2026" value={series} onChange={(e) => setSeries(e.target.value)} />
            </label>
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
                    <span>{L(l)}</span>
                  </label>
                ))
              : null}
          </div>
        </div>
      </Group>

      <Group title={`6 · ${t('own.s6')}`} className="own-g-preview">
        <div className="own-preview">
          {langTabs}
          {draft ? <AgentCard notice={noticeOf(draft, shown, t)} still onLeave={() => undefined} /> : <p className="own-preview-empty muted">{problem || t('own.previewEmpty')}</p>}
          <p className="own-preview-who muted">{t('own.previewWho', { who: who + whoLangs, from: when(from), to: when(to) })}</p>
          <button type="button" className="glass" disabled={!draft} onClick={preview}>
            {t('own.previewSound')}
          </button>
          <div className="own-actions own-actions--col">
            {confirming ? (
              <>
                <span>{t('own.publishAsk', { title: title.it ?? '', who: who + whoLangs, until: new Date(to).toLocaleString() })}</span>
                <div className="own-row">
                  <button type="button" className="glass own-publish" disabled={!canPublish} onClick={() => void publish()}>
                    {t('own.publish2')}
                  </button>
                  <button type="button" className="glass" onClick={() => setConfirming(false)}>
                    {t('own.cancel')}
                  </button>
                </div>
              </>
            ) : (
              <button type="button" className="glass own-publish" disabled={!canPublish} onClick={() => setConfirming(true)}>
                {t('own.publish')}
              </button>
            )}
            {problem ? <span className="muted">{problem}</span> : note ? <span className="muted">{note}</span> : !key ? <span className="muted">{t('own.key')}: {t('own.keyHint')}</span> : token.length < 16 ? <span className="muted">{t('own.tokenShort')}</span> : null}
          </div>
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
