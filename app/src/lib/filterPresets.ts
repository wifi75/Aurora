import { create } from 'zustand';
import { defaultFilters, readFilters, useFilters, type Filters } from './filters';
import { browserStorage } from './theme';

const KEY = 'aurora-filter-presets';

/** Due posti per i filtri di Attivita' di banda; `null` = vuoto. */
export const PRESET_COUNT = 2;
export type PresetSlots = (Filters | null)[];

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

/** Le due scelte del motore che i preset ricordano (issue #183): «paese/griglia non confermati = nuovi». */
export const UNCONFIRMED_KEYS = { unconfirmedDxcc: 'newDXCCUnconfirmed', unconfirmedGrid: 'newGridUnconfirmed' } as const;

/** Lo stato attuale delle due scelte, letto dai valori delle impostazioni del motore. */
export const unconfirmedFromEngine = (values: Record<string, string> | undefined): Pick<Filters, 'unconfirmedDxcc' | 'unconfirmedGrid'> => ({
  unconfirmedDxcc: values?.[UNCONFIRMED_KEYS.unconfirmedDxcc] === 'true',
  unconfirmedGrid: values?.[UNCONFIRMED_KEYS.unconfirmedGrid] === 'true',
});

/** Le modifiche da mandare al motore per applicare un preset (un preset vecchio, senza le due voci, le spegne). */
export const presetEngineChanges = (preset: Filters): Record<string, string> => ({
  [UNCONFIRMED_KEYS.unconfirmedDxcc]: preset.unconfirmedDxcc ? 'true' : 'false',
  [UNCONFIRMED_KEYS.unconfirmedGrid]: preset.unconfirmedGrid ? 'true' : 'false',
});

const empty = (): PresetSlots => Array.from({ length: PRESET_COUNT }, () => null);

/** Rilegge un filtro salvato con le stesse regole dei filtri normali (valori sconosciuti scartati). */
const sanitize = (raw: unknown): Filters => readFilters({ getItem: () => JSON.stringify(raw) });

export function readPresets(storage: ReadableStorage): PresetSlots {
  const slots = empty();
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return slots;
    const parsed: unknown = JSON.parse(raw);
    if (!Array.isArray(parsed)) return slots;
    for (let i = 0; i < PRESET_COUNT; i++) {
      const item = parsed[i];
      slots[i] = item && typeof item === 'object' ? { ...sanitize(item), bypass: false } : null;
    }
  } catch {
    return empty();
  }
  return slots;
}

export function savePresets(storage: WritableStorage, slots: PresetSlots): void {
  try {
    storage?.setItem(KEY, JSON.stringify(slots));
  } catch {
    // senza archivio i preset non vengono ricordati, ma l'interfaccia funziona lo stesso
  }
}

interface PresetsState {
  slots: PresetSlots;
  /** Salva i filtri attuali nel posto `index`, con lo stato delle due scelte del motore se noto. */
  save(index: number, engine?: Pick<Filters, 'unconfirmedDxcc' | 'unconfirmedGrid'>): void;
  /** Applica il preset `index` ai filtri; ritorna i filtri applicati, o null se il posto e' vuoto. */
  apply(index: number): Filters | null;
  clear(index: number): void;
}

export const usePresets = create<PresetsState>((set, get) => ({
  slots: readPresets(browserStorage()),
  save(index, engine) {
    if (index < 0 || index >= PRESET_COUNT) return;
    const slots = [...get().slots];
    slots[index] = { ...useFilters.getState().filters, ...engine, bypass: false };
    savePresets(browserStorage(), slots);
    set({ slots });
  },
  apply(index) {
    const preset = get().slots[index];
    if (!preset) return null;
    const keep = useFilters.getState().filters.bypass;
    useFilters.getState().set({ ...defaultFilters(), ...preset, bypass: keep });
    return preset;
  },
  clear(index) {
    const slots = [...get().slots];
    slots[index] = null;
    savePresets(browserStorage(), slots);
    set({ slots });
  },
}));
