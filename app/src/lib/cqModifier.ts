import { create } from 'zustand';
import { browserStorage } from './theme';

/*
 * Il modificatore del CQ di FT8/FT4 (CQ POTA, CQ DX, CQ 000...) scritto a mano nel campo accanto al Tx6, con tre scelte rapide.
 * Il messaggio standard porta al piu' 4 lettere A-Z oppure 3 cifre (stessa regola di `normalize_cq_modifier` nel core):
 * tutto il resto non entra nel pacchetto e uscirebbe come testo libero troncato, quindi non si manda.
 * L'ultimo valore scritto e le tre scelte si ricordano nel dispositivo; quando si rileggono si riconvalidano (non valido = vuoto).
 */

/** Maiuscolo e senza spazi: « p o t a » -> «POTA». */
export function normalizeCqModifier(raw: string): string {
  return raw.replace(/\s+/g, '').toUpperCase();
}

/** Vuoto (nessun modificatore), da 1 a 4 lettere A-Z oppure 3 cifre. */
export function isValidCqModifier(clean: string): boolean {
  return /^[A-Z]{0,4}$/.test(clean) || /^[0-9]{3}$/.test(clean);
}

/** Nominativo standard (il solo che lascia posto al modificatore nel CQ): niente barre, prefisso, cifra, 1-3 lettere. */
export function isStandardCall(call: string): boolean {
  return /^(?:[A-Z][A-Z0-9]?|[0-9][A-Z])[0-9][A-Z]{1,3}$/.test(call.trim().toUpperCase());
}

export type CqBuild = { ok: true; text: string } | { ok: false; reason: 'invalid' | 'nonstandard' };

/**
 * Il testo del Tx6 per il modificatore scritto: «CQ POTA IU3ABC IO91». Vuoto = torna il CQ standard (testo vuoto al motore).
 * Errore se il modificatore non e' ammesso o se il nominativo non e' standard.
 */
export function buildCq(raw: string, myCall: string, myGrid: string): CqBuild {
  const mod = normalizeCqModifier(raw);
  if (!isValidCqModifier(mod)) return { ok: false, reason: 'invalid' };
  if (mod === '') return { ok: true, text: '' };
  if (!isStandardCall(myCall)) return { ok: false, reason: 'nonstandard' };
  const grid = myGrid.trim().slice(0, 4).toUpperCase();
  return { ok: true, text: ['CQ', mod, myCall.trim().toUpperCase(), grid].filter((w) => w !== '').join(' ') };
}

export interface CqModifierPrefs {
  /** L'ultimo modificatore scritto (gia' normalizzato e valido). */
  last: string;
  /** Le tre scelte rapide: il testo che entra nel CQ (il modificatore). */
  presets: [string, string, string];
  /** L'etichetta scritta sul tastino di ogni scelta (vuota = si vede il testo del modificatore). */
  labels: [string, string, string];
}

/** L'etichetta di un tastino: libera, fino a 8 caratteri, senza spazi doppi (solo per la vista, non va in onda). */
export function cleanLabel(v: unknown): string {
  return typeof v === 'string' ? v.replace(/\s+/g, ' ').trim().slice(0, 8) : '';
}

export const CQ_MODIFIER_KEY = 'aurora-cq-modifier';
export const DEFAULT_PRESETS: [string, string, string] = ['DX', 'IOTA', 'POTA'];
/** Le scelte di fabbrica fino alla 1.6.16: chi le ha salvate senza cambiarle passa alle nuove. */
const OLD_DEFAULT_PRESETS = ['POTA', 'DX', 'SOTA'];

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

/** Un valore salvato: normalizzato e, se non e' ammesso, vuoto (senza errori). */
function clean(v: unknown): string {
  if (typeof v !== 'string') return '';
  const m = normalizeCqModifier(v);
  return isValidCqModifier(m) ? m : '';
}

export function readCqModifier(storage: ReadableStorage): CqModifierPrefs {
  const base: CqModifierPrefs = { last: '', presets: [...DEFAULT_PRESETS], labels: ['', '', ''] };
  try {
    const raw = storage?.getItem(CQ_MODIFIER_KEY);
    if (!raw) return base;
    const p: unknown = JSON.parse(raw);
    if (typeof p !== 'object' || p === null) return base;
    const o = p as Record<string, unknown>;
    let presets = Array.isArray(o.presets) && o.presets.length === 3 ? (o.presets.map(clean) as [string, string, string]) : base.presets;
    // chi non li ha mai cambiati ha salvato le scelte di fabbrica di una volta (POTA, DX, SOTA): passano a quelle di adesso
    if (presets.join('|') === OLD_DEFAULT_PRESETS.join('|')) presets = [...DEFAULT_PRESETS];
    const labels = Array.isArray(o.labels) && o.labels.length === 3 ? (o.labels.map(cleanLabel) as [string, string, string]) : base.labels;
    return { last: clean(o.last), presets, labels };
  } catch {
    return base;
  }
}

export function saveCqModifier(storage: WritableStorage, prefs: CqModifierPrefs): void {
  try {
    storage?.setItem(CQ_MODIFIER_KEY, JSON.stringify(prefs));
  } catch {
    // memoria del browser piena o chiusa: resta per questa sessione
  }
}

interface CqModifierStore extends CqModifierPrefs {
  setLast(v: string): void;
  setPreset(i: number, v: string): void;
  /** Cambia insieme il testo e l'etichetta di una scelta (testo non ammesso = non cambia niente e restituisce false). */
  editPreset(i: number, text: string, label: string): boolean;
}

export const useCqModifier = create<CqModifierStore>((set, get) => {
  const save = () => saveCqModifier(browserStorage(), { last: get().last, presets: get().presets, labels: get().labels });
  return {
    ...readCqModifier(browserStorage()),
    setLast(v) {
      set({ last: clean(v) });
      save();
    },
    setPreset(i, v) {
      if (i < 0 || i > 2) return;
      const presets = [...get().presets] as [string, string, string];
      presets[i] = clean(v);
      set({ presets });
      save();
    },
    editPreset(i, text, label) {
      if (i < 0 || i > 2) return false;
      const m = normalizeCqModifier(text);
      if (!isValidCqModifier(m)) return false;
      const presets = [...get().presets] as [string, string, string];
      const labels = [...get().labels] as [string, string, string];
      presets[i] = m;
      labels[i] = cleanLabel(label);
      set({ presets, labels });
      save();
      return true;
    },
  };
});
