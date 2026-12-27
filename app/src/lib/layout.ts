import { useEffect, useState } from 'react';
import { browserStorage } from './theme';
export type PanelId = 'waterfall' | 'station' | 'tx' | 'cq' | 'all' | 'log' | 'cluster';
export type Zone = 'left' | 'right';

export interface Layout {
  left: PanelId[];
  right: PanelId[];
  /** Altezza scelta dall'utente per pannello, in pixel; assente = automatica. */
  heights: Partial<Record<PanelId, number>>;
  /** Quota di larghezza della colonna sinistra. */
  split: number;
  /** Pannelli ridotti alla sola barra del titolo. */
  collapsed: PanelId[];
  /** Pannelli tolti dalla schermata (Impostazioni › Finestre); assente nelle disposizioni salvate prima = nessuno. */
  hidden?: PanelId[];
  /** «Bande aperte» (il blocco della Stazione sotto il DX Cluster) tolto dalla schermata: non e' un `PanelId`, ha il suo segno. */
  bandsHidden?: boolean;
}

export const ALL_PANELS: readonly PanelId[] = ['waterfall', 'station', 'tx', 'cq', 'all', 'log', 'cluster'];
const KEY = 'aurora-layout';
/** Altezza predefinita dell'attivita' di banda: bassa, perche' la cascata resti in vista. */
const ALL_HEIGHT = 620;
/** Altezza predefinita della riga DX Cluster | Comandi. */
const CLUSTER_HEIGHT = 340;
const MIN_HEIGHT = 80;
const MAX_HEIGHT = 2000;
const MIN_SPLIT = 0.25;
const MAX_SPLIT = 0.85;

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem'> | null;

export function defaultLayout(): Layout {
  return { left: ['all', 'log', 'waterfall'], right: ['cluster', 'station', 'tx', 'cq'], heights: { all: ALL_HEIGHT, cluster: CLUSTER_HEIGHT }, split: 0.5, collapsed: [], hidden: [] };
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/** Sposta un pannello in una colonna a una posizione; ogni pannello resta presente una volta sola. */
export function movePanel(layout: Layout, id: PanelId, zone: Zone, index: number): Layout {
  const left = layout.left.filter((p) => p !== id);
  const right = layout.right.filter((p) => p !== id);
  const target = zone === 'left' ? left : right;
  target.splice(clamp(Math.trunc(index), 0, target.length), 0, id);
  return { ...layout, left, right };
}

export function resizePanel(layout: Layout, id: PanelId, height: number): Layout {
  return { ...layout, heights: { ...layout.heights, [id]: Math.round(clamp(height, MIN_HEIGHT, MAX_HEIGHT)) } };
}

export function clearHeight(layout: Layout, id: PanelId): Layout {
  const { [id]: _removed, ...heights } = layout.heights;
  return { ...layout, heights };
}

export function toggleCollapsed(layout: Layout, id: PanelId): Layout {
  const collapsed = layout.collapsed.includes(id) ? layout.collapsed.filter((p) => p !== id) : [...layout.collapsed, id];
  return { ...layout, collapsed };
}

/** Mostra o toglie un pannello dalla schermata della stazione. */
export function toggleHidden(layout: Layout, id: PanelId): Layout {
  const now = layout.hidden ?? [];
  return { ...layout, hidden: now.includes(id) ? now.filter((p) => p !== id) : [...now, id] };
}

/** Mostra o toglie «Bande aperte» dalla schermata della stazione. */
export function toggleBandsHidden(layout: Layout): Layout {
  return { ...layout, bandsHidden: !layout.bandsHidden };
}

export function setSplit(layout: Layout, split: number): Layout {
  return { ...layout, split: clamp(split, MIN_SPLIT, MAX_SPLIT) };
}

/** Disposizioni salvate prima delle finestre Log e DX Cluster: le nuove vanno al loro posto, accanto a quelle con cui stanno in coppia. */
function withNewPanels(left: unknown, right: unknown): { left: unknown; right: unknown } {
  if (!Array.isArray(left) || !Array.isArray(right)) return { left, right };
  let l: unknown[] = left;
  let r: unknown[] = right;
  const has = (id: string) => [...l, ...r].includes(id);
  if (!has('log')) {
    const at = l.indexOf('all');
    l = at < 0 ? [...l, 'log'] : [...l.slice(0, at + 1), 'log', ...l.slice(at + 1)];
  }
  if (!has('cluster')) {
    const at = r.indexOf('station');
    r = at < 0 ? ['cluster', ...r] : [...r.slice(0, at), 'cluster', ...r.slice(at)];
  }
  // la scheda DXCC (0.11.8) stava in un pannello suo: ora sta sotto il log, nello stesso pannello
  l = l.filter((p) => p !== 'dxcc');
  r = r.filter((p) => p !== 'dxcc');
  return { left: l, right: r };
}

function validPanels(left: unknown, right: unknown): left is PanelId[] {
  if (!Array.isArray(left) || !Array.isArray(right)) return false;
  const all = [...left, ...right];
  return all.length === ALL_PANELS.length && ALL_PANELS.every((p) => all.filter((x) => x === p).length === 1);
}

export function readLayout(storage: ReadableStorage): Layout {
  try {
    const raw = storage?.getItem(KEY);
    if (!raw) return defaultLayout();
    const parsed = JSON.parse(raw) as Record<string, unknown>;
    ({ left: parsed.left, right: parsed.right } = withNewPanels(parsed.left, parsed.right));
    if (!validPanels(parsed.left, parsed.right)) return defaultLayout();
    const heights: Layout['heights'] = {};
    if (typeof parsed.heights === 'object' && parsed.heights !== null) {
      for (const id of ALL_PANELS) {
        const h = (parsed.heights as Record<string, unknown>)[id];
        if (typeof h === 'number' && Number.isFinite(h)) heights[id] = Math.round(clamp(h, MIN_HEIGHT, MAX_HEIGHT));
      }
    }
    // la riga DX Cluster | Comandi ha sempre un'altezza: una disposizione salvata prima non ne aveva
    if (heights.cluster === undefined) heights.cluster = CLUSTER_HEIGHT;
    const split = typeof parsed.split === 'number' && Number.isFinite(parsed.split) ? clamp(parsed.split, MIN_SPLIT, MAX_SPLIT) : defaultLayout().split;
    const collapsed = Array.isArray(parsed.collapsed) ? ALL_PANELS.filter((p) => (parsed.collapsed as unknown[]).includes(p)) : [];
    const hidden = Array.isArray(parsed.hidden) ? ALL_PANELS.filter((p) => (parsed.hidden as unknown[]).includes(p)) : [];
    return { left: parsed.left as PanelId[], right: parsed.right as PanelId[], heights, split, collapsed, hidden, ...(parsed.bandsHidden === true ? { bandsHidden: true } : {}) };
  } catch {
    return defaultLayout();
  }
}

export function saveLayout(storage: WritableStorage, layout: Layout): void {
  try {
    storage?.setItem(KEY, JSON.stringify(layout));
  } catch {
    // senza archivio la disposizione non viene ricordata, ma l'interfaccia funziona lo stesso
  }
  // chi mostra la Stazione si aggiorna subito (prima leggeva la disposizione solo all'apertura: «Nascosto» non toglieva niente)
  try {
    window.dispatchEvent(new Event(CHANGED));
  } catch {
    // fuori dal browser (prove) non c'e' nessuno da avvisare
  }
}

const CHANGED = 'aurora-layout-changed';

/** La disposizione salvata, sempre aggiornata: cambia appena la si salva in questa pagina o in un'altra finestra di Aurora. */
export function useLayout(): Layout {
  const [layout, setLayout] = useState<Layout>(() => readLayout(browserStorage()));
  useEffect(() => {
    const update = (e: Event) => {
      if (e instanceof StorageEvent && e.key !== null && e.key !== KEY) return;
      setLayout(readLayout(browserStorage()));
    };
    window.addEventListener(CHANGED, update);
    window.addEventListener('storage', update);
    return () => {
      window.removeEventListener(CHANGED, update);
      window.removeEventListener('storage', update);
    };
  }, []);
  return layout;
}
