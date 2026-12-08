import { useRef, type CSSProperties, type PointerEvent as RPointerEvent, type ReactNode } from 'react';
import { useT } from '../../i18n';

/** Disposizione scelta a mano dei riquadri della ricezione: larghezza (px) e spostamento (px) di ognuno; manca = misura di fabbrica. */
export type SstvLayout = Partial<Record<'imgW' | 'imgX' | 'imgY' | 'tuneW' | 'tuneX' | 'tuneY', number>>;

export const LAYOUT_KEY = 'aurora.sstv.layout';
const MIN_W = 220;
const MAX_W = 1600;
const MAX_MOVE = 1200;
const KEYS = ['imgW', 'imgX', 'imgY', 'tuneW', 'tuneX', 'tuneY'] as const;

export function loadLayout(): SstvLayout {
  try {
    const raw = JSON.parse(window.localStorage.getItem(LAYOUT_KEY) ?? '{}') as Record<string, unknown>;
    const out: SstvLayout = {};
    for (const k of KEYS) {
      const v = raw[k];
      if (typeof v === 'number' && Number.isFinite(v)) out[k] = v;
    }
    return out;
  } catch {
    return {};
  }
}

export function saveLayout(l: SstvLayout): void {
  try {
    // anche vuota si scrive (non si toglie la chiave): le preferenze si copiano sul server solo se cambiano per scrittura
    window.localStorage.setItem(LAYOUT_KEY, JSON.stringify(l));
  } catch {
    // senza archivio la disposizione vale solo finche' la pagina e' aperta
  }
}

const clamp = (v: number, lo: number, hi: number) => Math.min(hi, Math.max(lo, v));

/**
 * Un riquadro che si sposta (trascinando la striscia in alto) e si allarga o stringe (trascinando il bordo destro). Solo con schermo grande:
 * sotto la misura del CSS (finestre strette, telefono) le maniglie spariscono e la disposizione a mano non si applica.
 * Le misure arrivano al CSS come variabili --mv-w, --mv-x, --mv-y; il riquadro che contiene l'immagine tiene sempre il suo rapporto.
 */
export function Movable({ id, layout, onLayout, children }: { id: 'img' | 'tune'; layout: SstvLayout; onLayout: (l: SstvLayout) => void; children: ReactNode }) {
  const t = useT();
  const box = useRef<HTMLDivElement>(null);
  const kw = `${id}W` as const;
  const kx = `${id}X` as const;
  const ky = `${id}Y` as const;
  const w = layout[kw];
  const x = layout[kx];
  const y = layout[ky];
  const style = {
    ...(w !== undefined ? { '--mv-w': `${w}px` } : {}),
    ...(x !== undefined ? { '--mv-x': `${x}px` } : {}),
    ...(y !== undefined ? { '--mv-y': `${y}px` } : {}),
  } as CSSProperties;

  // dal puntatore ai pixel CSS: con lo zoom dell'interfaccia le due misure differiscono
  const scale = () => {
    const el = box.current;
    return el && el.offsetWidth > 0 ? el.getBoundingClientRect().width / el.offsetWidth || 1 : 1;
  };
  const drag = (e: RPointerEvent<HTMLElement>, apply: (dx: number, dy: number) => SstvLayout) => {
    e.preventDefault();
    const target = e.currentTarget;
    target.setPointerCapture(e.pointerId);
    const sx = e.clientX;
    const sy = e.clientY;
    const k = scale();
    let last: SstvLayout = layout;
    const move = (ev: PointerEvent) => {
      last = apply((ev.clientX - sx) / k, (ev.clientY - sy) / k);
      onLayout(last);
    };
    const up = () => {
      target.removeEventListener('pointermove', move);
      target.removeEventListener('pointerup', up);
      target.removeEventListener('pointercancel', up);
      saveLayout(last);
    };
    target.addEventListener('pointermove', move);
    target.addEventListener('pointerup', up);
    target.addEventListener('pointercancel', up);
  };
  const startMove = (e: RPointerEvent<HTMLElement>) => {
    const x0 = x ?? 0;
    const y0 = y ?? 0;
    drag(e, (dx, dy) => ({ ...layout, [kx]: Math.round(clamp(x0 + dx, -MAX_MOVE, MAX_MOVE)), [ky]: Math.round(clamp(y0 + dy, -MAX_MOVE, MAX_MOVE)) }));
  };
  const startResize = (e: RPointerEvent<HTMLElement>) => {
    const el = box.current;
    const w0 = w ?? (el ? el.offsetWidth : 400);
    drag(e, (dx) => ({ ...layout, [kw]: Math.round(clamp(w0 + dx, MIN_W, MAX_W)) }));
  };
  const moved = x !== undefined || y !== undefined;
  return (
    <div ref={box} className={`sstv-movable sstv-movable--${id}${moved ? ' is-moved' : ''}`} style={style}>
      <div className="sstv-grip" title={t('sstv.layout.move')} onPointerDown={startMove} aria-hidden="true" />
      {children}
      <div className="sstv-rs" title={t('sstv.layout.resize')} onPointerDown={startResize} aria-hidden="true" />
    </div>
  );
}
