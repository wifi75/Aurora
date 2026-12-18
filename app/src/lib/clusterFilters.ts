import { useEffect, useRef, useState } from 'react';
import { toList, type SpotFilters } from './cluster';
import { browserStorage } from './theme';

/** Dove si ricordano i filtri del riquadro DX Cluster (li usa anche il telefono). */
export const CLUSTER_FILTERS_KEY = 'aurora-cluster-filters';
const EVENT = 'aurora-cluster-filters';

/** I continenti di chi manda lo spot che la finestra delle opzioni offre (`mine` e' il proprio). */
export const SPOTTER_CONTINENTS = ['EU', 'NA', 'SA', 'AS', 'AF', 'OC'] as const;

/** I filtri banda/modo salvati nel riquadro cluster del PC (li usa anche il telefono). */
export function readFilters(): SpotFilters {
  const defaults: SpotFilters = { bands: [], modes: [], search: '', spotters: [], newOnly: false, showOwn: false, hideSkimmers: false };
  try {
    const raw = browserStorage()?.getItem(CLUSTER_FILTERS_KEY);
    if (!raw) return defaults;
    const p = JSON.parse(raw) as { bands?: unknown; band?: unknown; modes?: unknown; mode?: unknown; spotters?: unknown; newOnly?: unknown; showOwn?: unknown; hideSkimmers?: unknown };
    // le versioni precedenti salvavano una sola banda e un solo modo
    return { bands: toList(p.bands ?? p.band), modes: toList(p.modes ?? p.mode), search: '', spotters: toList(p.spotters), newOnly: p.newOnly === true, showOwn: p.showOwn === true, hideSkimmers: p.hideSkimmers === true };
  } catch {
    return defaults;
  }
}

/**
 * Salva i filtri (la ricerca per nominativo no: vale solo finche' il riquadro e' aperto) e lo dice a chi li mostra: il riquadro del cluster e la
 * finestra delle opzioni stanno in posti diversi e devono vedere le stesse scelte (#226).
 */
export function saveFilters(next: SpotFilters): void {
  try {
    browserStorage()?.setItem(
      CLUSTER_FILTERS_KEY,
      JSON.stringify({ bands: next.bands, modes: next.modes, spotters: next.spotters ?? [], newOnly: next.newOnly === true, showOwn: next.showOwn === true, hideSkimmers: next.hideSkimmers === true }),
    );
  } catch {
    // senza archivio i filtri non si ricordano, ma la finestra funziona lo stesso
  }
  window.dispatchEvent(new CustomEvent<SpotFilters>(EVENT, { detail: next }));
}

/** Quanti filtri della finestra delle opzioni sono accesi (chi manda lo spot, i miei spot, senza skimmer): non si vedono nella barra del riquadro. */
export function hiddenFilterCount(f: SpotFilters): number {
  return ((f.spotters ?? []).length > 0 ? 1 : 0) + (f.showOwn === true ? 1 : 0) + (f.hideSkimmers === true ? 1 : 0);
}

/**
 * I filtri di adesso: si aggiornano quando li cambia un altro punto della pagina (o un'altra finestra). La ricerca del chiamante non si salva e non si
 * perde quando cambia un filtro altrove.
 */
export function useSharedClusterFilters(): [SpotFilters, (next: SpotFilters) => void, (next: SpotFilters) => void] {
  const [filters, setFilters] = useState<SpotFilters>(readFilters);
  const latest = useRef(filters);
  latest.current = filters;
  useEffect(() => {
    const sync = (e: Event) => {
      const detail = e instanceof CustomEvent ? (e.detail as SpotFilters | undefined) : undefined;
      const stored = detail ?? readFilters();
      setFilters({ ...stored, search: latest.current.search });
    };
    window.addEventListener(EVENT, sync);
    window.addEventListener('storage', sync);
    return () => {
      window.removeEventListener(EVENT, sync);
      window.removeEventListener('storage', sync);
    };
  }, []);
  // il terzo valore cambia solo questo riquadro e non salva niente: serve alla ricerca per nominativo
  return [filters, (next) => {
    setFilters(next);
    saveFilters(next);
  }, setFilters];
}
