import type { DashItem, DashSpec } from './dashGrid';
import { loadDashLayout, parseDashLayout, saveDashLayout, serializeDashLayout, type DashLayoutRules, type StoredLayout } from './dashLayout';

export type { StoredLayout } from './dashLayout';

/** Memoria della disposizione delle schede della pagina Satelliti. */
export const SAT_LAYOUT_KEY = 'aurora.sat.layout';
/** Versione dello schema salvato: se cambia, la disposizione salvata si scarta. */
export const SAT_LAYOUT_VERSION = 10;

export const SAT_WIDGET_IDS = ['map', 'list', 'data', 'pass', 'ant', 'dop', 'rot', 'all', 'info', 'spec'] as const;
export type SatWidgetId = (typeof SAT_WIDGET_IDS)[number];

/** Dimensioni minime (colonne x righe) di ogni scheda, le piu' piccole che il contenuto sopporta (oltre scorre dentro la scheda); la cartina ha le proporzioni fisse 2/1. L'altezza vera segue il contenuto. */
export const SAT_MINS: Record<SatWidgetId, Pick<DashSpec, 'minW' | 'minH'>> = {
  map: { minW: 3, minH: 3 },
  list: { minW: 2, minH: 3 },
  data: { minW: 2, minH: 3 },
  pass: { minW: 3, minH: 3 },
  ant: { minW: 2, minH: 3 },
  dop: { minW: 2, minH: 3 },
  rot: { minW: 2, minH: 3 },
  all: { minW: 3, minH: 3 },
  info: { minW: 2, minH: 2 },
  spec: { minW: 2, minH: 3 },
};

/** Larghezza massima (colonne) delle schede con poco contenuto: non si allargano oltre, nemmeno col riempimento a destra. */
export const SAT_MAX_COLS: Partial<Record<SatWidgetId, number>> = { data: 5, list: 5, ant: 5, dop: 5, rot: 5, info: 5, spec: 6, pass: 8, all: 8 };

/** Altezza massima (righe) che una scheda prende dal contenuto: oltre, scorre dentro la scheda. */
export const SAT_MAX_ROWS: Record<SatWidgetId, number> = { map: 40, list: 10, data: 12, pass: 9, ant: 9, dop: 16, rot: 12, all: 9, info: 10, spec: 8 };

/** Disposizione di partenza: a sinistra la cartina (8 colonne) e sotto i due passaggi affiancati (4 + 4); a destra, in 4 colonne, dati, elenco, Doppler e rotore, informazioni. Le altezze vere seguono il contenuto. */
export function defaultLayout(): DashItem[] {
  // la disposizione scelta dal proprietario (2026-11-30): la cartina a sinistra, a destra antenna e Doppler in alto, poi elenco, rotore e dati; sotto la cartina i due passaggi e le informazioni
  return [
    { id: 'map', x: 0, y: 0, w: 8, h: 15, userH: true },
    { id: 'ant', x: 8, y: 0, w: 2, h: 10, userH: true },
    { id: 'dop', x: 10, y: 0, w: 2, h: 6, userH: true },
    { id: 'rot', x: 10, y: 6, w: 2, h: 9, userH: true },
    { id: 'list', x: 8, y: 10, w: 2, h: 14, userH: true },
    { id: 'data', x: 10, y: 15, w: 2, h: 9, userH: true },
    { id: 'pass', x: 0, y: 15, w: 3, h: 7, userH: true },
    { id: 'all', x: 3, y: 15, w: 5, h: 7, userH: true },
    { id: 'info', x: 0, y: 22, w: 5, h: 2 },
    { id: 'spec', x: 5, y: 22, w: 3, h: 4, userH: true },
  ];
}

const RULES: DashLayoutRules = {
  version: SAT_LAYOUT_VERSION,
  accepts: (id) => (SAT_WIDGET_IDS as readonly string[]).includes(id),
  mins: (id) => SAT_MINS[id as SatWidgetId],
  maxCols: (id) => SAT_MAX_COLS[id as SatWidgetId] ?? 12,
  exact: SAT_WIDGET_IDS,
};

/** Legge e controlla la disposizione salvata; null se manca, e' corrotta, di un'altra versione o non ha tutte e sole le schede note. */
export const parseLayout = (raw: string | null): StoredLayout | null => parseDashLayout(raw, RULES);

export const serializeLayout = (l: StoredLayout): string => serializeDashLayout(l, RULES);

/** Lo schema precedente (versione 9, senza la scheda dello spettro): chi aveva una disposizione sua la tiene e la scheda nuova si aggiunge in fondo. */
const LEGACY_V9: DashLayoutRules = {
  ...RULES,
  version: 9,
  accepts: (id) => (SAT_WIDGET_IDS as readonly string[]).includes(id) && id !== 'spec',
  exact: SAT_WIDGET_IDS.filter((id) => id !== 'spec'),
};

/** La disposizione della versione 9 con in piu' la scheda dello spettro, sotto a tutte; null se manca o non e' valida. */
export function migrateV9(raw: string | null): StoredLayout | null {
  const old = parseDashLayout(raw, LEGACY_V9);
  if (!old) return null;
  const bottom = old.items.reduce((m, i) => Math.max(m, i.y + (i.h ?? SAT_MINS[i.id as SatWidgetId].minH)), 0);
  return { ...old, items: [...old.items, { id: 'spec', x: 0, y: bottom, w: 5, h: 4, userH: true }] };
}

/** La disposizione salvata nel browser (anche quella dello schema precedente), o quella di partenza. */
export function loadLayout(): StoredLayout {
  const now = loadDashLayout(SAT_LAYOUT_KEY, RULES);
  if (now) return now;
  try {
    return migrateV9(window.localStorage.getItem(SAT_LAYOUT_KEY)) ?? { items: defaultLayout(), locked: false };
  } catch {
    return { items: defaultLayout(), locked: false };
  }
}

export function saveLayout(l: StoredLayout): void {
  saveDashLayout(SAT_LAYOUT_KEY, l, RULES);
}
