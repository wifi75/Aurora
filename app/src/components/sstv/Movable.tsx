import { useLayoutEffect, useRef, useState, type CSSProperties, type PointerEvent as RPointerEvent, type ReactNode } from 'react';
import { useT } from '../../i18n';
import {
  clampInto,
  fitWidth,
  isValidSpot,
  maxImageWidth,
  placeRect,
  snapWidth,
  type GridGeo,
  type PanelId,
  type Rect,
  type SstvLayout,
} from '../../lib/sstvLayout';

export const WIDE_QUERY = '(min-width: 1180px) and (min-height: 640px)';

/** Le misure della pagina in pixel CSS (non del puntatore): `k` e' il rapporto tra pixel dello schermo e pixel CSS (zoom dell'interfaccia). */
export interface GridMeasure {
  k: number;
  geo: GridGeo;
}

/**
 * Misura i riquadri e gli ostacoli della ricezione. `applied` e' lo spostamento oggi applicato dal CSS: serve a risalire al posto naturale.
 * Ritorna `null` quando la disposizione a mano non vale (finestra stretta, finestra a parte, vista nascosta, nessuna misura): niente aggancio.
 */
export function measureGrid(section: HTMLElement | null, applied: SstvLayout): GridMeasure | null {
  if (!section || typeof window.matchMedia !== 'function' || !window.matchMedia(WIDE_QUERY).matches) return null;
  const main = section.closest<HTMLElement>('.sstv-main');
  const page = section.closest<HTMLElement>('.sstv-page');
  if (!main || !page || page.classList.contains('sstv-page--solo') || section.getClientRects().length === 0) return null;
  const mr = main.getBoundingClientRect();
  const k = main.offsetWidth > 0 && mr.width > 0 ? mr.width / main.offsetWidth : 1;
  const rect = (el: Element): Rect => {
    const r = el.getBoundingClientRect();
    return { x: r.left / k, y: r.top / k, w: r.width / k, h: r.height / k };
  };
  // l'area utile e' ristretta di 1 px per lato: gli spostamenti sono interi e un riquadro che sfora anche di mezzo pixel fa comparire le barre
  const bounds: Rect = { x: mr.left / k + main.clientLeft + 1, y: mr.top / k + main.clientTop + 1, w: main.clientWidth - 2, h: main.clientHeight - 2 };
  if (bounds.w <= 0 || bounds.h <= 0) return null;
  const rem = parseFloat(getComputedStyle(main).fontSize) || 16;
  const gap = 0.8 * rem;
  const item = (id: PanelId) => {
    const el = section.querySelector<HTMLElement>(`.sstv-movable--${id}`);
    if (!el) return undefined;
    const cur = rect(el);
    if (cur.w <= 0 || cur.h <= 0) return undefined;
    const nat: Rect = { ...cur, x: cur.x - (applied[`${id}X` as const] ?? 0), y: cur.y - (applied[`${id}Y` as const] ?? 0) };
    return id === 'img'
      ? { cur, nat, ratio: cur.h / cur.w, fixedSize: el.querySelector('.sstv-screen--native') !== null }
      : { cur, nat };
  };
  const img = item('img');
  const tune = item('tune');
  const bar = section.querySelector('.sstv-statusbar');
  const aside = section.querySelector('.sstv-rx-aside');
  const menu = page.querySelector('.sstv-menu');
  const barR = bar ? rect(bar) : null;
  const asideR = aside ? rect(aside) : null;
  const menuR = menu ? rect(menu) : null;
  // in Trasmetti l'anteprima (non spostabile) e la scheda a destra sono ostacoli fissi come nella ricezione l'immagine e la scheda dei dati
  const previewR = [...section.querySelectorAll('.sstv-previewcard, .sstv-tabs-panel')].map(rect);
  const fixed = [barR, asideR, menuR, ...previewR].filter((r): r is Rect => r !== null && r.w > 0 && r.h > 0);
  const belowH = (tune ? tune.cur.h + gap : 0) + (barR ? barR.h + gap : 0);
  return { k, geo: { bounds, gap, fixed, belowH, asideW: asideR?.w ?? 0, img, tune } };
}

type Live = { x?: number; y?: number; w?: number; ghost?: Rect; at?: Rect };

/**
 * Un riquadro che si sposta (trascinando la striscia in alto) e si allarga o stringe (trascinando il bordo destro). Solo con schermo grande:
 * sotto la misura del CSS (finestre strette, telefono) le maniglie spariscono e la disposizione a mano non si applica.
 * Come nella dashboard di Zabbix: mentre si trascina il rettangolo tratteggiato mostra dove il riquadro si fermera' (passi di griglia, bordi dei
 * vicini, mai fuori dall'area, mai sopra un altro riquadro); lasciando il mouse il riquadro va li'.
 * Le misure arrivano al CSS come variabili --mv-w, --mv-x, --mv-y; il riquadro che contiene l'immagine tiene sempre il suo rapporto.
 */
export function Movable({
  id,
  layout,
  onCommit,
  measure,
  children,
}: {
  id: PanelId;
  /** Quel che e' mostrato ora (salvato e ripulito). */
  layout: SstvLayout;
  /** Una disposizione nuova scelta dall'utente (a mouse rilasciato); `back` e' quella da rimettere se non risultasse valida. */
  onCommit: (next: SstvLayout, back: SstvLayout) => void;
  measure: () => GridMeasure | null;
  children: ReactNode;
}) {
  const t = useT();
  const box = useRef<HTMLDivElement>(null);
  const [live, setLive] = useState<Live | null>(null);
  const kw = `${id}W` as const;
  const kx = `${id}X` as const;
  const ky = `${id}Y` as const;
  // trascinando il bordo destro di un riquadro gia' spostato a mano il suo bordo sinistro resta dov'e': il blocco e' centrato e un riquadro piu'
  // largo sposterebbe il posto naturale di tutto (e il riquadro scivolerebbe via dall'aggancio)
  const pin = useRef<{ x: number; k: number } | null>(null);
  const liveRef = useRef<Live | null>(null);
  liveRef.current = live;
  useLayoutEffect(() => {
    const p = pin.current;
    const el = box.current;
    if (!p || !el || live?.w === undefined) return;
    const dx = p.x - el.getBoundingClientRect().left / p.k;
    if (Math.abs(dx) > 0.5) setLive((l) => (l ? { ...l, x: Math.round((l.x ?? layout[kx] ?? 0) + dx) } : l));
  }, [live?.w, live?.x, layout, kx]);
  const w = live?.w ?? layout[kw];
  const x = live?.x ?? layout[kx];
  const y = live?.y ?? layout[ky];
  const style = {
    ...(w !== undefined ? { '--mv-w': `${w}px` } : {}),
    ...(x !== undefined ? { '--mv-x': `${x}px` } : {}),
    ...(y !== undefined ? { '--mv-y': `${y}px` } : {}),
  } as CSSProperties;

  // dal puntatore ai pixel CSS: con lo zoom dell'interfaccia le due misure differiscono
  const drag = (e: RPointerEvent<HTMLElement>, k: number, step: (dx: number, dy: number) => void, done: () => void) => {
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const sx = e.clientX;
    const sy = e.clientY;
    const move = (ev: PointerEvent) => step((ev.clientX - sx) / k, (ev.clientY - sy) / k);
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
      target.removeEventListener('pointercancel', up);
      done();
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
    target.addEventListener('pointercancel', up);
  };
  // gli ostacoli di un riquadro: la riga di stato, la scheda a destra, il menu e l'altro riquadro
  const context = (m: GridMeasure) => {
    const other = m.geo[id === 'img' ? 'tune' : 'img']?.cur;
    return [...m.geo.fixed, ...(other ? [other] : [])];
  };

  const startMove = (e: RPointerEvent<HTMLElement>) => {
    const m = measure();
    const it = m?.geo[id];
    if (!m || !it) return;
    const { bounds, gap } = m.geo;
    const obstacles = context(m);
    const start = it.cur;
    let last = start;
    drag(
      e,
      m.k,
      (dx, dy) => {
        // il riquadro segue il mouse (restando dentro l'area); il tratteggio mostra dove si fermera'
        const free = clampInto({ ...start, x: start.x + dx, y: start.y + dy }, bounds);
        const res = placeRect(free, { bounds, obstacles, targets: obstacles, gap, fallback: start });
        last = res.rect;
        setLive({ x: Math.round(free.x - it.nat.x), y: Math.round(free.y - it.nat.y), ghost: res.rect, at: free });
      },
      () => {
        setLive(null);
        onCommit({ ...layout, [kx]: Math.round(last.x - it.nat.x), [ky]: Math.round(last.y - it.nat.y) }, layout);
      },
    );
  };
  const startResize = (e: RPointerEvent<HTMLElement>) => {
    const m = measure();
    const it = m?.geo[id];
    if (!m || !it || it.fixedSize) return;
    const { bounds, gap } = m.geo;
    const obstacles = context(m);
    const cur = it.cur;
    const cap = id === 'img' && it.ratio ? maxImageWidth({ bounds, gap, asideW: m.geo.asideW, belowH: m.geo.belowH, ratio: it.ratio }) : bounds.w;
    const hAt = (v: number) => (it.ratio ? v * it.ratio : cur.h);
    let last = Math.round(cur.w);
    pin.current = layout[kx] !== undefined ? { x: cur.x, k: m.k } : null;
    drag(
      e,
      m.k,
      (dx) => {
        const want = snapWidth(cur, cur.w + dx, obstacles, bounds, gap, Math.min(cap, bounds.x + bounds.w - cur.x));
        last = fitWidth(want, (v) => isValidSpot({ ...cur, w: v, h: hAt(v) }, bounds, obstacles), last);
        setLive({ w: last });
      },
      () => {
        const px = pin.current ? liveRef.current?.x : undefined;
        pin.current = null;
        setLive(null);
        onCommit({ ...layout, [kw]: last, ...(px !== undefined ? { [kx]: px } : {}) }, layout);
      },
    );
  };
  const moved = x !== undefined || y !== undefined;
  const g = live?.ghost;
  const at = live?.at;
  return (
    <div ref={box} className={`sstv-movable sstv-movable--${id}${moved ? ' is-moved' : ''}${live ? ' is-dragging' : ''}`} style={style}>
      <div className="sstv-grip" title={t('sstv.layout.move')} onPointerDown={startMove} aria-hidden="true" />
      {children}
      <div className="sstv-rs" title={t('sstv.layout.resize')} onPointerDown={startResize} aria-hidden="true" />
      {g && at ? <div className="sstv-ghost" style={{ left: g.x - at.x, top: g.y - at.y, width: g.w, height: g.h }} aria-hidden="true" /> : null}
    </div>
  );
}
