import { create } from 'zustand';
import { browserStorage } from './theme';

/** Come si mostrano i messaggi (scheda Generali del motore): unita', paese, bandiera, distanza, DT. */
/** I colori del separatore fra i periodi: `accent` segue il tema, gli altri sono fissi e ben visibili su fondo chiaro e scuro. */
export const GAP_COLORS = ['accent', 'yellow', 'green', 'red', 'white'] as const;
export const GAP_CSS: Record<(typeof GAP_COLORS)[number], string> = { accent: '', yellow: '#e6b800', green: '#2fb86b', red: '#e5484d', white: '#f2f2f2' };

export interface Prefs {
  distanceUnit: 'km' | 'mi';
  showCountry: boolean;
  showFlag: boolean;
  showDistance: boolean;
  showDt: boolean;
  /** La colonna dell'ora mostra quanto e' vecchio il messaggio (45 s, 3 min) invece dell'ora UTC (richiesta di Luc). */
  showAge: boolean;
  /** Il messaggio piu' recente in fondo, (richiesta di Luc): Attivita' di banda e Finestra RX separate. */
  bandBottom: boolean;
  rxBottom: boolean;
  /** Con la Finestra RX aperta, i messaggi a me e della stazione del QSO solo li' e non anche in Attivita' di banda. Spento di fabbrica:
   *  si vedono da tutte e due le parti (Luc ON7KEC, 2026-11-10: il CQ del DX mancava da Attivita' di banda e sembrava un errore). */
  rxExclusive: boolean;
  /** Il doppio clic su un messaggio risponde a quella stazione (come nel motore); spento seleziona soltanto. */
  doubleClickReply: boolean;
  /** Un solo clic su un messaggio risponde alla stazione (accessibilita': chi non riesce a fare il doppio clic). Spento di fabbrica. */
  singleClickReply: boolean;
  /** Prima di chiamare una stazione che non compare tra i decode degli ultimi 15 minuti si chiede conferma. */
  confirmUnseenCall: boolean;
  /** Chiedere conferma anche al doppio clic su una riga delle liste dei decode (spenta di fabbrica). */
  confirmListCall: boolean;
  /** Il tasto Esc ferma la trasmissione e spegne AutoTX e Abilita Tx. */
  escStop: boolean;
  /** Al cambio di banda o di modo si svuota l'attivita' di banda: i messaggi dell'altra banda non servono piu'. */
  clearOnChange: boolean;
  /** Al cambio di frequenza (1 kHz o piu') o di banda la lista dell'attivita' di banda NON si svuota (come JTDX e WSJT-X; #258, Alex). Spenta di fabbrica. */
  keepOnMove: boolean;
  /** Quante decodifiche tengono Attivita' di banda e Finestra RX, da scorrere indietro (#205): di fabbrica 200, come prima. Il telefono ne tiene sempre 200. */
  decodeKeep: number;
  /** Quanti QSO di Log4OM2 mostra la finestra Log (1-200). */
  log4omCount: number;
  /** Per quanti giorni si vedono ancora le DXpedition finite. */
  dxpedDays: number;
  /** «Riga vuota tra i periodi di decodifica» (`InsertBlank`): uno spazio tra i messaggi di un periodo e quelli del successivo. */
  insertBlank: boolean;
  /** Il separatore fra i periodi: «evidente» (una fascia con l'ora UTC del periodo) o «sottile» (una riga vuota con un filo). */
  gapStyle: 'bold' | 'thin';
  /** Grandezza del separatore evidente fra i periodi (#240). */
  gapSize: 'small' | 'normal' | 'large';
  /** Colore del separatore evidente: quello d'accento del tema o uno a scelta (#240). */
  gapColor: 'accent' | 'yellow' | 'green' | 'red' | 'white';
  /** «Visualizza i tuoi messaggi Tx nella finestra Rx» (`Tx2QSO`): le righe Tx si vedono nell'elenco. */
  showTx: boolean;
  /** «Mostra l'azimut nei messaggi con locatore» (`showAzimuth`): accanto alla distanza. */
  showAzimuth: boolean;
  /** «Se manca il locatore, stima direzione e distanza dal centro del paese» (#184, spenta di fabbrica): km e gradi con «~». */
  estimateFromCountry: boolean;
  /** Pulsante «Tune» nel pannello Comandi (spento di base). */
  cmdTune: boolean;
  /** Pulsante «Log QSO» nel pannello Comandi (spento di base). */
  cmdLogQso: boolean;
  /** Pagina QMAP nel menu (ricezione panoramica Q65 da un SDR): spenta di base, serve solo a chi ha un SDR con TCI. */
  showQmap: boolean;
  /** Ordine delle decodifiche nella pagina Contest: per valore (ultimi due periodi) o per ora (le nuove in fondo). */
  contestOrder: 'valore' | 'ora';
  /** Pagina Contest: nelle decodifiche solo chi chiama CQ (o QRZ) e chi chiama me (spento di base). */
  contestOnlyCq: boolean;
  /** SSTV, «Ingrandimento morbido»: l'immagine ingrandita nel visore sfumata invece che a pixel netti (spento di base). */
  sstvSmooth: boolean;
  /** «Non toccare i volumi di Windows»: niente cursori del volume di registrazione ne' AUTO ne' «Lvl TX = volume di Windows» (spento di base). */
  keepWindowsVolume: boolean;
  /** «Lorenzo»: la finestra degli avvisi e la sua voce nel menu Pagine (spenta di fabbrica). */
  lorenzo: boolean;
  /** Nella finestra Trasmissione, accanto al DX scelto: se usa LoTW e se e' gia' collegato o confermato su questa banda e modo (#187, spenta di fabbrica). */
  txDxQsl: boolean;
}

const KEY = 'aurora-prefs';

/** Le scelte per «Decodifiche tenute nella lista»: oltre 1000 la lista (non virtualizzata) diventerebbe pesante a ogni periodo. */
export const DECODE_KEEP_CHOICES = [100, 200, 500, 1000] as const;
export const DEFAULT_DECODE_KEEP = 200;

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

export function defaultPrefs(): Prefs {
  return { distanceUnit: 'km', showCountry: true, showFlag: true, showDistance: true, showDt: true, showAge: false, bandBottom: false, rxBottom: false, rxExclusive: false, doubleClickReply: true, singleClickReply: false, confirmUnseenCall: true, confirmListCall: false, escStop: true, clearOnChange: true, keepOnMove: false, decodeKeep: DEFAULT_DECODE_KEEP, log4omCount: 20, dxpedDays: 15, insertBlank: true, gapStyle: 'bold', gapSize: 'normal', gapColor: 'accent', showTx: true, showAzimuth: false, estimateFromCountry: false, cmdTune: true, cmdLogQso: true, showQmap: false, contestOrder: 'valore', contestOnlyCq: false, sstvSmooth: false, keepWindowsVolume: false, lorenzo: false, txDxQsl: false };
}

export function readPrefs(storage: ReadableStorage): Prefs {
  const prefs = defaultPrefs();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return prefs;
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    if (parsed.distanceUnit === 'km' || parsed.distanceUnit === 'mi') prefs.distanceUnit = parsed.distanceUnit;
    for (const key of ['showCountry', 'showFlag', 'showDistance', 'showDt', 'showAge', 'bandBottom', 'rxBottom', 'rxExclusive', 'doubleClickReply', 'singleClickReply', 'confirmUnseenCall', 'confirmListCall', 'escStop', 'clearOnChange', 'keepOnMove', 'insertBlank', 'showTx', 'showAzimuth', 'estimateFromCountry', 'cmdTune', 'cmdLogQso', 'showQmap', 'contestOnlyCq', 'sstvSmooth', 'keepWindowsVolume', 'lorenzo', 'txDxQsl'] as const) {
      if (typeof parsed[key] === 'boolean') prefs[key] = parsed[key];
    }
    // «Tune» e «Log QSO» nei Comandi: prima erano nascosti di base e nessuno li trovava (proprietario, 2026-11-13). Le preferenze salvate
    // prima di questa versione li avevano spenti senza che l'utente l'avesse scelto: si riaccendono una volta, poi vale la scelta
    if (parsed.cmdShown !== true) {
      prefs.cmdTune = true;
      prefs.cmdLogQso = true;
    }
    if (parsed.gapStyle === 'bold' || parsed.gapStyle === 'thin') prefs.gapStyle = parsed.gapStyle;
    if (parsed.gapSize === 'small' || parsed.gapSize === 'normal' || parsed.gapSize === 'large') prefs.gapSize = parsed.gapSize;
    if (typeof parsed.gapColor === 'string' && (GAP_COLORS as readonly string[]).includes(parsed.gapColor)) prefs.gapColor = parsed.gapColor as Prefs['gapColor'];
    if (parsed.contestOrder === 'valore' || parsed.contestOrder === 'ora') prefs.contestOrder = parsed.contestOrder;
    if (typeof parsed.decodeKeep === 'number' && (DECODE_KEEP_CHOICES as readonly number[]).includes(parsed.decodeKeep)) prefs.decodeKeep = parsed.decodeKeep;
    if (typeof parsed.dxpedDays === 'number' && Number.isFinite(parsed.dxpedDays)) prefs.dxpedDays = Math.min(90, Math.max(0, Math.round(parsed.dxpedDays)));
  if (typeof parsed.log4omCount === 'number' && Number.isFinite(parsed.log4omCount)) prefs.log4omCount = Math.min(200, Math.max(1, Math.round(parsed.log4omCount)));
  } catch {
    return defaultPrefs();
  }
  return prefs;
}

export function savePrefs(storage: WritableStorage, prefs: Prefs): void {
  try {
    storage?.setItem(KEY, JSON.stringify({ ...prefs, cmdShown: true }));
  } catch {
    // senza archivio le preferenze non vengono ricordate, ma l'interfaccia funziona lo stesso
  }
}

export function formatDistance(km: number, unit: 'km' | 'mi'): string {
  return unit === 'mi' ? `${Math.round(km * 0.621371)} mi` : `${Math.round(km)} km`;
}

interface PrefsState {
  prefs: Prefs;
  set(change: Partial<Prefs>): void;
  reset(): void;
}

export const usePrefs = create<PrefsState>((set, get) => ({
  prefs: readPrefs(browserStorage()),
  set(change) {
    const next = { ...get().prefs, ...change };
    savePrefs(browserStorage(), next);
    set({ prefs: next });
  },
  reset() {
    savePrefs(browserStorage(), defaultPrefs());
    set({ prefs: defaultPrefs() });
  },
}));

// le preferenze cambiate nella finestra a parte delle Impostazioni (per esempio «Pagina QMAP nel menu») valgono subito anche qui
if (typeof window !== 'undefined') {
  window.addEventListener('storage', (e) => {
    if (e.key === KEY) usePrefs.setState({ prefs: readPrefs(browserStorage()) });
  });
}
