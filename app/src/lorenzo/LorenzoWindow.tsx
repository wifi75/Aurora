import { useQuery } from '@tanstack/react-query';
import { useCallback, useEffect, useMemo, useRef, useState } from 'react';
import { getCallsign, getDxcc, getDxccMatrix, getHistory, getLogQsos, getStats, getWishlist, postFreeText, putWishlist, type AwardStats, type LogQso } from '../api/client';
import { useT, type Key } from '../i18n';
import { flagCode } from '../lib/flags';
import { bandOf } from '../lib/format';
import { gridCenter, type Point } from '../lib/geo';
import { ringState } from '../lib/soundAssign';
import { VOICE_ID, playAlert } from '../lib/voice';
import { EMPTY_WISHLIST } from '../lib/wishlist';
import { utcTime } from '../components/NewDxAlert';
import { useStation } from '../state/station';
import { BoardView } from './BoardView';
import { EarthView } from './EarthView';
import { RadarView } from './RadarView';
import { ActivityBar } from './ActivityBar';
import { startLorenzoBeat } from './mute';
import {
  ALERT_KINDS,
  LORENZO_POPUP_KEY,
  closeLorenzoWindow,
  dtOut,
  expandMacro,
  keyAction,
  openLorenzoPopup,
  pushPopup,
  validFreeText,
  type PopupAlert,
  KIND_VOICE,
  TABLE_BANDS,
  VIEWS,
  bandTable,
  collect,
  filterAlerts,
  freshArrivals,
  inList,
  panelFilter,
  phoneText,
  prune,
  requestReply,
  soundAllowed,
  triggered,
  useLorenzoPrefs,
  workedContinentsOf,
  type AlertItem,
  type AlertKind,
  type BandCell,
  type LorenzoPrefs,
  type PanelKind,
  type View,
  LORENZO_FULL_NAME,
  kindSound,
  UI_SIZE_PX,
} from './model';

/** Il colore di base di ogni tipo: quelli dei decode (Impostazioni > Colori), cosi' la finestra parla la stessa lingua dell'elenco. */
export const KIND_COLOR: Record<AlertKind, string> = {
  wanted: 'var(--wanted, var(--rare))',
  wanted2: 'var(--mode-jt9, var(--rare))',
  wanted3: 'var(--mode-fst4, var(--accent))',
  dxcc: 'var(--tag-new-dxcc, var(--rare))',
  dxccBand: 'var(--tag-new-dxcc-band, var(--rare))',
  state: 'var(--mode-jt65, var(--accent))',
  stateBand: 'var(--mode-jt4, var(--accent))',
  continent: 'var(--mode-msk144, var(--rare))',
  zone: 'var(--tag-new-zone, var(--accent))',
  itu: 'var(--tag-new-itu, var(--accent))',
  grid: 'var(--tag-new-grid, var(--ok))',
  px: 'var(--tag-new-px, var(--accent))',
  cqDirected: 'var(--mode-ft4, var(--warn))',
  pota: 'var(--ok)',
  sota: 'var(--warn)',
  keyword: 'var(--mode-q65, var(--accent))',
  call: 'var(--tag-new-call, var(--text-muted))',
  callBand: 'var(--tag-new-call-band, var(--text-muted))',
};

/** I colori in uso: quelli scelti dall'operatore nella finestra o nelle impostazioni, altrimenti quelli dei decode. */
export function colorsOf(prefs: Pick<LorenzoPrefs, 'colors'>): Record<AlertKind, string> {
  return Object.fromEntries(ALERT_KINDS.map((k) => [k, prefs.colors[k] ?? KIND_COLOR[k]])) as Record<AlertKind, string>;
}

/** Il colore di un tipo come `#rrggbb` (per la casella del colore): quello scelto o quello dei decode letto dal tema. */
export function kindHex(prefs: Pick<LorenzoPrefs, 'colors'>, k: AlertKind): string {
  const own = prefs.colors[k];
  if (own) return own;
  if (typeof document === 'undefined') return '#888888';
  const probe = document.createElement('span');
  probe.style.color = KIND_COLOR[k];
  document.body.appendChild(probe);
  const m = /rgba?\((\d+),\s*(\d+),\s*(\d+)/.exec(getComputedStyle(probe).color);
  probe.remove();
  return m ? `#${[m[1], m[2], m[3]].map((x) => Number(x).toString(16).padStart(2, '0')).join('')}` : '#888888';
}

export const kindLabel = (k: AlertKind): Key => `lor.k.${k}` as Key;
const viewLabel = (v: View): Key => `lor.view.${v}` as Key;
export const panelLabel = (p: PanelKind): Key => `lor.p.${p}` as Key;

/** I tipi «rari»: hanno l'aureola che pulsa. */
const RARE: ReadonlySet<AlertKind> = new Set(['wanted', 'wanted2', 'wanted3', 'dxcc', 'dxccBand', 'continent']);

/** «Riduci movimento» del sistema: le animazioni del canvas si fermano (quelle CSS le ferma la regola @media). */
export function reducedMotion(): boolean {
  return typeof window !== 'undefined' && typeof window.matchMedia === 'function' && window.matchMedia('(prefers-reduced-motion: reduce)').matches;
}

/** Il riquadro che si apre sotto un pulsante della barra resta dentro la finestra: se uscirebbe a destra si sposta a sinistra quanto serve. */
function clampDrop(e: React.SyntheticEvent<HTMLDetailsElement>): void {
  const d = e.currentTarget;
  const body = d.querySelector<HTMLElement>('.lor-drop-body');
  if (!body) return;
  body.style.transform = '';
  if (!d.open) return;
  const over = body.getBoundingClientRect().right - (window.innerWidth - 8);
  if (over > 0) body.style.transform = `translateX(${-Math.min(over, body.getBoundingClientRect().left - 8)}px)`;
}

export function useVisible(): boolean {
  const [v, setV] = useState(() => typeof document === 'undefined' || !document.hidden);
  useEffect(() => {
    const on = () => setV(!document.hidden);
    document.addEventListener('visibilitychange', on);
    return () => document.removeEventListener('visibilitychange', on);
  }, []);
  return v;
}

/** Dice il nome del paese con la voce del sistema, se c'e' (dopo la voce registrata di Aurora). */
function sayWithSystemVoice(text: string, volume: number): void {
  try {
    if (typeof speechSynthesis === 'undefined' || !text) return;
    const u = new SpeechSynthesisUtterance(text);
    u.volume = Math.min(1, Math.max(0, volume));
    window.setTimeout(() => speechSynthesis.speak(u), 2500);
  } catch {
    // nessuna voce di sistema: resta quella registrata
  }
}

/** Lo zoom della pagina (html { zoom }): le coordinate del mouse vanno divise per metterci un elemento fisso. */
function pageZoom(): number {
  const z = Number.parseFloat(getComputedStyle(document.documentElement).zoom || '1');
  return Number.isFinite(z) && z > 0 ? z : 1;
}

export interface LorenzoDemoData {
  items: ReadonlyMap<string, AlertItem>;
  stats: AwardStats | null;
  home: string;
  qsos?: LogQso[];
}

interface Menu {
  call: string;
  x: number;
  y: number;
}

/**
 * La finestra di Lorenzo (`#/finestra/lorenzo`): le stazioni che meritano attenzione in tempo reale, in tre viste (Terra NASA, radar del
 * fascio, plancia dei premi) con a lato i tipi di avviso (accesi/spenti con un clic, colore) e da uno a quattro pannelli di stazioni.
 * «Chiama» lo esegue la finestra principale, con le stesse regole del doppio clic sull'elenco dei decode. Le regole sono nelle Impostazioni.
 */
export function LorenzoWindow({ demo }: { demo?: LorenzoDemoData } = {}) {
  const t = useT();
  const decodes = useStation((s) => s.decodes);
  const status = useStation((s) => s.status);
  const prefs = useLorenzoPrefs((s) => s.prefs);
  const setPrefs = useLorenzoPrefs((s) => s.set);
  const setRule = useLorenzoPrefs((s) => s.setRule);
  const wishlist = useQuery({ queryKey: ['wishlist'], queryFn: getWishlist, retry: false, refetchInterval: 60_000, enabled: !demo });
  const list = wishlist.data?.config ?? EMPTY_WISHLIST;
  const statsQ = useQuery({ queryKey: ['stats'], queryFn: getStats, retry: false, refetchInterval: 300_000, enabled: !demo });
  const stats = demo ? demo.stats : (statsQ.data?.stats ?? null);
  // i continenti gia' collegati, dalla scheda DXCC del log (per «nuovo continente»)
  const matrix = useQuery({ queryKey: ['dxcc-matrix-lorenzo'], queryFn: () => getDxccMatrix({}), retry: false, staleTime: 600_000, enabled: !demo });
  const worked = useMemo(() => (matrix.data?.countries ? workedContinentsOf(matrix.data.countries) : null), [matrix.data]);
  const visible = useVisible();
  const colors = useMemo(() => colorsOf(prefs), [prefs]);

  const grids = useRef(new Map<string, string>());
  const seen = useRef(new Set<string>());
  const [items, setItems] = useState<Map<string, AlertItem>>(() => new Map());
  const [fresh, setFresh] = useState<ReadonlySet<string>>(new Set());
  const [band, setBand] = useState('');
  const [onlyCq, setOnlyCq] = useState(false);
  const [search, setSearch] = useState('');
  const [hidden, setHidden] = useState<ReadonlySet<string>>(new Set());
  const [session, setSession] = useState<Map<AlertKind, number>>(() => new Map());
  const [selected, setSelected] = useState<string | null>(null);
  const [centers, setCenters] = useState<Map<string, Point>>(() => new Map());
  const [menu, setMenu] = useState<Menu | null>(null);
  // «Riepilogo avvisi»: un clic su un tipo mostra solo quello
  const [focusKind, setFocusKind] = useState<AlertKind | null>(null);
  useEffect(() => {
    document.title = LORENZO_FULL_NAME;
  }, []);
  // il battito che dice ad Aurora «Lorenzo e' aperto» (zittisce i suoni doppi); non nella prova
  useEffect(() => (demo ? undefined : startLorenzoBeat()), [demo]);
  // la scala dell'interfaccia: un solo valore, il carattere di base della pagina (la finestra di Lorenzo e' una pagina a se')
  useEffect(() => {
    const html = document.documentElement;
    const before = html.style.fontSize;
    html.style.fontSize = `${UI_SIZE_PX[prefs.uiSize]}px`;
    return () => {
      html.style.fontSize = before;
    };
  }, [prefs.uiSize]);

  const dialHz = status?.dial_hz ?? 0;
  const mode = status?.mode ?? '';
  const myCall = status?.de_call ?? '';
  const myContinent = status?.own_continent ?? null;
  const homeGrid = demo ? demo.home : (status?.de_grid ?? '');
  const home = homeGrid ? gridCenter(homeGrid) : null;
  const keepAll = prefs.panels.some((p) => p === 'all' || p === 'local' || p === 'dx');

  useEffect(() => {
    if (demo) {
      setItems(new Map(demo.items));
      return;
    }
    const newest = decodes.find((d) => d.id >= 0)?.time_ms ?? 0;
    const extra = { wanted2: prefs.wanted2, wanted3: prefs.wanted3, keywords: prefs.keywords, myContinent, workedContinents: worked };
    setItems((prev) =>
      prune(
        collect(prev, decodes, grids.current, { wishlist: list, dialHz, band: bandOf(dialHz), mode, myCall, now: Date.now(), extra, ignored: prefs.ignored, keepAll }),
        newest,
        prefs.keepMin * 60_000,
      ),
    );
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [decodes, list, prefs.keepMin, prefs.wanted2, prefs.wanted3, prefs.keywords, prefs.ignored, worked, keepAll, demo]);

  // un nominativo appena ignorato esce subito
  useEffect(() => {
    if (prefs.ignored.length === 0) return;
    setItems((prev) => {
      const next = new Map(prev);
      for (const c of next.keys()) if (inList(prefs.ignored, c)) next.delete(c);
      return next.size === prev.size ? prev : next;
    });
  }, [prefs.ignored]);

  // senza locatore la stazione va sulle viste al centro del suo paese (cty.dat del motore), chiesto una volta per nominativo
  const asked = useRef(new Set<string>());
  useEffect(() => {
    if (demo) return;
    const todo = [...items.values()].filter((a) => a.kinds.length > 0 && !a.grid && !asked.current.has(a.call)).slice(0, 8);
    for (const a of todo) {
      asked.current.add(a.call);
      void getDxcc(a.call)
        .then((d) => {
          if (typeof d.lat === 'number' && typeof d.lon === 'number') setCenters((m) => new Map(m).set(a.call, { lat: d.lat ?? 0, lon: d.lon ?? 0 }));
        })
        .catch(() => undefined);
    }
  }, [items, demo]);

  const where = useMemo(() => {
    const m = new Map<string, Point>();
    for (const a of items.values()) {
      const p = (a.grid ? gridCenter(a.grid) : null) ?? centers.get(a.call);
      if (p) m.set(a.call, p);
    }
    return m;
  }, [items, centers]);

  // arrivi nuovi: le regole di ogni tipo decidono suono, voce, popup e telefono (tutto spento di fabbrica); voce e suoni anche secondo
  // la fascia oraria UTC e «fuori dalla stazione»
  useEffect(() => {
    const arrived = freshArrivals(items.values(), seen.current);
    if (arrived.length === 0) return;
    setFresh(new Set(arrived.map((a) => a.call)));
    setSession((s) => {
      const n = new Map(s);
      for (const a of arrived) for (const k of a.kinds) n.set(k, (n.get(k) ?? 0) + 1);
      return n;
    });
    if (demo) return;
    const st = ringState(status?.transmitting ?? false);
    const quiet = !st.enabled || (st.muteWhileTx && st.transmitting) || !soundAllowed(prefs.hours, prefs.away, new Date());
    let rang = false;
    const popups: PopupAlert[] = [];
    for (const a of arrived) {
      const fire = triggered(a, prefs.rules);
      if (!fire.kind) continue;
      const name = t(kindLabel(fire.kind));
      if (!quiet && !rang && fire.voice) {
        playAlert(VOICE_ID, st.volume, { event: KIND_VOICE[fire.kind], call: a.call });
        if (prefs.sayCountry && a.country) sayWithSystemVoice(a.country, st.volume);
        rang = true;
      } else if (!quiet && !rang && fire.sound) {
        playAlert(kindSound(prefs, fire.kind), st.volume, { call: a.call });
        rang = true;
      }
      if (fire.popup && prefs.popupWindow) {
        popups.push({ call: a.call, kind: fire.kind, country: a.country, snr: a.snr, band: a.band, at: Date.now(), decodeId: a.decodeId });
      } else if (fire.popup && typeof Notification !== 'undefined' && Notification.permission === 'granted') {
        try {
          new Notification(t('lor.popupTitle', { kind: name }), { body: `${a.call} · ${a.country ?? ''} · ${a.snr} dB`, tag: `lor-${a.call}` });
        } catch {
          // il sistema non mostra notifiche: resta l'elenco
        }
      }
      // sul telefono con ntfy, all'indirizzo gia' scelto per la lista dei desiderati
      if (fire.phone && !prefs.phoneEngine && /^https:\/\//.test(list.notify_url)) {
        void fetch(list.notify_url, { method: 'POST', body: phoneText(a, name), headers: { Title: 'Lorenzo' } }).catch(() => undefined);
      }
    }
    // le finestrelle degli avvisi: la lista nell'archivio (la finestrella la ascolta) e la finestrella aperta o portata davanti
    if (popups.length > 0) {
      try {
        const old = JSON.parse(localStorage.getItem(LORENZO_POPUP_KEY) ?? '[]') as PopupAlert[];
        localStorage.setItem(LORENZO_POPUP_KEY, JSON.stringify(pushPopup(Array.isArray(old) ? old : [], popups)));
        openLorenzoPopup();
      } catch {
        // archivio pieno o finestra bloccata: restano l'elenco e i suoni
      }
    }
    const timer = window.setTimeout(() => setFresh(new Set()), 6000);
    return () => window.clearTimeout(timer);
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [items]);

  const kinds = useMemo(() => new Set(ALERT_KINDS.filter((k) => prefs.rules[k].show)), [prefs.rules]);
  const shown = useMemo(() => filterAlerts(items.values(), { kinds: focusKind ? new Set([focusKind]) : kinds, band, onlyCq, search }, hidden), [items, kinds, focusKind, band, onlyCq, search, hidden]);
  const everyone = useMemo(() => {
    const q = search.trim().toUpperCase();
    return [...items.values()]
      .filter((a) => !hidden.has(a.call) && (band === '' || a.band === band) && (!onlyCq || a.cq) && (q === '' || a.call.includes(q) || (a.country ?? '').toUpperCase().includes(q)))
      .sort((a, b) => b.timeMs - a.timeMs);
  }, [items, band, onlyCq, search, hidden]);
  const bands = useMemo(() => [...new Set([...items.values()].map((a) => a.band).filter((b): b is string => !!b))].sort(), [items]);
  const counts = useMemo(() => {
    const c = new Map<AlertKind, number>();
    for (const a of items.values()) for (const k of a.kinds) c.set(k, (c.get(k) ?? 0) + 1);
    return c;
  }, [items]);
  const anim = prefs.anim && visible;
  // governa l'opzione «Animazioni» di Lorenzo: il «riduci movimento» del sistema spesso e' attivo senza saperlo (desktop remoto, VPN, risparmio
  // energetico) e fermava il fascio del radar e tutto il resto
  const canvasAnim = anim;
  const sel = selected ? (items.get(selected) ?? null) : null;

  const addWanted = async (call: string) => {
    if (demo) return;
    try {
      const { config } = await getWishlist();
      if (!config.calls.includes(call)) await putWishlist({ ...config, enabled: true, calls: [...config.calls, call] });
      void wishlist.refetch();
    } catch {
      // senza permesso o senza motore: niente
    }
  };
  const addTo = (key: 'wanted2' | 'wanted3' | 'ignored', call: string) => {
    if (!prefs[key].includes(call)) setPrefs({ [key]: [...prefs[key], call] });
  };
  // tasti rapidi (Impostazioni > Lorenzo): sulla stazione scelta; non mentre si scrive in un campo
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) return;
      const act = keyAction(e, prefs.keys);
      if (!act) return;
      if (act === 'view') {
        setPrefs({ view: VIEWS[(VIEWS.indexOf(prefs.view) + 1) % VIEWS.length] ?? 'earth' });
        e.preventDefault();
        return;
      }
      const a = selected ? items.get(selected) : undefined;
      if (!a) return;
      e.preventDefault();
      if (act === 'reply') requestReply(a.decodeId);
      else if (act === 'wanted') void addWanted(a.call);
      else if (act === 'hide') setHidden((h) => new Set([...h, a.call]));
      else if (act === 'ignore') addTo('ignored', a.call);
    };
    window.addEventListener('keydown', on);
    return () => window.removeEventListener('keydown', on);
  });
  // la scheda si apre accanto alla tessera cliccata
  const [selY, setSelY] = useState(0);
  const pickCard = (call: string, e: React.MouseEvent) => {
    setSelY(e.clientY / pageZoom());
    setSelected(call);
  };
  // la barra alta va a capo nelle finestre strette: la colonna delle stazioni parte sotto di lei e finisce sopra la barra di stato
  const headRef = useRef<HTMLElement>(null);
  const footRef = useRef<HTMLDivElement>(null);
  const [bars, setBars] = useState({ head: 40, foot: 28 });
  useEffect(() => {
    const ro = new ResizeObserver(() => setBars({ head: headRef.current?.offsetHeight ?? 40, foot: footRef.current?.offsetHeight ?? 28 }));
    if (headRef.current) ro.observe(headRef.current);
    if (footRef.current) ro.observe(footRef.current);
    return () => ro.disconnect();
  });
  const [mapStatus, setMapStatus] = useState({ coord: '', utc: '' });
  const onStatus = useCallback((coord: string, utc: string) => setMapStatus({ coord, utc }), []);
  // H mostra e nasconde i pannelli sovrapposti (non mentre si scrive)
  useEffect(() => {
    const on = (e: KeyboardEvent) => {
      const el = e.target as HTMLElement | null;
      if (el && (el.tagName === 'INPUT' || el.tagName === 'TEXTAREA' || el.tagName === 'SELECT' || el.isContentEditable)) return;
      if (e.ctrlKey || e.altKey || e.metaKey || e.key.toLowerCase() !== 'h') return;
      e.preventDefault();
      setPrefs({ overlays: !prefs.overlays });
    };
    window.addEventListener('keydown', on);
    return () => window.removeEventListener('keydown', on);
  });
  const removeFromLists = (call: string) => setPrefs({ wanted2: prefs.wanted2.filter((c) => c !== call), wanted3: prefs.wanted3.filter((c) => c !== call) });

  const card = (a: AlertItem, inPanel: boolean) => {
    const code = flagCode(a.country ?? undefined);
    const atno = a.kinds.includes('dxcc');
    const snrText = `${a.snr > 0 ? `+${a.snr}` : a.snr} dB`;
    if (prefs.cardSize === 'compact') {
      // tessera di una riga: i dettagli nel suggerimento e nella scheda aperta
      const where = [a.country ?? '—', a.state, a.grid].filter(Boolean).join(' · ');
      const tip = [a.call, where, a.kinds.map((k) => t(kindLabel(k))).join(', '), `${snrText} · DT ${a.dt.toFixed(1)} · ${utcTime(a.timeMs)}`, `${a.band ?? '—'} ${a.mode} · ${(a.freqHz / 1000).toFixed(1)} kHz`].filter(Boolean).join('\n');
      return (
        <li
          key={a.call}
          title={tip}
          className={`lor-card lor-card--mini${fresh.has(a.call) ? ' lor-card--new' : ''}${RARE.has(a.top) ? ' lor-card--rare' : ''}${atno ? ' lor-card--atno' : ''}${a.call === selected ? ' lor-card--sel' : ''}${a.kinds.length === 0 ? ' lor-card--plain' : ''}${dtOut(a.dt, prefs.dtMax) ? ' lor-card--dtout' : ''}`}
          style={{ '--k': a.kinds.length > 0 ? colors[a.top] : 'var(--border)' } as React.CSSProperties}
          onClick={(e) => pickCard(a.call, e)}
          onDoubleClick={() => requestReply(a.decodeId)}
          onContextMenu={(e) => {
            e.preventDefault();
            setMenu({ call: a.call, x: e.clientX, y: e.clientY });
          }}
        >
          <span className="lor-dot" aria-hidden="true" />
          <span className="lor-call">{a.call}</span>
          <span className="lor-snr">{a.snr > 0 ? `+${a.snr}` : a.snr}</span>
        </li>
      );
    }
    const compact = inPanel && prefs.cardSize === 'normal';
    return (
      <li
        key={a.call}
        className={`lor-card${compact ? ' lor-card--tile' : ''}${fresh.has(a.call) ? ' lor-card--new' : ''}${RARE.has(a.top) ? ' lor-card--rare' : ''}${atno ? ' lor-card--atno' : ''}${a.call === selected ? ' lor-card--sel' : ''}${a.kinds.length === 0 ? ' lor-card--plain' : ''}`}
        style={{ '--k': a.kinds.length > 0 ? colors[a.top] : 'var(--border)' } as React.CSSProperties}
        onClick={(e) => pickCard(a.call, e)}
        onDoubleClick={() => requestReply(a.decodeId)}
        onContextMenu={(e) => {
          e.preventDefault();
          setMenu({ call: a.call, x: e.clientX, y: e.clientY });
        }}
      >
        <span className="lor-flag">{code ? <span className={`fi fi-${code}`} aria-hidden="true" /> : null}</span>
        <span className="lor-main">
          <span className="lor-call">{a.call}</span>
          <span className="lor-country">
            {a.country ?? '—'}
            {a.state ? ` · ${a.state}` : ''}
            {a.grid ? ` · ${a.grid}` : ''}
          </span>
          <span className="lor-kinds">
            {a.kinds.map((k) => (
              <span key={k} className="lor-tag" style={{ '--k': colors[k] } as React.CSSProperties}>
                {t(kindLabel(k))}
              </span>
            ))}
            {a.lotw ? (
              <span className="lor-tag lor-tag--lotw" title={t('tip.lor.lotw', { date: a.lotw })}>
                {t('lor.lotw')}
              </span>
            ) : null}
          </span>
        </span>
        {compact ? (
          <span className="lor-data lor-data--tile">
            <span className="lor-snr">{a.snr > 0 ? `+${a.snr}` : a.snr} dB</span>
            <span className={dtOut(a.dt, prefs.dtMax) ? 'lor-dt lor-dt--out' : 'lor-dt'} title={t('tip.lor.dt', { max: prefs.dtMax.toFixed(1) })}>DT {a.dt.toFixed(1)}</span>
            <span>{utcTime(a.timeMs).slice(0, 5)}</span>
          </span>
        ) : (
          <>
            <span className="lor-data">
              <span className="lor-snr">{a.snr > 0 ? `+${a.snr}` : a.snr} dB</span>
              <span>{utcTime(a.timeMs)}</span>
              <span className={dtOut(a.dt, prefs.dtMax) ? 'lor-dt lor-dt--out' : 'lor-dt'} title={t('tip.lor.dt', { max: prefs.dtMax.toFixed(1) })}>DT {a.dt.toFixed(1)}</span>
              <span>
                {a.band ?? '—'} {a.mode}
              </span>
              <span>{(a.freqHz / 1000).toFixed(1)} kHz</span>
            </span>
            <span className="lor-actions">
              <button type="button" className="lor-btn lor-btn--go" title={t('tip.lor.reply')} onClick={(e) => { e.stopPropagation(); requestReply(a.decodeId); }}>
                {t('lor.reply')}
              </button>
              <button type="button" className="lor-btn" title={t('tip.lor.more')} aria-label={t('tip.lor.more')} onClick={(e) => { e.stopPropagation(); setMenu({ call: a.call, x: e.clientX, y: e.clientY }); }}>
                ⋯
              </button>
            </span>
          </>
        )}
      </li>
    );
  };

  const panels = prefs.panels;
  const compact = panels.length > 1;

  const summaryKinds = ALERT_KINDS.filter((k) => (session.get(k) ?? 0) > 0);
  const view = prefs.view === 'earth' ? (
    <EarthView items={shown} fresh={fresh} where={where} home={home} selected={selected} colors={colors} animate={canvasAnim} noGridLabel={t('lor.noGrid')} grid={prefs.grid} fitLabel={t('lor.fit')} onPick={setSelected} onStatus={onStatus} />
  ) : prefs.view === 'radar' ? (
    <RadarView items={shown} where={where} home={home} colors={colors} animate={canvasAnim} selected={selected} onPick={setSelected} />
  ) : (
    <BoardView
      stats={stats}
      items={shown}
      session={session}
      colors={colors}
      labels={{
        dxcc: 'DXCC',
        waz: 'WAZ',
        itu: 'ITU',
        was: 'WAS',
        ve: t('lor.b.ve'),
        grids: t('lor.b.grids'),
        qsos: t('lor.b.qsos'),
        session: t('lor.b.session'),
        bandDxcc: t('lor.b.bandDxcc'),
        stations: t('lor.stations'),
        kind: (k) => t(kindLabel(k)),
        noStats: t('lor.b.noStats'),
      }}
    />
  );

  // la vista riempie tutta la finestra; barra alta, pannelli delle stazioni e barra di stato galleggiano sopra, traslucidi
  return (
    <div className={`lor lor--float lor--side-${prefs.side}${prefs.overlays ? '' : ' lor--bare'}${anim ? ' lor--anim' : ''}`} style={{ '--lor-head-h': `${bars.head}px`, '--lor-foot-h': `${bars.foot}px` } as React.CSSProperties} onClick={() => setMenu(null)}>
      <section className="lor-stage">{view}</section>
      <header ref={headRef} className="lor-head lor-glass" data-tauri-drag-region>
        {/* la finestra non ha cornice: si sposta da questa maniglia e da ogni scritta della barra (in Tauri l'aggancio vale solo sull'elemento
            che ha l'attributo, non sui suoi figli: ogni pezzo lo porta) */}
        <span className="lor-grip" aria-hidden="true" data-tauri-drag-region title={t('win.dragWindow')}>
          ⠿
        </span>
        <span className="lor-logo" aria-hidden="true" data-tauri-drag-region />
        <span className="lor-brand" data-tauri-drag-region>
          <h1 className="lor-title" data-tauri-drag-region>{t('lor.title')}</h1>
          <span className="lor-sub" data-tauri-drag-region>Ham Radio Alert</span>
        </span>
        <span className="lor-stat" data-tauri-drag-region>
          <b data-tauri-drag-region>{[...items.values()].filter((a) => a.kinds.length > 0).length}</b> {t('lor.stations')}
        </span>
        <span className="lor-stat lor-stat--dx" data-tauri-drag-region>
          <b data-tauri-drag-region>{(session.get('dxcc') ?? 0) + (session.get('dxccBand') ?? 0)}</b> {t('lor.newDxcc')}
        </span>
        <nav className="lor-views" aria-label={t('lor.views')}>
          {VIEWS.map((v) => (
            <button key={v} type="button" className={`lor-view${prefs.view === v ? ' lor-view--on' : ''}`} aria-pressed={prefs.view === v} onClick={() => setPrefs({ view: v })}>
              {t(viewLabel(v))}
            </button>
          ))}
        </nav>
        {prefs.overlays ? (
          <>
            <details className="lor-drop lor-summary" onToggle={clampDrop}>
              <summary title={t('tip.lor.summary')}>
                {t('lor.summary')} {summaryKinds.length > 0 ? <span className="lor-count">{summaryKinds.reduce((n, k) => n + (session.get(k) ?? 0), 0)}</span> : null}
              </summary>
              <div className="lor-drop-body lor-glass lor-chips" role="group" aria-label={t('lor.summary')}>
                {summaryKinds.length === 0 ? <span className="lor-summary-empty">{t('lor.summaryEmpty')}</span> : null}
                {summaryKinds.map((k) => (
                  <button
                    key={k}
                    type="button"
                    className={`lor-chip lor-chip-btn lor-sum${focusKind === k ? ' lor-chip--on' : ''}`}
                    style={{ '--k': colors[k] } as React.CSSProperties}
                    aria-pressed={focusKind === k}
                    title={t('tip.lor.summary')}
                    onClick={() => setFocusKind((f) => (f === k ? null : k))}
                  >
                    {t(kindLabel(k))} <span className="lor-count">{session.get(k)}</span>
                  </button>
                ))}
              </div>
            </details>
            <details className="lor-drop lor-types" onToggle={clampDrop}>
              <summary>{t('lor.types')}</summary>
              <div className="lor-drop-body lor-glass lor-chips" role="group">
                {ALERT_KINDS.map((k) => (
                  <span key={k} className={`lor-chip${prefs.rules[k].show ? ' lor-chip--on' : ''}`} style={{ '--k': colors[k] } as React.CSSProperties}>
                    <input
                      type="color"
                      className="lor-swatch"
                      aria-label={`${t(kindLabel(k))} - ${t('lor.color')}`}
                      title={t('lor.color')}
                      value={kindHex(prefs, k)}
                      onChange={(e) => setPrefs({ colors: { ...prefs.colors, [k]: e.target.value } })}
                    />
                    <button type="button" className="lor-chip-btn" aria-pressed={prefs.rules[k].show} title={t('tip.lor.typeToggle')} onClick={() => setRule(k, { show: !prefs.rules[k].show })}>
                      {t(kindLabel(k))}
                      {counts.get(k) ? <span className="lor-count">{counts.get(k)}</span> : null}
                    </button>
                  </span>
                ))}
              </div>
            </details>
            <select className="lor-band-sel" value={band} onChange={(e) => setBand(e.target.value)} aria-label={t('lor.allBands')}>
              <option value="">{t('lor.allBands')}</option>
              {bands.map((b) => (
                <option key={b} value={b}>
                  {b}
                </option>
              ))}
            </select>
            <label className="lor-check">
              <input type="checkbox" checked={onlyCq} onChange={(e) => setOnlyCq(e.target.checked)} /> {t('lor.onlyCq')}
            </label>
            <input className="lor-search" type="search" value={search} placeholder={t('lor.search')} aria-label={t('lor.search')} onChange={(e) => setSearch(e.target.value)} />
          </>
        ) : null}
        <span className="lor-head-end">
          <button type="button" className={`lor-stat lor-away${prefs.away ? ' lor-away--on' : ''}`} aria-pressed={prefs.away} title={t('tip.lor.away')} onClick={() => setPrefs({ away: !prefs.away })}>
            {t('lor.away')}
          </button>
          <span className="lor-band">
            {bandOf(dialHz) ?? '—'} · {mode || '—'}
          </span>
          <button type="button" className="lor-btn" aria-pressed={prefs.overlays} title={t('tip.lor.overlays')} onClick={() => setPrefs({ overlays: !prefs.overlays })}>
            {t('lor.overlays')}
          </button>
          {demo ? null : (
            <button type="button" className="lor-btn lor-close" aria-label={t('lor.close')} title={t('lor.close')} onClick={closeLorenzoWindow}>
              ×
            </button>
          )}
        </span>
      </header>
      {prefs.overlays ? (
        <aside className="lor-side lor-glass">
          <div className="lor-panels" style={{ '--n': panels.length } as React.CSSProperties}>
            {panels.map((p, i) => {
              const rows = p === 'alerts' ? shown : everyone.filter((a) => panelFilter(p, a, myContinent) && (!focusKind || a.kinds.includes(focusKind)));
              return (
                <section key={`${p}-${i}`} className="lor-panel">
                  <h2 className="lor-panel-title">
                    {t(panelLabel(p))} <span>{rows.length}</span>
                  </h2>
                  <ul className={`lor-list${prefs.cardSize === 'compact' ? ' lor-list--tiles' : ''}`}>
                    {rows.length === 0 ? <li className="lor-empty">{t('lor.empty')}</li> : null}
                    {rows.map((a) => card(a, compact))}
                  </ul>
                </section>
              );
            })}
          </div>
        </aside>
      ) : null}
      {sel ? (
        <div className="lor-pop" style={{ '--y': `${selY}px` } as React.CSSProperties}>
          <Detail item={sel} lookup={prefs.lookup && !demo} demoQsos={demo?.qsos} colors={colors} macros={prefs.macros} onClose={() => setSelected(null)} />
        </div>
      ) : null}
      <div ref={footRef} className="lor-foot-wrap">{demo ? null : <ActivityBar items={items} dtMax={prefs.dtMax} band={bandOf(dialHz)} coord={mapStatus.coord} utc={mapStatus.utc} />}</div>
      {menu ? (
        <div className="lor-menu" role="menu" style={{ left: menu.x / pageZoom(), top: menu.y / pageZoom() }} onClick={(e) => e.stopPropagation()}>
          <button type="button" role="menuitem" onClick={() => { requestReply(items.get(menu.call)?.decodeId ?? -1); setMenu(null); }}>{t('lor.reply')}</button>
          <button type="button" role="menuitem" onClick={() => { void addWanted(menu.call); setMenu(null); }}>{t('lor.m.wanted1')}</button>
          <button type="button" role="menuitem" onClick={() => { addTo('wanted2', menu.call); setMenu(null); }}>{t('lor.m.wanted2')}</button>
          <button type="button" role="menuitem" onClick={() => { addTo('wanted3', menu.call); setMenu(null); }}>{t('lor.m.wanted3')}</button>
          <button type="button" role="menuitem" onClick={() => { removeFromLists(menu.call); setMenu(null); }}>{t('lor.m.unlist')}</button>
          <button type="button" role="menuitem" onClick={() => { setHidden((h) => new Set([...h, menu.call])); setMenu(null); }}>{t('lor.m.hideNow')}</button>
          <button type="button" role="menuitem" onClick={() => { addTo('ignored', menu.call); setMenu(null); }}>{t('lor.m.ignore')}</button>
        </div>
      ) : null}
    </div>
  );
}

/** Una riga della tabella lavorato/confermato per banda. */
function BandRow({ label, table }: { label: string; table: Record<string, BandCell> }) {
  return (
    <tr>
      <th scope="row">{label}</th>
      {TABLE_BANDS.map((b) => {
        const c = table[b];
        return (
          <td key={b} className={c ? (c.confirmed ? 'lor-bt--conf' : 'lor-bt--work') : ''} title={c ? c.modes.join(' ') : ''}>
            {c ? (c.confirmed ? 'C' : 'W') : ''}
          </td>
        );
      })}
    </tr>
  );
}

/**
 * La scheda della stazione scelta: dati del decode; con la ricerca accesa nome, citta' e QSL (QRZ.com, HamQTH); la tabella lavorato/confermato
 * per banda per nominativo, paese e stato USA dal log di Aurora; la storia dei QSO e dei decode con il nominativo.
 */
function Detail({ item, lookup, demoQsos, colors, macros, onClose }: { item: AlertItem; lookup: boolean; demoQsos?: LogQso[]; colors: Record<AlertKind, string>; macros: readonly string[]; onClose(): void }) {
  const [macroSent, setMacroSent] = useState<string | null>(null);
  const t = useT();
  const [tab, setTab] = useState<'info' | 'qsos' | 'decodes'>('info');
  const info = useQuery({ queryKey: ['callsign', item.call], queryFn: () => getCallsign(item.call), enabled: lookup, retry: false, staleTime: 3_600_000 });
  const log = useQuery({ queryKey: ['log-qsos-lorenzo'], queryFn: getLogQsos, enabled: !demoQsos, retry: false, staleTime: 300_000 });
  const hist = useQuery({
    queryKey: ['history-lorenzo', item.call],
    queryFn: () => getHistory({ q: item.call, band: '', mode: '', period: '7d' }, 0, 30),
    enabled: !demoQsos && tab === 'decodes',
    retry: false,
  });
  const qsos = demoQsos ?? log.data?.qsos ?? [];
  const p = info.data?.person ?? null;
  // lo stato lo dice il motore (log, Alaska/Hawaii, prefisso canadese); altrimenti la ricerca online
  const state = item.state ?? (p?.state?.trim().toUpperCase() || null);
  const byCall = qsos.filter((q) => q.call.toUpperCase() === item.call);
  const byCountry = item.country ? qsos.filter((q) => q.country.toLowerCase() === item.country?.toLowerCase()) : [];
  const byState = state ? qsos.filter((q) => (q.state ?? '').toUpperCase() === state && q.country.toLowerCase() === (item.country ?? '').toLowerCase()) : [];
  const yes = (v: boolean | null | undefined) => (v === true ? '✓' : v === false ? '—' : '?');
  return (
    <div className="lor-detail" style={{ '--k': item.kinds.length > 0 ? colors[item.top] : 'var(--border)' } as React.CSSProperties} onClick={(e) => e.stopPropagation()}>
      <button type="button" className="lor-detail-x" aria-label={t('lor.close')} onClick={onClose}>
        ×
      </button>
      <span className="lor-call">{item.call}</span>
      <nav className="lor-detail-tabs">
        {(['info', 'qsos', 'decodes'] as const).map((x) => (
          <button key={x} type="button" className={`lor-view${tab === x ? ' lor-view--on' : ''}`} aria-pressed={tab === x} onClick={() => setTab(x)}>
            {t(`lor.d.${x}` as Key)}
          </button>
        ))}
      </nav>
      {tab === 'info' ? (
        <>
          {p ? <span className="lor-detail-name">{[p.fname, p.name].filter(Boolean).join(' ')}</span> : null}
          <span className="lor-country">{[p?.city, state, item.country].filter(Boolean).join(' · ') || '—'}</span>
          <span className="lor-detail-row">
            {item.grid ?? '—'} · {item.continent ?? '—'} · {item.snr} dB
          </span>
          {p ? (
            <span className="lor-detail-row">
              LoTW {yes(p.lotw)} · eQSL {yes(p.eqsl)}
              {p.qsl_via ? ` · via ${p.qsl_via}` : ''}
            </span>
          ) : null}
          <table className="lor-bt">
            <thead>
              <tr>
                <th />
                {TABLE_BANDS.map((b) => (
                  <th key={b}>{b.replace('m', '')}</th>
                ))}
              </tr>
            </thead>
            <tbody>
              <BandRow label={item.call} table={bandTable(byCall)} />
              {item.country ? <BandRow label="DXCC" table={bandTable(byCountry)} /> : null}
              {state ? <BandRow label={state} table={bandTable(byState)} /> : null}
            </tbody>
          </table>
          <span className="lor-detail-note">{t('lor.d.legend')}</span>
          {macros.length > 0 ? (
            <span className="lor-macros" title={t('tip.lor.macro')}>
              {macros.map((m) => {
                const text = expandMacro(m, item.call);
                const ok = validFreeText(text);
                return (
                  <button
                    key={m}
                    type="button"
                    className="lor-btn"
                    disabled={!ok || !!demoQsos}
                    title={ok ? t('tip.lor.macro') : t('tip.lor.macroBad')}
                    onClick={() => {
                      // solo nel campo del testo libero (Tx5): la trasmissione resta all'operatore, dalla finestra principale
                      void postFreeText(text, false).then(() => setMacroSent(text)).catch(() => setMacroSent(null));
                    }}
                  >
                    {text}
                  </button>
                );
              })}
            </span>
          ) : null}
          {macroSent ? <span className="lor-detail-note">{t('lor.macroReady', { text: macroSent })}</span> : null}
          {lookup && info.data?.lookup === 'off' ? <span className="lor-detail-note">{t('lor.lookupOff')}</span> : null}
        </>
      ) : tab === 'qsos' ? (
        <ul className="lor-hist">
          {byCall.length === 0 ? <li>{t('lor.neverQso')}</li> : null}
          {byCall.slice(0, 30).map((q) => (
            <li key={q.id}>
              {q.date} {q.time.slice(0, 5)} · {q.band} {q.mode} · {q.rst_sent}/{q.rst_rcvd}
              {q.confirmed ? ' · ✓' : ''}
            </li>
          ))}
        </ul>
      ) : (
        <ul className="lor-hist">
          {(hist.data?.rows ?? []).length === 0 ? <li>{t('lor.d.noDecodes')}</li> : null}
          {(hist.data?.rows ?? []).map((r) => (
            <li key={r.id}>
              {new Date(r.ts_ms).toISOString().slice(5, 16).replace('T', ' ')} · {r.band ?? ''} {r.mode} · {r.snr} dB · {r.text}
            </li>
          ))}
        </ul>
      )}
      <button type="button" className="lor-btn lor-btn--go" title={t('tip.lor.reply')} onClick={() => requestReply(item.decodeId)}>
        {t('lor.reply')}
      </button>
    </div>
  );
}
