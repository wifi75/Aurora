import { create } from 'zustand';
import { isLayoutKey } from './resetLayouts';
import { armSync, flushPending } from './syncSettings';
import { browserStorage } from './theme';

/**
 * Disposizioni delle finestre con un nome (#247): «FT8», «SSTV», «CW»... Ognuna e' una fotografia di TUTTE le disposizioni che Aurora
 * ricorda (finestre della pagina FT8, cascata, colonne, Satelliti, SSTV, contest): si sceglie con un pulsante nella barra in alto della
 * pagina FT8 (colore e nome a scelta) e si gestisce in Impostazioni › Aspetto e avvisi › Finestre. Tutto spento di base.
 * Si salvano nelle preferenze (`aurora.layouts`), quindi seguono l'utente come le altre disposizioni.
 */
export const LAYOUTS_KEY = 'aurora.layouts';
export const LAYOUTS_SHOW_KEY = 'aurora.layouts.show';
export const MAX_LAYOUTS = 12;
export const MAX_NAME = 24;

export interface NamedLayout {
  id: string;
  name: string;
  /** Colore del pulsante `#rrggbb`; `null` = quello di tutti i pulsanti. */
  color: string | null;
  /** Le voci del browser che descrivono la disposizione (chiave → valore). */
  data: Record<string, string>;
}

export type NameError = 'empty' | 'long' | 'dup' | 'full';

type Store = Pick<Storage, 'key' | 'length' | 'getItem' | 'setItem' | 'removeItem'>;

/** Le voci del browser che entrano in una disposizione con nome (le stesse del «riporta tutto all'inizio», piu' SSTV e contest). */
export function isSnapshotKey(key: string): boolean {
  return isLayoutKey(key) || key === 'aurora.sstv.layout' || key.startsWith('aurora.contest.layout.');
}

const HEX = /^#[0-9a-f]{6}$/i;

/** La fotografia delle disposizioni di adesso. */
export function takeSnapshot(storage: Store): Record<string, string> {
  const out: Record<string, string> = {};
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (key === null || !isSnapshotKey(key)) continue;
    const value = storage.getItem(key);
    if (value !== null) out[key] = value;
  }
  return out;
}

/** Rimette le disposizioni di una fotografia: toglie quelle di adesso che nella fotografia non c'erano (tornano quelle di partenza). */
export function applySnapshot(storage: Store, data: Record<string, string>): void {
  const gone: string[] = [];
  for (let i = 0; i < storage.length; i++) {
    const key = storage.key(i);
    if (key !== null && isSnapshotKey(key) && !(key in data)) gone.push(key);
  }
  for (const key of gone) storage.removeItem(key);
  for (const [key, value] of Object.entries(data)) if (isSnapshotKey(key)) storage.setItem(key, value);
}

/** Legge le disposizioni salvate; scarta le voci malformate e quelle che toccherebbero chiavi che non sono di disposizione. */
export function parseLayouts(raw: string | null): NamedLayout[] {
  if (!raw) return [];
  try {
    const list: unknown = JSON.parse(raw);
    if (!Array.isArray(list)) return [];
    const out: NamedLayout[] = [];
    const seen = new Set<string>();
    for (const item of list) {
      if (typeof item !== 'object' || item === null) continue;
      const { id, name, color, data } = item as Record<string, unknown>;
      if (typeof id !== 'string' || id === '' || seen.has(id) || typeof name !== 'string') continue;
      const clean = name.trim().slice(0, MAX_NAME);
      if (clean === '' || typeof data !== 'object' || data === null || Array.isArray(data)) continue;
      const entries = Object.entries(data as Record<string, unknown>).filter((e): e is [string, string] => typeof e[1] === 'string' && isSnapshotKey(e[0]));
      seen.add(id);
      out.push({ id, name: clean, color: typeof color === 'string' && HEX.test(color) ? color.toLowerCase() : null, data: Object.fromEntries(entries) });
      if (out.length >= MAX_LAYOUTS) break;
    }
    return out;
  } catch {
    return [];
  }
}

/** Il nome non va bene se e' vuoto, troppo lungo o gia' usato da un'altra disposizione (senza badare alle maiuscole). */
export function nameError(items: readonly NamedLayout[], name: string, exceptId?: string): NameError | null {
  const clean = name.trim();
  if (clean === '') return 'empty';
  if (clean.length > MAX_NAME) return 'long';
  const same = items.some((l) => l.id !== exceptId && l.name.toLowerCase() === clean.toLowerCase());
  if (same) return 'dup';
  if (exceptId === undefined && items.length >= MAX_LAYOUTS) return 'full';
  return null;
}

/** Il colore del testo (nero o bianco) che si legge sopra `#rrggbb`. */
export function inkFor(color: string): string {
  const n = parseInt(color.slice(1), 16);
  const r = (n >> 16) & 255;
  const g = (n >> 8) & 255;
  const b = n & 255;
  return (r * 299 + g * 587 + b * 114) / 1000 > 140 ? '#101418' : '#ffffff';
}

let counter = 0;
const newId = (): string => `${Date.now().toString(36)}${(counter++).toString(36)}${Math.random().toString(36).slice(2, 5)}`;

function readShow(storage: Pick<Storage, 'getItem'> | null): boolean {
  try {
    return storage?.getItem(LAYOUTS_SHOW_KEY) === '1';
  } catch {
    return false;
  }
}

function write(items: readonly NamedLayout[]): void {
  try {
    browserStorage()?.setItem(LAYOUTS_KEY, JSON.stringify(items));
  } catch {
    // senza archivio le disposizioni valgono fino alla chiusura della pagina
  }
}

interface LayoutsState {
  items: NamedLayout[];
  show: boolean;
  setShow(on: boolean): void;
  /** Salva la disposizione di adesso con questo nome; restituisce l'errore del nome, o `null` se e' andata bene. */
  add(name: string, color: string | null): NameError | null;
  /** Rimette nella disposizione la fotografia di adesso (il nome e il colore restano). */
  refresh(id: string): void;
  /** Cambia nome e colore; restituisce l'errore del nome. */
  edit(id: string, change: { name?: string; color?: string | null }): NameError | null;
  remove(id: string): void;
}

export const useNamedLayouts = create<LayoutsState>((set, get) => ({
  items: parseLayouts(browserStorage()?.getItem(LAYOUTS_KEY) ?? null),
  show: readShow(browserStorage()),
  setShow(on) {
    try {
      browserStorage()?.setItem(LAYOUTS_SHOW_KEY, on ? '1' : '0');
    } catch {
      // vale finche' resta aperta la finestra
    }
    set({ show: on });
  },
  add(name, color) {
    const err = nameError(get().items, name);
    if (err) return err;
    const storage = browserStorage();
    const item: NamedLayout = { id: newId(), name: name.trim(), color: color && HEX.test(color) ? color.toLowerCase() : null, data: storage ? takeSnapshot(storage) : {} };
    const items = [...get().items, item];
    write(items);
    set({ items });
    return null;
  },
  refresh(id) {
    const storage = browserStorage();
    if (!storage) return;
    const items = get().items.map((l) => (l.id === id ? { ...l, data: takeSnapshot(storage) } : l));
    write(items);
    set({ items });
  },
  edit(id, change) {
    if (change.name !== undefined) {
      const err = nameError(get().items, change.name, id);
      if (err) return err;
    }
    const items = get().items.map((l) =>
      l.id !== id
        ? l
        : {
            ...l,
            name: change.name !== undefined ? change.name.trim() : l.name,
            color: change.color === undefined ? l.color : change.color && HEX.test(change.color) ? change.color.toLowerCase() : null,
          },
    );
    write(items);
    set({ items });
    return null;
  },
  remove(id) {
    const items = get().items.filter((l) => l.id !== id);
    write(items);
    set({ items });
  },
}));

/**
 * Mette la disposizione scelta e ricarica la pagina (le finestre leggono la loro disposizione all'apertura, come per «Riporta tutte le finestre
 * alla disposizione iniziale»). Prima manda al server le voci cambiate, cosi' la scelta non si perde. Restituisce `false` se non esiste.
 */
export async function activateLayout(id: string, reload: () => void = () => window.location.reload()): Promise<boolean> {
  const layout = useNamedLayouts.getState().items.find((l) => l.id === id);
  const storage = browserStorage();
  if (!layout || !storage) return false;
  armSync();
  applySnapshot(storage, layout.data);
  await flushPending();
  reload();
  return true;
}
