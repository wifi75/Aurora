import { useCallback, useEffect, useLayoutEffect, useRef, useState, type RefObject } from 'react';
import { layoutValid, loadLayout, normalizeLayout, sameLayout, saveLayout, type SstvLayout } from '../../lib/sstvLayout';
import { measureGrid, type GridMeasure } from './Movable';

export interface SstvGrid {
  /** La disposizione salvata (quella che si cambia con l'utente). */
  layout: SstvLayout;
  setLayout: (l: SstvLayout) => void;
  /** Quella mostrata: la salvata agganciata alla griglia, dentro l'area e senza sovrapposizioni. */
  shown: SstvLayout;
  /** La sezione su cui si misura (va messa come `ref` della scheda). */
  section: RefObject<HTMLElement | null>;
  measure: () => GridMeasure | null;
  commitLayout: (next: SstvLayout, back: SstvLayout) => void;
  /** C'e' una disposizione a mano salvata. */
  layoutSet: boolean;
  /** Rilegge la disposizione salvata (un'altra scheda puo' averla cambiata). */
  reload: () => void;
}

/**
 * Disposizione dei riquadri (immagine e sintonia) agganciata alla griglia: la stessa in Ricevi e in Trasmetti, con la stessa chiave salvata.
 * `present` dice se i riquadri ci sono; `refit` sono le misure che, cambiando, obbligano a riassestare la disposizione.
 */
export function useSstvGrid(present: boolean, refit: ReadonlyArray<unknown> = []): SstvGrid {
  // disposizione scelta a mano (larghezza e posto dei riquadri dell'immagine e della sintonia), ricordata nel browser
  const [layout, setLayout] = useState<SstvLayout>(loadLayout);
  const layoutSet = Object.keys(layout).length > 0;
  // quella mostrata: la salvata agganciata alla griglia, dentro l'area e senza sovrapposizioni (la salvata non si tocca finche' non la si cambia)
  const section = useRef<HTMLElement | null>(null);
  const [shown, setShown] = useState<SstvLayout>(layout);
  const shownRef = useRef(shown);
  const tries = useRef(0);
  const measure = useCallback(() => measureGrid(section.current, shownRef.current), []);
  const settle = useCallback(() => {
    const m = measure();
    const next = m ? normalizeLayout(layout, m.geo) : layout;
    if (sameLayout(next, shownRef.current)) {
      tries.current = 0;
      return;
    }
    // la larghezza dell'immagine sposta i posti naturali: si ripete finche' si ferma (al massimo qualche volta)
    if (tries.current++ >= 6) return;
    shownRef.current = next;
    setShown(next);
  }, [layout, measure]);
  useLayoutEffect(() => {
    tries.current = 0;
    settle();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [layout, settle, present, ...refit]);
  useLayoutEffect(() => {
    settle();
  }, [shown, settle]);
  useEffect(() => {
    const el = section.current;
    const main = el?.closest('.sstv-main');
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => {
      tries.current = 0;
      settle();
    });
    ro.observe(el);
    if (main) ro.observe(main);
    return () => ro.disconnect();
  }, [settle]);
  const commitLayout = (next: SstvLayout, back: SstvLayout) => {
    setLayout(next);
    saveLayout(next);
    // dopo il rilascio la pagina si riassesta (il blocco e' centrato e un'immagine piu' larga sposta tutto): se non torna valida si rimette com'era
    window.requestAnimationFrame(() => {
      const m = measure();
      if (!m) return;
      const { img, tune, bounds, fixed } = m.geo;
      if (!layoutValid([img?.cur, tune?.cur], bounds, fixed)) {
        setLayout(back);
        saveLayout(back);
      }
    });
  };
  const reload = () => setLayout(loadLayout());
  return { layout, setLayout, shown, section, measure, commitLayout, layoutSet, reload };
}
