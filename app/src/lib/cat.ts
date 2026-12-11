import type { CatBackend, CatCandidate, CatConfig, CatMode, CatModel } from '../api/client';
import { transverterIssue } from './transverter';

/** Le velocita' offerte (le stesse che accetta il core). */
export const BAUDS = [1200, 2400, 4800, 9600, 19200, 38400, 57600, 115200] as const;

/** La configurazione di base, uguale a quella del core. */
export const DEFAULT_CAT: CatConfig = {
  backend: 'hamlib',
  model: 0,
  rig_name: '',
  port: '',
  baud: 0,
  data_bits: 0,
  stop_bits: 0,
  handshake: 'default',
  force_dtr: null,
  force_rts: null,
  ptt: 'cat',
  ptt_port: '',
  split: 'none',
  cat_mode: 'none',
  cw_mode: 'none',
  civ_address: 0,
  poll_secs: 2,
  auto_connect: false,
  share_enabled: false,
  share_port: 4532,
  tci_address: '127.0.0.1:40001',
  tci_receiver: 0,
  ft991_address: '127.0.0.1:50001',
  cat4om_management: '127.0.0.1:17300',
  cat4om_group: '',
  cat4om_address: '',
  cat4om_key: '',
  cat4om_radio: '',
  hrd_host: '127.0.0.1',
  hrd_port: 7809,
  hrd_radio: '',
};

// eslint-disable-next-line no-control-regex
const CONTROL = /[\u0000-\u001f\u007f]/;

/** Una porta seriale (COM3, /dev/ttyUSB0) e non un indirizzo di rete (host:porta). */
export function isSerialPort(port: string): boolean {
  return /^com\d+$/i.test(port) || /^\/dev\//i.test(port);
}

// come in rig-control (hamlib.rs, token_valid): fino a 64 caratteri, fino a 255 per i percorsi /dev/ di Linux e macOS
const PORT_CHARS = /^[A-Za-z0-9_\-.:/\\]+$/;
const PORT = { test: (p: string) => PORT_CHARS.test(p) && p.length <= (p.startsWith('/dev/') ? 255 : 64) };

/**
 * I controlli che fa anche il core: il codice dell'errore (lo stesso del core) o `null` se i valori vanno.
 * Serve a non mandare cio' che verrebbe rifiutato e a dirlo subito.
 */
export function catIssue(c: CatConfig): string | null {
  if (c.rig_name.length > 80) return 'bad_rig_name';
  if (c.port !== '' && !PORT.test(c.port)) return 'bad_port';
  if (c.ptt_port !== '' && !PORT.test(c.ptt_port)) return 'bad_port';
  if (c.tci_address !== undefined && c.tci_address !== '' && !PORT.test(c.tci_address)) return 'bad_tci_address';
  if (c.tci_receiver !== undefined && c.tci_receiver !== 0 && c.tci_receiver !== 1) return 'bad_tci_receiver';
  if (c.ft991_address !== undefined && c.ft991_address !== '' && !PORT.test(c.ft991_address)) return 'bad_ft991_address';
  if (c.cat4om_management !== undefined && c.cat4om_management !== '' && !PORT.test(c.cat4om_management)) return 'bad_cat4om_management';
  if (c.cat4om_group !== undefined && ([...c.cat4om_group].length > 64 || CONTROL.test(c.cat4om_group))) return 'bad_cat4om_group';
  if (c.cat4om_address !== undefined && c.cat4om_address !== '' && !PORT.test(c.cat4om_address)) return 'bad_cat4om_address';
  if (c.cat4om_key !== undefined && ([...c.cat4om_key].length > 128 || CONTROL.test(c.cat4om_key))) return 'bad_cat4om_key';
  if (c.cat4om_radio !== undefined && ([...c.cat4om_radio].length > 64 || CONTROL.test(c.cat4om_radio))) return 'bad_cat4om_radio';
  if (c.hrd_host !== undefined && c.hrd_host !== '' && !PORT.test(c.hrd_host)) return 'bad_hrd_host';
  if (c.hrd_port !== undefined && (!Number.isInteger(c.hrd_port) || c.hrd_port < 1 || c.hrd_port > 65535)) return 'bad_hrd_port';
  if (c.hrd_radio !== undefined && ([...c.hrd_radio].length > 64 || CONTROL.test(c.hrd_radio))) return 'bad_hrd_radio';
  if (c.baud !== 0 && !(BAUDS as readonly number[]).includes(c.baud)) return 'bad_baud';
  if (![0, 7, 8].includes(c.data_bits) || ![0, 1, 2].includes(c.stop_bits)) return 'bad_serial';
  if (!Number.isInteger(c.poll_secs) || c.poll_secs < 1 || c.poll_secs > 99) return 'bad_poll';
  if ((c.ptt === 'dtr' || c.ptt === 'rts') && c.port === '' && c.ptt_port === '') return 'bad_ptt';
  if (!Number.isInteger(c.share_port) || c.share_port < 1024 || c.share_port > 65535) return 'bad_share_port';
  // la condivisione di Aurora aprirebbe la stessa porta a cui ci si vuole collegare: Aurora parlerebbe con se stessa
  if (c.share_enabled && /^(127\.0\.0\.1|localhost):(\d+)$/i.test(c.port) && Number(c.port.split(':')[1]) === c.share_port) return 'share_loop';
  if (!Number.isInteger(c.civ_address) || c.civ_address < 0 || c.civ_address > 255) return 'bad_civ';
  return transverterIssue(c.transverter);
}

/** Tutte le scelte del modo scritto nella radio, nell'ordine della tendina. */
export const CAT_MODES: readonly CatMode[] = ['none', 'usb', 'data', 'lsb', 'data_lsb', 'cw', 'cw_r', 'rtty', 'rtty_r', 'fm', 'data_fm'];

/** Le scelte che il sistema di controllo sa scrivere: TCI non ha CW inverso, RTTY ne' FM dati, OmniRig non ha l'FM dati (#180). La scelta salvata resta sempre in elenco. */
export function catModesFor(backend: CatBackend, current: CatMode | undefined): CatMode[] {
  const unsupported: readonly CatMode[] = backend === 'tci' ? ['cw_r', 'rtty', 'rtty_r', 'data_fm'] : backend === 'omnirig' ? ['data_fm'] : [];
  return CAT_MODES.filter((m) => !unsupported.includes(m) || m === current);
}

/** Quali campi mostrare, come in Decodium: dipendono dal backend, dal tipo di porta e dal metodo del PTT. */
export function visibleFields(c: CatConfig, model: CatModel | undefined) {
  const hamlib = c.backend === 'hamlib';
  const network = c.port !== '' && !isSerialPort(c.port);
  return {
    tci: c.backend === 'tci',
    ft991: c.backend === 'ft991link',
    cat4om: c.backend === 'cat4om',
    hrd: c.backend === 'hrd',
    rig: hamlib,
    port: hamlib,
    baud: hamlib && !network,
    serial: hamlib && !network,
    civ: hamlib && ((model?.manufacturer ?? c.rig_name).toLowerCase().includes('icom') || c.civ_address !== 0),
    pttPort: hamlib && (c.ptt === 'dtr' || c.ptt === 'rts'),
    ptt: hamlib,
    // split con tutti i sistemi di controllo, come WSJT-X (Hamlib, TCI con il VFO B, OmniRig con `SetSplitMode`); con FT-991(A) Link c'e' solo
    // lo split simulato (solo VFO A). Con Cat4OM lo split vero vale se la radio dichiara SetSplit e un secondo VFO, altrimenti il core lo simula
    split: true,
    splitRig: c.backend !== 'ft991link',
    catMode: true,
    poll: hamlib,
  };
}

/** Il nome mostrato di un modello: «Yaesu FT-2000». */
export function modelLabel(m: CatModel): string {
  return `${m.manufacturer} ${m.model}`;
}

const normal = (s: string) => s.toLowerCase().replace(/[^a-z0-9 ]/g, '');

/** Ricerca per parole (tutte devono comparire, in qualunque ordine, ignorando trattini e maiuscole). Senza testo tutti i modelli. */
export function filterModels(models: readonly CatModel[], query: string): CatModel[] {
  const words = query.toLowerCase().split(/\s+/).map((w) => w.replace(/[^a-z0-9]/g, '')).filter((w) => w !== '');
  if (words.length === 0) return [...models];
  return models.filter((m) => {
    const text = normal(modelLabel(m)).replace(/ /g, '');
    return words.every((w) => text.includes(w));
  });
}

/** Il modello che corrisponde a una radio rilevata: il numero se il core lo sa, altrimenti il testo cercato nell'elenco (nome esatto prima). */
export function modelForCandidate(models: readonly CatModel[], c: CatCandidate): CatModel | undefined {
  if (c.rig_model !== null) {
    const byId = models.find((m) => m.id === c.rig_model);
    if (byId) return byId;
  }
  const token = c.rig_token.toLowerCase().replace(/[^a-z0-9]/g, '');
  if (token === '') return undefined;
  const hits = models.filter((m) => m.model.toLowerCase().replace(/[^a-z0-9]/g, '').includes(token));
  return hits.find((m) => m.model.toLowerCase().replace(/[^a-z0-9]/g, '') === token) ?? [...hits].sort((a, b) => a.model.length - b.model.length)[0];
}

/** Porta una radio rilevata nella configurazione in modifica (non salva nulla: resta una bozza finche' non si applica). */
export function applyCandidate(c: CatConfig, cand: CatCandidate, model: CatModel | undefined): CatConfig {
  return {
    ...c,
    backend: 'hamlib',
    model: model?.id ?? c.model,
    rig_name: model ? modelLabel(model) : c.rig_name,
    port: cand.cat_port || c.port,
    baud: cand.baud ?? c.baud,
    civ_address: cand.civ_address ?? c.civ_address,
  };
}

/** I valori di due configurazioni sono uguali (per sapere se ci sono modifiche non applicate). */
export function sameCat(a: CatConfig, b: CatConfig): boolean {
  return JSON.stringify(a) === JSON.stringify(b);
}

/**
 * Indirizzo CI-V scritto a mano. I manuali Icom lo danno in esadecimale (IC-7760: B2h = 178): chi scrive «B2» in un campo numerico
 * si ritrovava «2». Con lettere A-F, suffisso «h» o prefisso «0x» e' esadecimale; altrimenti decimale. `null` se non valido (0-255).
 */
export function parseCivText(text: string): number | null {
  const t = text.trim().toLowerCase();
  if (t === '') return 0;
  const hex = /^(?:0x)?([0-9a-f]{1,2})h?$/.exec(t);
  const dec = /^[0-9]{1,3}$/.exec(t);
  const isHex = t.startsWith('0x') || t.endsWith('h') || /[a-f]/.test(t);
  const v = isHex ? (hex?.[1] ? parseInt(hex[1], 16) : NaN) : dec ? parseInt(t, 10) : NaN;
  return Number.isInteger(v) && v >= 0 && v <= 255 ? v : null;
}
