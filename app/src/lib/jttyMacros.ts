// JTTY: i tre insiemi di macro (Run, S&P, Chat) e le opzioni del modo (WSJT-X 3.3.0, vedi docs/analisi-jtty.md).
import type { DigiMacro } from '../api/client';

export type JttyStyle = 'run' | 'sp' | 'chat';
export const JTTY_STYLES: readonly JttyStyle[] = ['run', 'sp', 'chat'];

const m = (name: string, label: string, text: string): DigiMacro => ({ name, label, text, color: null });

/**
 * Gli insiemi di macro: F1-F8 del modo (le altre macro restano quelle di tutti i modi). Il testo e' in maiuscolo e il modo lo
 * impacchetta in meno trame possibili: `CQ nominativo CQ`, `nominativo TU`, `nominativo AGN?` stanno in una trama sola.
 */
export const JTTY_SETS: Record<JttyStyle, DigiMacro[]> = {
  run: [
    m('F1', 'CQ', '<TX>CQ <MYCALL> CQ<RX>'),
    m('F2', 'Reply', '<TX><CALL> <MYCALL> <RSTS><RX>'),
    m('F3', 'Rpt TU', '<TX><CALL> R <RSTS> TU<RX>'),
    m('F4', 'TU CQ', '<TX>TU <MYCALL> CQ<RX>'),
    m('F5', 'AGN?', '<TX><CALL> AGN?<RX>'),
    m('F6', 'MyCall', '<TX><MYCALL><RX>'),
    m('F7', 'Info', '<TX>NAME <MYNAME> QTH <MYQTH> LOC <MYWWLOC><RX>'),
    m('F8', '73', '<TX><CALL> 73 DE <MYCALL> SK<RX>'),
  ],
  sp: [
    m('F1', 'Call', '<TX><CALL> <MYCALL><RX>'),
    m('F2', 'Rpt', '<TX><CALL> <MYCALL> R <RSTS><RX>'),
    m('F3', 'TU', '<TX><CALL> TU 73 <MYCALL><RX>'),
    m('F4', 'MyCall', '<TX><MYCALL> <MYCALL><RX>'),
    m('F5', 'AGN?', '<TX><CALL> AGN?<RX>'),
    m('F6', 'QRZ?', '<TX>QRZ? <MYCALL><RX>'),
    m('F7', 'Info', '<TX>NAME <MYNAME> QTH <MYQTH> LOC <MYWWLOC><RX>'),
    m('F8', '73', '<TX><CALL> 73 DE <MYCALL> SK<RX>'),
  ],
  chat: [
    m('F1', 'CQ', '<TX>CQ CQ DE <MYCALL> <MYCALL> K<RX>'),
    m('F2', 'Hello', '<TX><CALL> DE <MYCALL> TNX FER CALL NAME <MYNAME> QTH <MYQTH> BTU<RX>'),
    m('F3', 'Rpt', '<TX>UR RST <RSTS> <RSTS> BTU<RX>'),
    m('F4', 'QTH', '<TX>QTH <MYQTH> LOC <MYWWLOC> BTU<RX>'),
    m('F5', 'PSE AGN', '<TX>PSE AGN BTU<RX>'),
    m('F6', 'TNX 73', '<TX>TNX FER QSO 73 <CALL> DE <MYCALL> SK<RX>'),
    m('F7', 'BTU', '<TX>BTU<RX>'),
    m('F8', 'MyCall', '<TX><MYCALL><RX>'),
  ],
};

/** Quale insieme e' quello attuale (le macro del modo coincidono con uno dei tre); `null` se sono state cambiate. */
export function currentStyle(modeMacros: readonly DigiMacro[] | undefined): JttyStyle | null {
  if (!modeMacros) return null;
  const key = (l: readonly DigiMacro[]) => l.map((x) => `${x.name}|${x.label}|${x.text}`).join('\n');
  const mine = key(modeMacros);
  return JTTY_STYLES.find((s) => key(JTTY_SETS[s]) === mine) ?? null;
}

export interface JttyOptions {
  /** In Chat, all'inizio di ogni giro il testo parte con `MYCALL: ` (di base si'). */
  chatPrefix: boolean;
  /** Il clic su un'etichetta della cascata sposta anche la frequenza di trasmissione (di base no). */
  clickSetsTx: boolean;
}

const KEY = 'aurora.jtty.opzioni';
export const DEFAULT_JTTY_OPTIONS: JttyOptions = { chatPrefix: true, clickSetsTx: false };

export function readJttyOptions(storage: Pick<Storage, 'getItem'> | null): JttyOptions {
  try {
    const raw = storage?.getItem(KEY);
    return { ...DEFAULT_JTTY_OPTIONS, ...(raw ? (JSON.parse(raw) as Partial<JttyOptions>) : {}) };
  } catch {
    return DEFAULT_JTTY_OPTIONS;
  }
}

export function writeJttyOptions(storage: Pick<Storage, 'setItem'> | null, o: JttyOptions): void {
  try {
    storage?.setItem(KEY, JSON.stringify(o));
  } catch {
    // niente da fare
  }
}
