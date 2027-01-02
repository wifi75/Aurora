import { foxCalls, lineSender } from '../lib/fox';
import { periodSecs } from '../lib/period';
import { Fragment, memo, useCallback, useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { getDxcc } from '../api/client';
import type { DecodedMessage, DecodeTag } from '../api/schemas';
import { useT, type Key } from '../i18n';
import { flagCode } from '../lib/flags';
import { formatAge, formatClock } from '../lib/format';
import { bearingDeg, distanceKm, gridCenter, gridOfMessage } from '../lib/geo';
import { isCq, isFilterHighlight, lastQsoYear, useFilters } from '../lib/filters';
import { nextSort, readSort, saveSort, sortDecodes, type SortCol, type SortState } from '../lib/sortRows';
import { browserStorage } from '../lib/theme';
import { useNotifyView, workedLook } from '../lib/notifyView';
import { lotwDateToShow, useLotwView } from '../lib/lotw';
import { useNotify } from '../lib/notify';
import { isAnswerToMyCall, isOngoingDxReply, transmittedTo } from '../lib/answered';
import { isCallToMe, isClosingMessage } from '../lib/mycall';
import { useStation, type CallHighlight } from '../state/station';
import { contrastRatio } from '../lib/politicalMap';
import { senderOf, wishReason } from '../lib/wishlist';
import { useWishlist } from '../state/wishlist';
import { GAP_CSS, formatDistance, usePrefs } from '../lib/prefs';
import { CallsignTip, prefetchCallsigns } from './CallsignTip';
import { CallMenu, callMenuAt, type CallMenuState } from './CallMenu';
import { cleanCall } from '../lib/callsignPage';
import { ColumnsMenu, MovableColGroup, MovableTh, useMovableColumns } from './MovableColumns';
import { parseSpecialCq } from '../lib/specialCq';
import { useSpecialCq } from '../lib/specialCqPrefs';
import { spotFor, usePotaSpots } from '../lib/potaSpots';
import '../styles/decode-grid.css';

/** Il testo della riga divisoria fra i periodi: ora, poi la data UTC e la banda, quando la decodifica le conosce (#258). */
function gapLabel(d: { time_ms: number; date?: string; band?: string }, sep: string): string {
  return [formatClock(d.time_ms), d.date, d.band].filter(Boolean).join(sep);
}

/** Etichetta e colore di ogni tipo di messaggio; il CQ semplice ha solo il colore. */
const BADGES: Partial<Record<DecodeTag, { label: Key; color: string }>> = {
  new_dxcc: { label: 'tag.new_dxcc', color: 'new-dxcc' },
  new_dxcc_band: { label: 'tag.new_dxcc_band', color: 'new-dxcc-band' },
  new_zone: { label: 'tag.new_zone', color: 'new-zone' },
  new_zone_band: { label: 'tag.new_zone_band', color: 'new-zone-band' },
  new_itu: { label: 'tag.new_itu', color: 'new-itu' },
  new_itu_band: { label: 'tag.new_itu_band', color: 'new-itu-band' },
  new_grid: { label: 'tag.new_grid', color: 'new-grid' },
  new_grid_band: { label: 'tag.new_grid_band', color: 'new-grid-band' },
  new_px: { label: 'tag.new_px', color: 'new-px' },
  new_px_band: { label: 'tag.new_px_band', color: 'new-px-band' },
  new_call: { label: 'tag.new_call', color: 'new-call' },
  new_call_band: { label: 'tag.new_call_band', color: 'new-call-band' },
  worked_call: { label: 'tag.worked_call', color: 'worked-call' },
  auto: { label: 'tag.auto', color: 'auto' },
};

/** Colore della barra accanto al messaggio: quello dell'etichetta, o dei CQ. */
function accentOf(tag: DecodeTag | null | undefined): string | null {
  if (tag === 'cq') return 'cq';
  return tag ? (BADGES[tag]?.color ?? null) : null;
}

function namesCall(text: string, call: string): boolean {
  const wanted = call.trim().toUpperCase();
  return wanted !== '' && text.toUpperCase().split(/\s+/).includes(wanted);
}

/** I nominativi nelle parole di un messaggio, senza le parentesi angolari dei nominativi composti (`<PJ4/K1ABC>`). */
function callWords(text: string): string[] {
  return text.toUpperCase().split(/\s+/).map((w) => w.replace(/^<|>$/g, ''));
}

/** Il colore chiesto via UDP per una riga: il primo nominativo evidenziato nel messaggio; con «solo l'ultima» solo la riga piu' recente che lo nomina. */
export function highlightOf(text: string, id: number, highlights: Record<string, CallHighlight>, newest: Map<string, number>): CallHighlight | null {
  for (const word of callWords(text)) {
    const h = highlights[word];
    if (!h) continue;
    if (h.lastOnly && newest.get(word) !== id) continue;
    return h;
  }
  return null;
}

/**
 * Il colore del testo di una riga evidenziata da un programma collegato: quello chiesto, se si legge sullo sfondo chiesto; altrimenti nero o
 * bianco secondo lo sfondo (un fondo chiaro senza colore del testo, nel tema scuro, rendeva la riga illeggibile).
 */
export function highlightInk(h: CallHighlight): string | null {
  if (!h.background) return h.foreground;
  if (h.foreground && contrastRatio(h.foreground, h.background) >= 4.5) return h.foreground;
  return contrastRatio('#000000', h.background) >= contrastRatio('#ffffff', h.background) ? '#000000' : '#ffffff';
}

/** Il testo del messaggio, con il nominativo chiamato e il suo locatore (se si evidenziano) in rilievo. */
/** Il tooltip della riga: lo stato della stazione e, sotto, il suggerimento del tasto destro. */
function rowTitle(state: string | undefined, hint: string | undefined): string | undefined {
  if (state && hint) return `${state}\n${hint}`;
  return state ?? hint;
}

/** Chi trasmette usa LoTW: la barra colorata sotto il suo nominativo; la data dell'ultimo invio la dice il riquadro del nominativo. */
export interface LotwMark {
  /** La data dell'ultimo invio, mostrata nel riquadro del nominativo (una volta sola: niente fumetto del browser). */
  date: string;
  color: string;
}

function highlightCall(text: string, call: string, grid: string, answered?: { call: string; title: string }, sender = '', lotw?: LotwMark): ReactNode {
  const wanted = call.trim().toUpperCase();
  const answeredCall = answered?.call.trim().toUpperCase() ?? '';
  const wantedGrid = grid.trim().toUpperCase().slice(0, 4);
  // chi trasmette, in grassetto dentro il messaggio (l'ordine resta quello di FT8): si trova subito un nominativo (Luc ON7AVL, 2026-11-10)
  const from = sender.trim().toUpperCase();
  if (wanted === '' && wantedGrid.length < 4 && answeredCall === '' && from === '') return text;
  return text.split(/(\s+)/).map((part, i) => {
    const up = part.toUpperCase();
    // chi mi ha risposto: etichetta viola con il suo tooltip (vale anche se non e' la stazione DX in corso)
    if (answeredCall !== '' && up === answeredCall) {
      return (
        <mark key={i} className="dx-call dx-call--answered" title={answered?.title}>
          {part}
        </mark>
      );
    }
    if (wanted !== '' && up === wanted) {
      return (
        <mark key={i} className="dx-call">
          {part}
        </mark>
      );
    }
    if (wantedGrid.length === 4 && up.slice(0, 4) === wantedGrid && /^[A-R]{2}\d{2}([A-X]{2})?$/.test(up)) {
      return (
        <mark key={i} className="dx-call dx-grid">
          {part}
        </mark>
      );
    }
    if (from !== '' && up.replace(/[<>]/g, '') === from) {
      return (
        <b key={i} className={lotw ? 'decode-sender decode-sender--lotw' : 'decode-sender'} style={lotw ? { textDecorationColor: lotw.color } : undefined}>
          {part}
        </b>
      );
    }
    return part;
  });
}

/**
 * Il locatore di ogni stazione visto in un messaggio precedente: «JA2ORW S21BDK +07» non ha il locatore, ma S21BDK l'aveva mandato
 * nel suo CQ. Si ricorda per tutta la sessione (al massimo 5000 stazioni, le piu' vecchie escono).
 */
const KNOWN_GRIDS = new Map<string, string>();
/** I nominativi gia' chiesti al file dei prefissi (anche se senza risposta): non si richiedono. */
const DXCC_ASKED = new Set<string>();
const KNOWN_MAX = 5000;

export function rememberGrid(call: string, grid: string): void {
  const key = call.toUpperCase();
  KNOWN_GRIDS.delete(key);
  KNOWN_GRIDS.set(key, grid);
  if (KNOWN_GRIDS.size > KNOWN_MAX) {
    const oldest = KNOWN_GRIDS.keys().next().value;
    if (oldest !== undefined) KNOWN_GRIDS.delete(oldest);
  }
}

/** Il locatore della stazione che manda il messaggio: quello nel messaggio o, se manca, quello gia' visto. */
export function gridOfSender(text: string): string | null {
  const call = senderOf(text)?.call;
  const grid = gridOfMessage(text);
  if (grid) {
    if (call) rememberGrid(call, grid);
    return grid;
  }
  return call ? (KNOWN_GRIDS.get(call.toUpperCase()) ?? null) : null;
}

/**
 * Il centro di ogni paese (da cty.dat, per nome del paese), per stimare km e gradi delle stazioni senza locatore (#184, opzione spenta di
 * fabbrica). Si chiede al motore una volta per paese, non per riga.
 */
const COUNTRY_CENTER = new Map<string, { lat: number; lon: number }>();
const CENTER_ASKED = new Set<string>();

export function rememberCountryCenter(country: string | null | undefined, lat: number | undefined, lon: number | undefined): void {
  if (!country || typeof lat !== 'number' || typeof lon !== 'number' || !Number.isFinite(lat) || !Number.isFinite(lon)) return;
  if (lat === 0 && lon === 0) return;
  COUNTRY_CENTER.set(country, { lat, lon });
}

function distanceOf(mine: { lat: number; lon: number }, text: string): number | null {
  const grid = gridOfSender(text);
  const theirs = grid ? gridCenter(grid) : null;
  return theirs ? distanceKm(mine, theirs) : null;
}

/** L'azimut verso la stazione, in gradi, se si conosce il suo locatore. */
function bearingOf(mine: { lat: number; lon: number }, text: string): number | null {
  const grid = gridOfSender(text);
  const theirs = grid ? gridCenter(grid) : null;
  return theirs ? Math.round(bearingDeg(mine, theirs)) % 360 : null;
}

interface Props {
  decodes: DecodedMessage[];
  onReply(decodeId: number): void;
  /** Il proprio locatore, per mostrare la distanza di ogni stazione. */
  myGrid?: string;
  /** Il proprio nominativo: i messaggi rivolti a me si evidenziano forte, come nel vecchio programma. */
  myCall?: string | null;
  /** Stazione che si sta chiamando: la sua riga e il suo nominativo si evidenziano. */
  dxCall?: string | null;
  /** Il locatore di quella stazione: si evidenzia nei messaggi se la scheda Notifiche lo chiede. */
  dxGrid?: string | null;
  /** Testo dello stato vuoto (predefinito: invito all'ascolto). */
  emptyText?: string;
  /** Tasto destro su una stazione: la mette in coda per il prossimo QSO. */
  onQueue?: (id: number) => void;
  /** Telefono: un tocco sulla riga risponde subito (lo stesso del doppio clic sul PC). */
  tapReply?: boolean;
  /** Telefono: il nome del paese anche come suggerimento (la colonna e' stretta). Bandiera e paese seguono comunque le preferenze. */
  forceFlag?: boolean;
  /** Il messaggio piu' recente in fondo: l'elenco scorre verso l'alto. Spento: il piu' recente in cima. */
  newestAtBottom?: boolean;
  /**
   * Righe a griglia con i titoli delle colonne (Ora, dB, DT, Messaggio, Paese) che si spostano e si allargano trascinandoli, come nel
   * DX Cluster; ordine e larghezze restano sotto questa chiave. Senza, l'elenco di sempre (le etichette e la frequenza ci sono solo li').
   */
  columnsKey?: string;
  /** A griglia anche le colonne della frequenza audio e dell'etichetta (novita', in coda, FOX): Attivita' di banda. */
  allColumns?: boolean;
  /** Senza distanza e azimut (la Finestra RX: poco spazio, servono i messaggi). */
  noDistance?: boolean;
  /** Solo Finestra RX (#173): durante il QSO restano anche i messaggi della stazione chiamata non rivolti a me. Altrove una sua riga basta. */
  keepDxToOthers?: boolean;
}

/** Le colonne dell'elenco a griglia (Finestra RX), nell'ordine di partenza. */
export const DECODE_COLUMNS = ['time', 'snr', 'dt', 'freq', 'msg', 'country', 'tag'] as const;
export type DecodeCol = (typeof DECODE_COLUMNS)[number];
/**
 * Larghezze di partenza in em. Il messaggio prende lo spazio che avanza (14,5 em e' il suo minimo): i messaggi Fox/Hound lunghi
 * («A RR73; B <FOX> -08») non si tagliano piu' lasciando spazio vuoto nel paese; il paese ha posto per bandierina, nome e distanza.
 */
const DECODE_EM: Record<DecodeCol, number> = { time: 5.8, snr: 3, dt: 3, freq: 3.6, msg: 14.5, country: 11, tag: 6.5 };

/** Righe disegnate al primo colpo; le altre al giro dopo. */
const FIRST_ROWS = 40;

/** Un solo orologio per tutte le celle dell'eta': ogni secondo (finestra visibile) si scrive il testo direttamente nelle celle, senza
 *  ridisegnare l'elenco (ridisegnarlo ogni secondo faceva lampeggiare la pagina e chiudeva il suggerimento). */
const ageCells = new Map<HTMLElement, number>();
let ageTimer: number | undefined;
function writeAge(el: HTMLElement, time: number): void {
  const [value = '', unit = ''] = formatAge(time).split(' ', 2);
  const n = el.firstElementChild;
  const u = el.lastElementChild;
  if (n && n.textContent !== value) n.textContent = value;
  if (u && u.textContent !== unit) u.textContent = unit;
}
function watchAge(el: HTMLElement, time: number): () => void {
  ageCells.set(el, time);
  writeAge(el, time);
  ageTimer ??= window.setInterval(() => {
    if (document.visibilityState === 'visible') ageCells.forEach((t, cell) => writeAge(cell, t));
  }, 1000);
  return () => {
    ageCells.delete(el);
    if (ageCells.size === 0 && ageTimer !== undefined) {
      window.clearInterval(ageTimer);
      ageTimer = undefined;
    }
  };
}

/** L'eta' del messaggio al posto dell'ora: numero allineato a destra e unita' a sinistra in colonne fisse, cosi' «6 s» e «1 min» stanno in
 *  colonna; il suggerimento (fisso, cosi' resta aperto) spiega cos'e' e dice l'ora UTC di arrivo. */
function AgeCell({ time, shownAt }: { time: number; shownAt: number }) {
  const t = useT();
  const ref = useRef<HTMLSpanElement>(null);
  useEffect(() => (ref.current ? watchAge(ref.current, shownAt) : undefined), [shownAt]);
  const [value = '', unit = ''] = formatAge(shownAt).split(' ', 2);
  return (
    <span ref={ref} className="c-time c-age num muted" title={t('tip.row.age', { utc: formatClock(time) })}>
      <span className="c-age-n">{value}</span>
      <span className="c-age-u">{unit}</span>
    </span>
  );
}
function DecodeListView({ decodes, onReply, onQueue, myGrid, myCall, dxCall, dxGrid, emptyText, tapReply = false, forceFlag = false, newestAtBottom = false, columnsKey, allColumns = false, noDistance = false, keepDxToOthers = false }: Props) {
  const [firstPaint, setFirstPaint] = useState(true);
  useEffect(() => {
    const id = window.setTimeout(() => setFirstPaint(false), 60);
    return () => window.clearTimeout(id);
  }, []);
  // telefono: un tocco chiama la stazione; un secondo tocco sulla stessa riga subito dopo (o un doppio tocco) non richiama,
  // altrimenti la sequenza ripartiva a ogni richiesta e la trasmissione non partiva
  const lastTap = useRef<{ id: number; at: number } | null>(null);
  // se si scorre la lista e poi la si lascia stare per 15 secondi, torna da sola all'ultima stazione ricevuta (in cima, o in fondo se
  // l'ordine e' invertito)
  const backTimer = useRef<number | undefined>(undefined);
  const [listEl, setListEl] = useState<HTMLElement | null>(null);
  const showDt = usePrefs((s) => s.prefs.showDt);
  // ordine per colonna (solo Attivita' di banda): di fabbrica l'ordine di arrivo; la scelta si ricorda per finestra
  const sortable = columnsKey !== undefined && allColumns;
  const [sort, setSort] = useState<SortState | null>(() => (sortable ? readSort(browserStorage(), columnsKey) : null));
  const clickSort = (col: SortCol) => {
    const next = nextSort(sort, col);
    setSort(next);
    if (columnsKey !== undefined) saveSort(browserStorage(), columnsKey, next);
  };
  // come il terzo clic sul titolo: di nuovo l'ordine di arrivo
  const resetSort = () => {
    setSort(null);
    if (columnsKey !== undefined) saveSort(browserStorage(), columnsKey, null);
  };
  // con un ordine scelto le righe seguono la colonna dall'alto: «piu' recente in fondo» non vale (ne' per l'ordine ne' per lo scorrimento,
  // altrimenti a ogni periodo la lista saltava in fondo, lontano dalla riga del QSO e dalla coda che restano in cima)
  const sorting = sortable && sort !== null;
  const atBottom = newestAtBottom && !sorting;
  // le colonne a griglia: l'hook si chiama sempre (prima dei return anticipati), si usa solo con `columnsKey`
  const grid = columnsKey !== undefined;
  const cols = useMovableColumns<DecodeCol>({
    storageKey: columnsKey ?? 'aurora.decodes.cols',
    columns: DECODE_COLUMNS,
    defaultEm: DECODE_EM,
    elastic: 'msg',
    // la Finestra RX non ha frequenza ne' etichetta; DT solo se acceso nelle Impostazioni
    hidden: [...(showDt ? [] : (['dt'] as DecodeCol[])), ...(allColumns ? [] : (['freq', 'tag'] as DecodeCol[]))],
    // per adattare la colonna si misurano il suo titolo e le sue celle in tutte le righe
    fitCells: (col) => (listEl ? listEl.querySelectorAll(`.dl-head th[data-col="${col}"], [data-dl-col="${col}"]`) : []),
  });
  // a griglia la riga ferma del QSO deve stare subito sotto i titoli, fermi anch'essi in cima: l'altezza dei titoli va nel CSS
  // (--dl-head-h, decode-grid.css) e si aggiorna se cambia (corpo del carattere, titoli su due righe)
  useEffect(() => {
    if (!grid || !listEl) return;
    const head = listEl.querySelector<HTMLElement>(':scope > .dl-head');
    if (!head) return;
    const write = () => listEl.style.setProperty('--dl-head-h', `${head.getBoundingClientRect().height}px`);
    write();
    if (typeof ResizeObserver === 'undefined') return;
    const observer = new ResizeObserver(write);
    observer.observe(head);
    return () => observer.disconnect();
    // `sorting`: la riga dell'ordine attivo (#150) cambia l'altezza dei titoli, si rimisura anche senza ResizeObserver
  }, [grid, listEl, sorting]);
  // a scorrere puo' essere la lista o il riquadro del pannello che la contiene: si ascoltano entrambi (in cattura, perche' lo
  // scorrimento non risale), e si riporta in cima quello che si e' mosso
  useEffect(() => {
    const list = listEl;
    if (!list) return;
    const invert = () => list.classList.contains('decode-list--bottom');
    // chi scorre davvero: la lista stessa oppure il primo contenitore sopra di lei che ha la barra di scorrimento (pannello, blocco
    // della pagina a blocchi, finestra staccata). Si cerca ogni volta, perche' la disposizione puo' cambiare.
    const scroller = (): HTMLElement | null => {
      for (let el: HTMLElement | null = list; el && el !== document.body; el = el.parentElement) {
        const oy = getComputedStyle(el).overflowY;
        if ((oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 1) return el;
      }
      return null;
    };
    const atNewest = (el: HTMLElement) => (invert() ? el.scrollHeight - el.clientHeight - el.scrollTop < 4 : el.scrollTop < 4);
    // il conto riparte solo quando scorre la persona (rotella, dito, tasti, barra di scorrimento) sopra la lista o il suo contenitore:
    // gli spostamenti fatti dalla lista quando arrivano le stazioni nuove (ogni 15 s) non contano
    const onUser = (e: Event) => {
      const el = scroller();
      if (!el || !(e.target instanceof Node) || !el.contains(e.target)) return;
      window.clearTimeout(backTimer.current);
      backTimer.current = window.setTimeout(() => {
        const now = scroller();
        if (now && !atNewest(now)) now.scrollTop = invert() ? now.scrollHeight : 0;
      }, 15_000);
    };
    const kinds = ['wheel', 'touchmove', 'keydown', 'pointerdown'] as const;
    for (const k of kinds) window.addEventListener(k, onUser, { capture: true, passive: true });
    return () => {
      for (const k of kinds) window.removeEventListener(k, onUser, { capture: true });
      window.clearTimeout(backTimer.current);
    };
  }, [listEl]);
  // la priorita' sono sempre le decodifiche nuove (scelta del proprietario): appena arriva un periodo nuovo la lista torna subito
  // all'ultima decodifica, anche se si stava scorrendo
  // anche le righe Tx (id negativo) e il cambio della frequenza RX (la Finestra RX mostra altre righe) contano: Luc, 2026-11-09, dopo il
  // doppio clic la Finestra RX non scorreva e non si vedeva l'ultima riga
  const newestId = decodes.length === 0 ? null : `${decodes.length}:${decodes[0]?.id ?? ''}:${decodes[decodes.length - 1]?.id ?? ''}`;
  useEffect(() => {
    const list = listEl;
    if (!list || newestId === null) return;
    const bottom = list.classList.contains('decode-list--bottom');
    // dopo che le righe nuove sono disegnate (prima l'altezza era quella vecchia e lo scorrimento si fermava a meta': Luc, 2026-11-10,
    // «la Finestra RX non scorre a ogni ricezione»); due volte, perche' le righe fuori schermo hanno un'altezza stimata
    const scroll = () => {
      for (let el: HTMLElement | null = list; el && el !== document.body; el = el.parentElement) {
        const oy = getComputedStyle(el).overflowY;
        if ((oy === 'auto' || oy === 'scroll') && el.scrollHeight > el.clientHeight + 1) {
          el.scrollTop = bottom ? el.scrollHeight : 0;
          break;
        }
      }
    };
    scroll();
    const a = window.requestAnimationFrame(() => {
      scroll();
      b = window.requestAnimationFrame(scroll);
    });
    let b = 0;
    window.clearTimeout(backTimer.current);
    return () => {
      window.cancelAnimationFrame(a);
      window.cancelAnimationFrame(b);
    };
  }, [newestId, listEl, atBottom]);
  const tapOnce = (id: number) => {
    const now = Date.now();
    if (lastTap.current && lastTap.current.id === id && now - lastTap.current.at < 2000) return;
    lastTap.current = { id, at: now };
    setSelected(id);
    onReply(id);
  };
  const t = useT();
  // in JT65 e JT9 si decodifica a fine minuto: lo si dice invece di lasciare una pagina vuota che sembra rotta
  const mode = useStation((st) => st.status?.mode ?? '');
  const prefs = usePrefs((s) => s.prefs);
  const notify = useNotify((s) => s.notify);
  const wishlist = useWishlist((s) => s.list);
  const view = useNotifyView((s) => s.view);
  const lotwView = useLotwView((s) => s.view);
  // CQ speciali (POTA, SOTA, IOTA, WWFF, QRP; #115): solo con l'opzione accesa nelle Impostazioni, spenta di fabbrica
  const specialPrefs = useSpecialCq((s) => s.prefs);
  const potaByCall = usePotaSpots((s) => s.byCall);
  const lotwMark = (d: DecodedMessage): LotwMark | undefined => {
    const date = d.id < 0 ? null : lotwDateToShow(d.lotw_last_upload, lotwView, new Date());
    return date ? { color: lotwView.color, date } : undefined;
  };
  // nominativi, prefissi e paesi da evidenziare (Impostazioni → Filtri)
  const filters = useFilters((s) => s.filters);
  const look = workedLook(view);
  // i nominativi a cui ho trasmesso da poco: un loro messaggio a me e' una risposta alla mia chiamata
  const txLog = useStation((st) => st.txLog);
  const sentTo = transmittedTo(txLog);
  // le stazioni in coda per il prossimo QSO
  const queueCalls = (useStation((st) => st.status?.queue) ?? []).map((c) => c.toUpperCase());
  // la sigla «in coda» va solo sulla riga piu' recente di ogni stazione in coda, non su tutte le sue righe
  const queueRow = new Map<string, number>();
  for (const d of decodes) {
    const call = d.id >= 0 ? senderOf(d.text)?.call.toUpperCase() : undefined;
    if (call && queueCalls.includes(call) && !queueRow.has(call)) queueRow.set(call, d.id);
  }
  // i colori chiesti dai programmi collegati via UDP: per «solo l'ultima» serve la riga piu' recente di ogni nominativo (l'elenco e' dal piu' recente)
  const highlights = useStation((st) => st.highlights);
  const newestRow = new Map<string, number>();
  if (Object.keys(highlights).length > 0) {
    for (const d of decodes) {
      if (d.id < 0) continue;
      for (const word of callWords(d.text)) if (highlights[word] && !newestRow.has(word)) newestRow.set(word, d.id);
    }
  }
  // i locatori di tutte le righe prima di disegnarle: la riga piu' recente senza locatore usa quello di un CQ piu' vecchio
  for (const d of decodes) if (d.id >= 0) gridOfSender(d.text);
  // il paese di ogni stazione sentita: le nostre righe Tx mostrano quello della stazione chiamata, non il nostro
  const countryOfCall = new Map<string, string>();
  for (const d of decodes) {
    const c = d.id >= 0 && d.country ? senderOf(d.text)?.call.toUpperCase() : undefined;
    if (c && d.country && !countryOfCall.has(c)) countryOfCall.set(c, d.country);
  }
  // le stazioni in Fox/Hound di WSJT-X: nelle righe «A RR73; B <FOX> -08» chi trasmette e' il nominativo tra < >, che il motore non
  // riconosce come mittente (il paese della riga arriva vuoto): il paese si prende dalle sue altre righe o dal file dei prefissi
  const foxSet = foxCalls(decodes);
  const foxOf = (d: DecodedMessage): string | null => {
    if (d.id < 0) return null;
    const s = lineSender(d.text);
    return s !== null && foxSet.has(s) ? s.toUpperCase() : null;
  };
  // le stazioni chiamate (e le Fox) che non sono nell'elenco: il paese si chiede al file dei prefissi del core (una volta per nominativo)
  const [lookedUp, setLookedUp] = useState<Record<string, string>>({});
  const asked = [
    ...decodes.filter((d) => d.id < 0).map((d) => (d.text.split(/\s+/)[0] ?? '').replace(/[<>]/g, '').toUpperCase()),
    ...decodes.filter((d) => !d.country).map(foxOf).filter((c): c is string => c !== null),
  ];
  const missing = [...new Set(asked)].filter(
    (c) => c.length >= 3 && !countryOfCall.has(c) && !(c in lookedUp) && !DXCC_ASKED.has(c),
  );
  useEffect(() => {
    for (const call of missing) {
      DXCC_ASKED.add(call);
      getDxcc(call)
        .then((r) => {
          rememberCountryCenter(r.country, r.lat, r.lon);
          setLookedUp((old) => ({ ...old, [call]: r.country }));
        })
        .catch(() => undefined);
    }
  }, [missing.join(' ')]);
  for (const [c, country] of Object.entries(lookedUp)) if (!countryOfCall.has(c)) countryOfCall.set(c, country);
  const mine = myGrid ? gridCenter(myGrid) : null;
  // stima dal centro del paese (#184): per ogni paese senza centro noto si chiede una volta il nominativo di una sua stazione senza locatore
  const estimate = prefs.estimateFromCountry && !noDistance && mine !== null && (prefs.showDistance || prefs.showAzimuth);
  const [, setCenters] = useState(0);
  const centerAsk = new Map<string, string>();
  if (estimate) {
    for (const d of decodes) {
      const own = d.id < 0;
      const call = own ? (d.text.split(/\s+/)[0] ?? '').replace(/[<>]/g, '').toUpperCase() : (senderOf(d.text)?.call.toUpperCase() ?? '');
      const country = own ? countryOfCall.get(call) : d.country;
      if (!call || !country || COUNTRY_CENTER.has(country) || CENTER_ASKED.has(country) || centerAsk.has(country)) continue;
      const grid = own ? (KNOWN_GRIDS.get(call) ?? null) : gridOfSender(d.text);
      if (!grid) centerAsk.set(country, call);
    }
  }
  const centerKey = [...centerAsk.keys()].join('|');
  useEffect(() => {
    for (const [country, call] of centerAsk) {
      CENTER_ASKED.add(country);
      getDxcc(call)
        .then((r) => {
          rememberCountryCenter(country, r.lat, r.lon);
          setCenters((n) => n + 1);
        })
        .catch(() => undefined);
    }
  }, [centerKey]);
  // un clic seleziona la riga; trasmettere richiede il doppio clic (come nel motore)
  const [selected, setSelected] = useState<number | null>(null);
  // il menu del tasto destro su un nominativo
  const [callMenu, setCallMenu] = useState<CallMenuState | null>(null);
  const closeCallMenu = useCallback(() => setCallMenu(null), []);
  // il periodo della riga mostrata prima: serve alla «riga vuota tra i periodi»
  let previousTime: number | null = null;
  // precaricamento delle informazioni (QRZ.com, HamQTH) di chi trasmette in Attivita' di banda: al passaggio del mouse il riquadro e' gia' pronto
  const senders = tapReply ? '' : [...new Set(decodes.slice(0, 60).map((d) => (d.id < 0 ? '' : (senderOf(d.text)?.call ?? '').toUpperCase())).filter(Boolean))].join(' ');
  useEffect(() => {
    if (senders !== '') prefetchCallsigns(senders.split(' '));
  }, [senders]);
  if (decodes.length === 0) {
    return (
      <section className="decode-list decode-list--empty" aria-label={t('decode.aria')}>
        <p>{emptyText ?? (mode.toUpperCase().startsWith('JT') ? t('decode.emptyJt', { mode }) : t('decode.empty'))}</p>
      </section>
    );
  }
  // QSO in corso: la stazione chiamata compare una volta sola, in cima (in fondo con l'elenco rovesciato) e ferma, con il messaggio piu'
  // recente fra i nostri e i suoi; finche' non risponde e' gialla, quando risponde cambia colore; a QSO concluso (DX libero) torna a scorrere.
  // Solo nella Finestra RX (`keepDxToOthers`) restano in lista anche i suoi messaggi diretti ad altri (#173)
  const dxUp = dxCall?.trim().toUpperCase() ?? '';
  const inQso = (d: DecodedMessage): boolean => {
    if (dxUp === '') return false;
    if (d.id < 0) return (d.text.split(/\s+/)[0] ?? '').replace(/[<>]/g, '').toUpperCase() === dxUp;
    return senderOf(d.text)?.call.toUpperCase() === dxUp;
  };
  const qsoRows = decodes.filter(inQso);
  const calling = qsoRows.some((d) => d.id < 0);
  const pin = calling ? qsoRows.reduce((a, b) => (b.time_ms > a.time_ms || (b.time_ms === a.time_ms && b.id >= 0 && a.id < 0) ? b : a)) : null;
  // a ogni sua risposta cambia colore: rapporto, R+rapporto, chiusura (RRR, RR73, 73)
  const hisLast = calling ? qsoRows.filter((d) => d.id >= 0 && isCallToMe(d.text, myCall)).reduce<DecodedMessage | null>((a, b) => (!a || b.time_ms >= a.time_ms ? b : a), null) : null;
  const hisWord = hisLast ? (hisLast.text.trim().split(/\s+/).pop() ?? '').toUpperCase() : '';
  // «Mostra tutti i messaggi della stazione in QSO» (come WSJT-X, spento di fabbrica): niente riga ferma in cima; tutte le righe del QSO
  // restano dove arrivano e l'evidenziazione (giallo, poi il colore dello stadio) va sulla riga piu' recente della stazione
  const qsoAll = view.qsoAllMessages;
  const hisNewest = calling ? qsoRows.filter((d) => d.id >= 0).reduce<DecodedMessage | null>((a, b) => (!a || b.time_ms >= a.time_ms ? b : a), null) : null;
  const marked = qsoAll ? (calling ? (hisLast ?? hisNewest ?? pin) : null) : pin;
  const stage = !hisLast ? 'call' : /^(RRR|RR73|73)$/.test(hisWord) ? 'end' : /^R[+-]\d+$/.test(hisWord) ? 'roger' : /^[+-]\d+$/.test(hisWord) ? 'report' : 'reply';
  // le stazioni in coda restano ferme subito sotto quella che sto chiamando, nell'ordine della coda: quando la prima va a log esce dalla
  // coda e le altre salgono di un posto
  const queued = queueCalls
    .map((c) => decodes.find((d) => d.id === queueRow.get(c)))
    .filter((d): d is DecodedMessage => !!d && d !== marked && !inQso(d));
  // in cima resta la riga ferma del QSO; delle altre righe del QSO resta in lista solo la sua ultima risposta a me (una basta),
  // altrimenti quando l'ultimo messaggio e' il mio non si capisce piu' se e cosa ha risposto (richiesta del proprietario)
  // le mie trasmissioni del QSO restano invece tutte al loro posto, man mano che partono: prima comparivano solo a QSO finito, quando
  // il DX si liberava (segnalazione #42, 2026-11-13)
  // solo nella Finestra RX (`keepDxToOthers`) restano anche i suoi messaggi non rivolti a me (sta lavorando un'altra stazione): li' la riga
  // del DX appena ricevuta si cancellava a ogni mia chiamata, perche' la mia trasmissione diventava la riga ferma (segnalazione #173);
  // in Attivita' di banda e sul telefono resta la regola di prima (una riga basta)
  // resta pero' sempre anche il suo messaggio piu' recente (CQ o risposta a un altro): se la riga ferma e' la mia chiamata, prima il DX
  // spariva dall'elenco con direzione, distanza, paese ed etichette finche' non rispondeva a me (#193, Pere)
  const restArrival = (qsoAll ? decodes : pin ? decodes.filter((d) => d !== pin && (!inQso(d) || d === hisLast || d === hisNewest || d.id < 0 || (keepDxToOthers && !isCallToMe(d.text, myCall)))) : decodes).filter((d) => !queued.includes(d));
  // con un ordine scelto le righe seguono la colonna (anche le mie trasmissioni); la riga ferma del QSO e la coda restano in cima
  const rest = sorting ? sortDecodes(restArrival, sort) : restArrival;
  const top = pin && !qsoAll ? [pin, ...queued] : queued;
  // l'etichetta piu' recente di ogni stazione che ho chiamato (per la mia riga Tx)
  const lastTagOf = new Map<string, DecodedMessage['tag']>();
  for (const d of decodes) {
    if (d.id < 0 || !d.tag) continue;
    const c = senderOf(d.text)?.call.toUpperCase();
    if (c && !lastTagOf.has(c)) lastTagOf.set(c, d.tag);
  }
  const dxTagFor = (txText: string) => lastTagOf.get((txText.split(/\s+/)[0] ?? '').replace(/[<>]/g, '').toUpperCase()) ?? null;
  // le mie trasmissioni uguali (lo stesso CQ ripetuto ogni periodo) restano una riga sola, la piu' recente, con «×N»; i messaggi
  // diversi (rapporto, RR73...) restano tutti, cosi' il QSO si legge passo per passo (scelta del proprietario: JTDX le mostra tutte)
  // una risposta a me fra due trasmissioni uguali le separa in due gruppi: l'R-18 di prima e quello di dopo la risposta del DX (RRR) non
  // sono la stessa ripetizione, altrimenti l'R-18 delle 07:55:00 spariva e si vedeva solo quello delle 07:55:30, dopo l'RRR delle 07:55:15
  // (segnalazione #92 di EA3CUU)
  const txKey = (d: DecodedMessage) => d.text.trim().replace(/\s+/g, ' ').toUpperCase();
  const rxToMe = decodes.filter((d) => d.id >= 0 && isCallToMe(d.text, myCall)).map((d) => d.time_ms);
  type TxGroup = { newest: DecodedMessage; count: number };
  const txGroupOf = new Map<DecodedMessage, TxGroup>();
  const txOpen = new Map<string, TxGroup>();
  for (const d of decodes.filter((x) => x.id < 0).sort((x, y) => x.time_ms - y.time_ms || y.id - x.id)) {
    const k = txKey(d);
    const cur = txOpen.get(k);
    if (cur && !rxToMe.some((t) => t > cur.newest.time_ms && t < d.time_ms)) {
      cur.count += 1;
      cur.newest = d;
      txGroupOf.set(d, cur);
    } else {
      const g: TxGroup = { newest: d, count: 1 };
      txOpen.set(k, g);
      txGroupOf.set(d, g);
    }
  }
  const txRepeat = (d: DecodedMessage) => (d.id < 0 && !(qsoAll && inQso(d)) ? (txGroupOf.get(d)?.count ?? 1) : 1);
  const shown = (d: DecodedMessage) => d.id >= 0 || d === marked || (qsoAll && inQso(d)) || txGroupOf.get(d)?.newest === d;
  // «Inverti colore» cambia solo i colori; l'ordine lo decide «piu' recente in fondo» (prima il colore invertito spostava anche lo scorrimento)
  const allRows = (atBottom ? [...[...rest].reverse(), ...[...top].reverse()] : [...top, ...rest]).filter(shown);
  // all'apertura della pagina si disegnano subito le righe che si vedono e le altre un attimo dopo: con 200 righe la Stazione
  // impiegava quasi un secondo a comparire tornando dal Contest (2026-11-09)
  const rows = firstPaint ? (atBottom ? allRows.slice(-FIRST_ROWS) : allRows.slice(0, FIRST_ROWS)) : allRows;
  const pinClass = ` decode-row--pin decode-row--pin-${stage}${qsoAll ? ' decode-row--pin-inline' : ''}`;
  // a griglia: le stesse colonne nei titoli (una tabella fissa in alto) e in ogni riga (una griglia CSS); la colonna elastica prende lo
  // spazio che avanza, come nel titolo, cosi' le linee verticali dei titoli e delle righe coincidono
  const gridStyle = grid
    ? ({
        '--dl-cols': cols.visible.map((c) => (cols.elastic && c === cols.elasticCol ? `minmax(${DECODE_EM[c]}em, 1fr)` : `${cols.widthOf(c)}em`)).join(' '),
        '--dl-w': cols.tableStyle.width ?? '100%',
        '--dl-min': cols.tableStyle.minWidth ?? cols.tableStyle.width ?? '0',
      } as CSSProperties)
    : undefined;
  const head = (c: DecodeCol): { label: string; tip?: string } => {
    switch (c) {
      case 'time':
        return { label: t(prefs.showAge ? 'rxw.col.age' : 'rxw.col.utc') };
      case 'snr':
        return { label: 'dB', tip: t('tip.ui.colSnr') };
      case 'dt':
        return { label: 'DT', tip: t('rxw.col.dtTip') };
      case 'freq':
        return { label: 'Hz', tip: t('tip.ui.colFreq') };
      case 'tag':
        return { label: t('rxw.col.tag'), tip: t('rxw.col.tagTip') };
      case 'msg':
        return { label: t('rxw.col.msg'), tip: t('tip.ui.colText') };
      case 'country':
        return { label: t('rxw.col.country') };
    }
  };
  return (
    <section className={`decode-list${prefs.showDt ? '' : ' decode-list--no-dt'}${view.invert ? ' decode-list--invert' : ''}${atBottom ? ' decode-list--bottom' : ''}${grid ? ' decode-list--cols' : ''}`} aria-label={t('decode.aria')} title={t('tip.panel.all')} ref={setListEl} style={gridStyle}>
      {grid ? (
        <table ref={cols.tableRef} className="dl-head mv-grid" style={{ ...cols.tableStyle, width: cols.tableStyle.width ?? '100%' }}>
          {sorting && sort ? (
            // #150: la freccia sul titolo puo' restare fuori vista (finestra stretta): l'ordine attivo si vede sempre qui e si toglie in un clic
            <caption className="dl-sort-bar">
              <button type="button" className="dl-sort-chip" title={`${t('rxw.sort.reset')}${newestAtBottom ? `\n${t('rxw.sort.resetBottom')}` : ''}`} onClick={resetSort} aria-label={`${t('rxw.sort.label')}: ${head(sort.col).label}. ${t('rxw.sort.reset')}`}>
                {t('rxw.sort.label')}: {head(sort.col).label} {sort.dir === 'asc' ? '▲' : '▼'} <span aria-hidden="true">✕</span>
              </button>
            </caption>
          ) : null}
          <MovableColGroup cols={cols} />
          <thead onContextMenu={cols.openMenu}>
            <tr>
              {cols.visible.map((c, i) => {
                const h = head(c);
                return (
                  <MovableTh key={c} cols={cols} col={c} index={i} title={h.tip ? `${h.tip}${sortable ? `\n${t('tip.ui.sortHint')}` : ''}` : sortable ? t('tip.ui.sortHint') : undefined} sort={sortable && sort?.col === c ? sort.dir : null} onSort={sortable ? () => clickSort(c) : undefined}>
                    {h.label}
                  </MovableTh>
                );
              })}
            </tr>
          </thead>
        </table>
      ) : null}
      {rows.map((d) => {
        // le stazioni che trasmettono in Fox/Hound di WSJT-X (righe «A RR73; B <FOX> -08»): etichetta FOX e sfondo proprio su tutte le loro righe
        const foxCall = foxOf(d);
        const fox = foxCall !== null;
        const own = d.id < 0;
        // «Visualizza i tuoi messaggi Tx nella finestra Rx» spento: le righe Tx non si vedono
        if (own && !prefs.showTx) return null;
        const toMe = !own && isCallToMe(d.text, myCall);
        // un messaggio a me di una stazione a cui avevo trasmesso da poco e' la sua RISPOSTA (linguetta verde); altrimenti mi sta chiamando per prima (rossa)
        const talker = own ? null : senderOf(d.text);
        // risposta alla mia chiamata: gli avevo trasmesso da poco, oppure e' la stazione che sto lavorando adesso e le avevo gia' trasmesso
        // (il suo primissimo messaggio, prima di averle risposto, resta rosso: mi ha chiamato lei per prima)
        const answered =
          toMe && (isAnswerToMyCall(d.text, d.time_ms, sentTo) || (!!dxCall && !!talker && talker.call.toUpperCase() === dxCall.trim().toUpperCase() && isOngoingDxReply(d.text, d.time_ms, sentTo)));
        // il posto in coda (1 = la prossima): la sigla sta nella colonna delle etichette o accanto al paese, mai sopra il testo del messaggio
        const queuePos = talker ? queueCalls.indexOf(talker.call.toUpperCase()) + 1 : 0;
        const inQueue = queuePos > 0 && queueRow.get(talker?.call.toUpperCase() ?? '') === d.id;
        // un pallino col posto in coda prima del testo: si vede sempre, anche quando la colonna delle etichette ne ha gia' una
        const queueMark = inQueue ? (
          <span className="queue-dot" title={t('tip.row.queuedPos', { n: queuePos })} aria-label={t('tip.row.queuedPos', { n: queuePos })}>
            {queuePos}
          </span>
        ) : null;
        // una stazione della lista dei desiderati: si evidenzia anche se l'avviso e' gia' scattato
        const sender = own || !wishlist.enabled ? null : senderOf(d.text);
        const wanted = sender !== null && wishReason(wishlist, sender.call, sender.grid, d.country) !== null;
        // «gia' lavorato» come nel motore: barrato (o sottolineato, o colorato); «non mostrare» lo nasconde, salvo i messaggi a me e i desiderati
        const worked = !own && d.tag === 'worked_call';
        const picked = !own && isFilterHighlight(d, filters);
        // «non mostrare» nasconde i CQ delle stazioni gia' collegate, non i loro scambi con altri
        if (worked && view.workedDontShow && !toMe && !wanted && /^CQ\s/i.test(d.text.trim())) return null;
        // un tipo con l'evidenziazione spenta si mostra come un messaggio qualunque; un messaggio tra altre stazioni senza «altri messaggi predefiniti» non ha marcatori
        const between = !own && !toMe && !isCq(d.text);
        // la mia riga Tx porta l'etichetta della stazione che sto chiamando (presa dal suo ultimo messaggio ricevuto): si vede subito se e'
        // un paese nuovo, nuovo per la banda...
        const ownTag = own && dxTagFor(d.text) ? dxTagFor(d.text) : null;
        const lit = own ? (ownTag && notify.highlight[ownTag] ? ownTag : null) : d.tag && notify.highlight[d.tag] && !(between && !view.otherMarker) ? d.tag : null;
        const badge = lit ? BADGES[lit] : undefined;
        // il verde dei gia' lavorati compare solo con «Evidenzia gia' lavorati»; di base il messaggio e' barrato e senza colore
        const quiet = worked && !look.color;
        const accent = quiet ? null : accentOf(lit);
        // paese o griglia lavorati ma non confermati («non confermato = nuovo»): lo stesso colore, piu' chiaro e a righe
        const unconfirmed = !own && !quiet && lit !== null && d.unconfirmed === true;
        // riga nostra: la stazione e' quella a cui trasmettiamo (il primo nominativo, anche tra < >); il locatore nel messaggio e' il nostro e non conta
        const target = own ? (d.text.split(/\s+/)[0] ?? '').replace(/[<>]/g, '').toUpperCase() : '';
        const targetGrid = own ? (KNOWN_GRIDS.get(target) ?? KNOWN_GRIDS.get(target.split('/').sort((a, b) => b.length - a.length)[0] ?? '') ?? null) : null;
        // riga di una Fox: paese e bandiera sono quelli della Fox (il nominativo tra < >), come per il mittente delle altre righe
        const country = own ? (countryOfCall.get(target) ?? null) : (d.country ?? (foxCall ? (countryOfCall.get(foxCall) ?? null) : null));
        const theirs = own ? (targetGrid ? gridCenter(targetGrid) : null) : null;
        let km = !noDistance && prefs.showDistance && mine ? (own ? (theirs ? distanceKm(mine, theirs) : null) : distanceOf(mine, d.text)) : null;
        let azimuth = !noDistance && prefs.showAzimuth && mine ? (own ? (theirs ? Math.round(bearingDeg(mine, theirs)) % 360 : null) : bearingOf(mine, d.text)) : null;
        // senza locatore (ne' nel messaggio ne' ricordato) e con l'opzione accesa: km e gradi dal centro del paese, segnati come stima
        const center = estimate && mine && country && !(own ? theirs : gridOfSender(d.text)) ? (COUNTRY_CENTER.get(country) ?? null) : null;
        const estimated = center !== null;
        if (center && mine) {
          if (prefs.showDistance) km = distanceKm(mine, center);
          if (prefs.showAzimuth) azimuth = Math.round(bearingDeg(mine, center)) % 360;
        }
        const code = prefs.showFlag ? flagCode(country) : null;
        // con un ordine per paese, dB, Hz... le righe dello stesso periodo non sono vicine: le intestazioni di periodo comparivano a ogni
        // riga, mescolate (08:50:45, 08:50:15, 08:50:45...; #150 di F1DSZ). Restano con l'ordine di arrivo o per ora
        const gap = prefs.insertBlank && (!sorting || sort?.col === 'time') && previousTime !== null && previousTime !== d.time_ms;
        previousTime = d.time_ms;
        // «Evidenzia i messaggi con il nominativo DX»: spento, la stazione chiamata non si distingue dagli altri messaggi
        const named = view.highlightDxCall && dxCall && namesCall(d.text, dxCall);
        // «sfondo diverso per il mio nominativo nel messaggio»: ciano o giallo, come nel motore
        const myBackground = toMe && view.differentBackground ? (view.diffYellow ? ' decode-row--me-yellow' : ' decode-row--me-cyan') : '';
        const workedClass = worked ? ` decode-row--worked${look.strike ? ' decode-row--strike' : ''}${look.underline ? ' decode-row--underline' : ''}${look.color ? ' decode-row--worked-color' : ''}` : '';
        // il colore chiesto da un programma collegato (Highlight Callsign) vince sui colori normali
        const hl = own ? null : highlightOf(d.text, d.id, highlights, newestRow);
        const hlInk = hl ? highlightInk(hl) : null;
        const hlClass = hl ? `${hl.background ? ' decode-row--hl-bg' : ''}${hlInk ? ' decode-row--hl-fg' : ''}` : '';
        const rowStyle: Record<string, string> = {};
        if (accent) {
          rowStyle['--row-accent'] = `var(--tag-${accent})`;
          // il testo a contrasto di quel colore: serve alla tinta piena della riga
          rowStyle['--row-ink'] = `var(--tag-${accent}-ink)`;
        }
        if (hl?.background) rowStyle['--hl-bg'] = hl.background;
        if (hlInk) rowStyle['--hl-fg'] = hlInk;
        // le celle della riga: nell'elenco di sempre una dopo l'altra, a griglia nell'ordine delle colonne scelto
        const timeCell = prefs.showAge ? <AgeCell time={d.time_ms} shownAt={d.time_ms + periodSecs(mode) * 1000} /> : <span className="c-time num muted">{formatClock(d.time_ms)}</span>;
        const snrCell = <span className="c-snr num">{own ? 'Tx' : d.snr}</span>;
        const freqCell = <span className="c-freq num muted">{d.freq_hz}</span>;
        const dtCell = <span className="c-dt num muted">{own ? '' : d.delta_time.toFixed(1)}</span>;
        // CQ speciale: la pillola con il tag (e il parco POTA, se si conosce dagli spot); se la colonna ha gia' un'etichetta, una pillola
        // piccola prima del messaggio, con il parco nel suggerimento
        const special = !own && specialPrefs.enabled ? parseSpecialCq(d.text) : null;
        const specialOn = special !== null && specialPrefs.show[special.tag];
        const park = specialOn && special.tag === 'POTA' ? spotFor(potaByCall, special.call, special.base) : null;
        const specialText = special ? (park ? `${special.tag} ${park.reference}` : special.tag) : '';
        const specialTip = special ? (park ? t('scq.tip.park', { tag: special.tag, ref: park.reference, name: park.name }) : t('scq.tip.row', { tag: special.tag })) : '';
        const columnBusy = inQueue || fox || !!badge;
        const specialMark =
          specialOn && columnBusy ? (
            <span className="special-cq-mark" title={specialTip}>
              {special.tag}
            </span>
          ) : null;
        // passando col mouse sul messaggio: il riquadro con le informazioni della stazione (paese, nome, citta', LoTW/eQSL/diretta)
        const lotw = own ? undefined : lotwMark(d);
        // l'anno dell'ultimo QSO con la stazione (impostazione «Mostra l'anno dell'ultimo QSO», spenta di fabbrica): solo in Attivita' di banda
        const lastYear = !own && allColumns && filters.showLastQsoYear ? lastQsoYear(d.last_qso) : null;
        const yearMark = lastYear ? (
          <small className="last-qso-year num" title={t('tip.row.lastQso', { date: d.last_qso ?? '' })}>
            {lastYear}
          </small>
        ) : null;
        const msgCell = (
          <CallsignTip call={tapReply ? '' : own ? target : (talker?.call ?? foxCall ?? '')} lotwDate={lotw?.date ?? null} grid={own ? targetGrid : gridOfSender(d.text)}>
            <span className="decode-text">
              {queueMark}
              {specialMark}
              {yearMark}
              <span className="data">{highlightCall(d.text, view.highlightDxCall ? (dxCall ?? '') : '', view.highlightDxGrid ? (dxGrid ?? '') : '', answered && talker ? { call: talker.call, title: t('tip.row.answeredCall') } : undefined, own ? '' : (talker?.call ?? ''), lotw)}</span>
            </span>
          </CallsignTip>
        );
        const whereCell = (
          <span className={`decode-where${own && txRepeat(d) > 1 ? ' decode-where--rep' : ''}`}>
            {/* «×N» delle mie trasmissioni ripetute: subito prima della bandiera, a 7 px */}
            {own && txRepeat(d) > 1 ? (
              <small className="tx-rep" title={t('tip.row.txRepeat', { n: txRepeat(d) })}>
                ×{txRepeat(d)}
              </small>
            ) : null}
            <span className="w-flag">{code ? <span className={`fi fi-${code} decode-flag`} aria-hidden="true" /> : null}</span>
            <span className="w-country">
              {prefs.showCountry && country ? <span className="decode-country" title={forceFlag ? country : undefined}>{country}</span> : null}
            </span>
            <span className={`w-km num muted${estimated ? ' w-km--est' : ''}`} title={estimated ? t('tip.row.countryEstimate') : undefined}>
              {km !== null ? `${estimated ? '~' : ''}${formatDistance(km, prefs.distanceUnit)}` : ''}
              {azimuth !== null ? `${km !== null ? ' ' : ''}${estimated ? '~' : ''}${azimuth}°` : ''}
            </span>
          </span>
        );
        const badgeCell = inQueue ? (
          // in coda: etichetta ben visibile con il posto (1 = la prossima)
          <span className="badge badge--tag badge-cell badge--queue" title={t('tip.row.queuedPos', { n: queuePos })}>
            {t('tag.queued', { n: queuePos })}
          </span>
        ) : fox ? (
          <span className="badge badge--tag badge-cell badge--fox" title={t('tip.row.fox')}>
            FOX
          </span>
        ) : badge ? (
          <span
            className={`badge badge--tag badge-cell${quiet ? ' badge--quiet' : ''}`}
            title={unconfirmed ? `${t(`kind.${lit}` as Key)} · ${t('tag.unconfirmed')}` : t(`kind.${lit}` as Key)}
            style={quiet ? undefined : { background: `var(--tag-${badge.color})`, color: `var(--tag-${badge.color}-ink)` }}
          >
            {t(badge.label)}
          </span>
        ) : specialOn ? (
          <span className="badge badge--tag badge-cell badge--special" title={specialTip}>
            {specialText}
          </span>
        ) : (
          <span className="badge-cell" />
        );
        return (
          <Fragment key={d.id}>
          {gap ? (
            prefs.gapStyle === 'thin' ? (
              <div className="decode-gap" role="separator" />
            ) : (
              <div
                className={`decode-gap decode-gap--bold${prefs.gapSize === 'large' ? ' decode-gap--large' : prefs.gapSize === 'small' ? ' decode-gap--small' : ''}`}
                role="separator"
                aria-label={gapLabel(d, ' ')}
                style={GAP_CSS[prefs.gapColor] ? ({ '--gap-c': GAP_CSS[prefs.gapColor] } as CSSProperties) : undefined}
              >
                <span className="decode-gap__time num">{gapLabel(d, ' · ')}</span>
              </div>
            )
          ) : null}
          <button
            type="button"
            title={rowTitle(own ? t('tip.row.tx') : inQueue ? t('tip.row.queued') : answered ? t('tip.row.answered') : toMe ? t('tip.row.me') : wanted ? t('tip.row.wanted') : picked ? t('tip.row.picked') : worked ? t('tip.row.worked') : undefined, !own && !!talker && !!onQueue ? t('tip.row.queue') : undefined)}
            className={`decode-row${own ? ' decode-row--tx' : ''}${toMe ? ' decode-row--me' : ''}${answered ? ' decode-row--answered' : ''}${wanted ? ' decode-row--wanted' : ''}${picked ? ' decode-row--picked' : ''}${workedClass}${unconfirmed ? ' decode-row--unconfirmed' : ''}${myBackground}${named ? ' decode-row--dx' : ''}${selected === d.id ? ' decode-row--selected' : ''}${inQueue ? ' decode-row--queued decode-row--queue-pin' : ''}${fox ? ' decode-row--fox' : ''}${view.rowTint && accent ? ` decode-row--tint${view.rowTintFull ? ' decode-row--tint-full' : ''}` : ''}${hlClass}${d === marked ? pinClass : ''}`}
            style={Object.keys(rowStyle).length > 0 ? (rowStyle as CSSProperties) : undefined}
            onClick={() => ((tapReply || prefs.singleClickReply) && !own ? tapOnce(d.id) : setSelected(d.id))}
            onDoubleClick={() => (tapReply || prefs.singleClickReply ? undefined : own || !prefs.doubleClickReply ? setSelected(d.id) : onReply(d.id))}
            onContextMenu={(e) => {
              // tasto destro sul nominativo (in grassetto o evidenziato): il menu con «Apri su QRZ.com» e, se si puo', «Metti in coda»
              const callEl = (e.target as HTMLElement).closest('.decode-sender, mark.dx-call:not(.dx-grid)');
              const clicked = callEl ? cleanCall(callEl.textContent ?? '') : null;
              if (clicked) {
                e.preventDefault();
                setSelected(d.id);
                // «Metti in coda» dove il tasto destro sulla riga metteva gia' in coda (stessa regola di sotto): la coda resta la stazione della riga.
                // «Togli dalla coda» se la stazione e' in coda, da qualunque sua riga: il motore mette e toglie per nominativo (la sigla
                // «in coda» invece va solo sulla riga piu' recente)
                const canQueue = !own && !!talker && !!onQueue;
                setCallMenu(callMenuAt(e, clicked, canQueue ? () => onQueue?.(d.id) : undefined, queuePos > 0));
                return;
              }
              // tasto destro sul resto della riga: in coda (non sulle mie righe Tx ne' sui messaggi senza una stazione da chiamare)
              if (own || !talker || !onQueue) return;
              e.preventDefault();
              setSelected(d.id);
              onQueue(d.id);
            }}
          >
            {grid ? (
              // a griglia: ogni cella sa a quale colonna appartiene, le colonne cambiano posto e le celle le seguono
              cols.visible.map((c, i) => (
                <span key={c} className={`dl-cell dl-cell--${c}${i === cols.visible.length - 1 ? ' dl-cell--last' : ''}`} data-dl-col={c}>
                  {c === 'time' ? timeCell : c === 'snr' ? snrCell : c === 'dt' ? dtCell : c === 'freq' ? freqCell : c === 'msg' ? msgCell : c === 'tag' ? badgeCell : whereCell}
                </span>
              ))
            ) : (
              <>
                {timeCell}
                {snrCell}
                {prefs.showDt ? dtCell : null}
                {freqCell}
                {msgCell}
                {whereCell}
                {badgeCell}
              </>
            )}
            {toMe && view.redMarker && !isClosingMessage(d.text) ? (
              <span className={`me-mark${answered ? ' me-mark--answer' : view.blueMarker && dxCall && namesCall(d.text, dxCall) ? ' me-mark--blue' : ''}`} aria-hidden="true" />
            ) : null}
          </button>
          </Fragment>
        );
      })}
      <CallMenu menu={callMenu} onClose={closeCallMenu} />
      {grid ? <ColumnsMenu cols={cols} /> : null}
    </section>
  );
}

/** In `memo`: sul telefono la pagina si ridisegna a ogni lettura dello S-meter, la lista (fino a 200 righe) solo se cambiano le sue proprieta'. */
export const DecodeList = memo(DecodeListView);
