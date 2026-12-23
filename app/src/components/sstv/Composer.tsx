import { createPortal } from 'react-dom';
import { markToneOnly } from '../../lib/sstvBus';
import { useCallback, useEffect, useLayoutEffect, useMemo, useRef, useState, type CSSProperties, type PointerEvent as RPointerEvent, type ReactNode, } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { ApiError, deleteSstvTxPhotos, getSstvTxFolder, getSstvTxPhoto, sstvTxPhotoUrl, sstvAbort, sstvTransmit, sstvTransmitTone, SSTV_DIGITAL_MODE, type SstvSnapshot } from '../../api/client';
import { DigitalTuning } from './DigitalTuning';
import { Movable } from './Movable';
import { useSstvGrid } from './useSstvGrid';
import { saveLayout } from '../../lib/sstvLayout';
import { DigitalAdvancedMenu, DigitalModeFields, familyOf } from './Digital';
import { useT, type Key } from '../../i18n';
import {
  angleFrom,
  duplicateLayer,
  emptyComposition,
  FONTS,
  imageLayer,
  formatDuration,
  modeLabel,
  historyPush,
  historyRedo,
  historyStart,
  historyUndo,
  MACRO_KEYS,
  moveLayer,
  reorderLayer,
  NEUTRAL_ADJUST,
  PALETTES,
  parseTemplates,
  pointInRotatedRect,
  presetLayers,
  shapeLayer,
  SSTV_DRAG_TYPE,
  textLayer,
  updateLayer,
  ZOOM_MAX,
  ZOOM_MIN,
  zoomAround,
  type Background,
  type Composition,
  type Fill,
  type ImageLayer,
  type Layer,
  type SavedTemplate,
  type ShapeLayer,
  type TextLayer,
  type TokenContext,
} from '../../lib/sstv';
import { TemplateThumb } from './TemplateThumb';
import { boxPoint, fontString, layerBox, loadImageFile, renderComposition } from '../../lib/sstvRender';
import { browserStorage } from '../../lib/theme';
import { askConfirm } from '../ConfirmHost';
import { useStatusPick } from '../../state/station';
import { useSstvMode } from '../../lib/sstvMode';

const TEMPLATES_KEY = 'aurora.sstv.templates';
const TAB_KEY = 'aurora.sstv.composerTab';
/** «Dimensione reale» dell'anteprima in Trasmetti: '1' accesa. */
const NATIVE_KEY = 'aurora.sstv.txNative';

/** Le schede del pannello a destra dell'anteprima. */
export const COMPOSER_TABS = ['photo', 'adjust', 'layers', 'templates'] as const;
export type ComposerTab = (typeof COMPOSER_TABS)[number];
const tabLabel: Record<ComposerTab, Key> = { photo: 'sstv.tab.photo', adjust: 'sstv.tab.adjust', layers: 'sstv.layers', templates: 'sstv.tpl.title' };
const tabTip: Record<ComposerTab, Key> = { photo: 'sstv.tab.photo.tip', adjust: 'sstv.tab.adjust.tip', layers: 'sstv.tab.layers.tip', templates: 'sstv.tab.templates.tip' };

/** La scheda ricordata nel browser (la prima volta «Foto»). */
function loadTab(): ComposerTab {
  try {
    const v = browserStorage()?.getItem(TAB_KEY);
    return COMPOSER_TABS.find((k) => k === v) ?? 'photo';
  } catch {
    return 'photo';
  }
}

export interface IncomingImage {
  blob: Blob;
  call?: string | null;
  /** Cresce a ogni richiesta, anche con la stessa immagine. */
  seq: number;
  /** «Rispondi con la sua foto»: l'immagine non diventa lo sfondo ma un riquadro (con cornice) sopra l'immagine da trasmettere. */
  asPicture?: boolean;
}

type Drag =
  | { kind: 'move'; id: string; dx: number; dy: number; before: Composition }
  | { kind: 'resize'; id: string; before: Composition; cx: number; cy: number; base: number; startDist: number; w0: number; h0: number }
  | { kind: 'rotate'; id: string; before: Composition; cx: number; cy: number }
  | { kind: 'pan'; before: Composition; x: number; y: number; panX: number; panY: number };

/** Occhio aperto (livello visibile) o barrato (nascosto): si capisce senza leggere il suggerimento. */
function EyeIcon({ off }: { off: boolean }) {
  return (
    <svg viewBox="0 0 24 24" width="15" height="15" fill="none" stroke="currentColor" strokeWidth="2" strokeLinecap="round" strokeLinejoin="round" aria-hidden="true">
      <path d="M2 12s3.6-7 10-7 10 7 10 7-3.6 7-10 7S2 12 2 12z" />
      <circle cx="12" cy="12" r="3" />
      {off ? <path d="M3 3l18 18" /> : null}
    </svg>
  );
}

/** Tipo del trascinamento di una riga dell'elenco dei livelli. */
const SSTV_LAYER_DRAG = 'application/x-aurora-sstv-layer';
const COMP_KEY = 'aurora.sstv.composition';

/** La composizione di lavoro ricordata nel browser (senza la foto ricevuta, che dipende dall'ultima arrivata), cosi' livelli nascosti e testi restano riaprendo la pagina. */
function loadComposition(): Composition {
  try {
    const raw = browserStorage()?.getItem(COMP_KEY);
    if (raw) {
      const c: unknown = JSON.parse(raw);
      if (c && typeof c === 'object' && Array.isArray((c as Composition).layers) && typeof (c as Composition).background === 'object' && (c as Composition).background !== null) {
        const comp = c as Composition;
        return { ...comp, layers: comp.layers.filter((l) => l && l.kind !== 'image') };
      }
    }
  } catch {
    // dato rovinato: si riparte dal modello CQ
  }
  return { ...emptyComposition(), layers: presetLayers('cq') };
}

function loadTemplates(): SavedTemplate[] {
  try {
    return parseTemplates(browserStorage()?.getItem(TEMPLATES_KEY) ?? null);
  } catch {
    return [];
  }
}

/** Il compositore: foto di sfondo inquadrata, livelli di testo e forme, modelli, anteprima alla risoluzione del modo, «Trasmetti». */
export function Composer({ snap, incoming, onChanged, sendRequest, lastReceived, loadReceived, barSlots, barActive = true, tuning }: { /** La striscia di sintonia della ricezione (la stessa di Ricevi), sotto l'anteprima finche' non si trasmette. */ tuning?: ReactNode; barSlots?: { mode: HTMLElement | null; tx: HTMLElement | null; edit: HTMLElement | null }; barActive?: boolean; snap: SstvSnapshot; incoming: IncomingImage | null; onChanged: () => void; sendRequest?: number; lastReceived?: () => Promise<Blob | null>; loadReceived?: (id: string) => Promise<Blob | null> }) {
  const t = useT();
  const station = useStatusPick(['de_call', 'de_grid', 'dx_call', 'report']);
  // il modo di trasmissione segue quello della ricezione (scelto o dell'ultima immagine in arrivo); si puo' sempre cambiare a mano
  const rxMode = useSstvMode((s) => s.rxMode);
  const [modeId, setModeId] = useState(rxMode ?? snap.settings.lock_mode ?? snap.settings.default_mode);
  useEffect(() => {
    if (rxMode && snap.modes.some((m) => m.id === rxMode)) setModeId(rxMode);
  }, [rxMode, snap.modes]);
  const mode = snap.modes.find((m) => m.id === modeId) ?? snap.modes[0];
  // in digitale (HamDRM) l'immagine e' 320x240 e al posto del modo si scelgono robustezza e banda
  const digital = familyOf(snap) === 'digital';
  const canTransmit = snap.can_transmit && (!digital || snap.digital_tx_available === true);
  const W = digital ? 320 : mode?.width ?? 320;
  const H = digital ? 240 : mode?.height ?? 256;
  const [hist, setHist] = useState(() => historyStart<Composition>(loadComposition()));
  const comp = hist.present;
  const [selected, setSelected] = useState<string | null>(null);
  const [tab, setTab] = useState<ComposerTab>(loadTab);
  useEffect(() => {
    try {
      browserStorage()?.setItem(TAB_KEY, tab);
    } catch {
      // niente memoria del browser: la scheda si sceglie di nuovo
    }
  }, [tab]);
  useEffect(() => {
    try {
      browserStorage()?.setItem(COMP_KEY, JSON.stringify({ ...comp, layers: comp.layers.filter((l) => l.kind !== 'image') }));
    } catch {
      // niente memoria del browser: la composizione non si ricorda
    }
  }, [comp]);
  // «Dimensione reale» (#189): l'anteprima ai pixel veri del modo (W x H), con scorrimento se non entra; spenta = adattata al riquadro. Si ricorda
  const [native, setNative] = useState<boolean>(() => {
    try {
      return browserStorage()?.getItem(NATIVE_KEY) === '1';
    } catch {
      return false;
    }
  });
  const toggleNative = () =>
    setNative((on) => {
      try {
        browserStorage()?.setItem(NATIVE_KEY, on ? '0' : '1');
      } catch {
        // senza archivio la scelta non si ricorda, ma l'anteprima cambia lo stesso
      }
      return !on;
    });
  const [bg, setBg] = useState<HTMLCanvasElement | null>(null);
  // l'ultima foto ricevuta portata qui con «Rispondi con la sua foto» (i pixel non stanno nella composizione, che e' solo numeri)
  const [rxPic, setRxPic] = useState<HTMLCanvasElement | null>(null);
  const [call, setCall] = useState('');
  const [problem, setProblem] = useState('');
  const [dropping, setDropping] = useState(false);
  // riordino delle righe dell'elenco trascinandole: quale riga si porta e dove cadrebbe
  const [rowDrag, setRowDrag] = useState<{ id: string; over: string | null; above: boolean } | null>(null);
  const [templates, setTemplates] = useState<SavedTemplate[]>(loadTemplates);
  const [fontsTick, setFontsTick] = useState(0);
  const canvas = useRef<HTMLCanvasElement>(null);
  const overlay = useRef<HTMLCanvasElement>(null);
  const stage = useRef<HTMLDivElement>(null);
  const fileInput = useRef<HTMLInputElement>(null);
  const drag = useRef<Drag | null>(null);
  const lastEdit = useRef<{ key: string; at: number }>({ key: '', at: 0 });

  const theirCall = (call || station?.dx_call || '').toUpperCase();
  const tokens: TokenContext = useMemo(
    () => ({ mycall: station?.de_call, call: theirCall, rst: station?.report || null, grid: station?.de_grid, mode: mode?.name }),
    [station?.de_call, station?.de_grid, station?.report, theirCall, mode?.name],
  );

  /** Modifica con annulla: i cambi a raffica dello stesso campo (cursori) diventano un passo solo. */
  const commit = useCallback((next: Composition, key = '') => {
    const now = Date.now();
    const coalesce = key !== '' && lastEdit.current.key === key && now - lastEdit.current.at < 800;
    lastEdit.current = { key, at: now };
    setHist((h) => (coalesce ? { ...h, present: next } : historyPush(h, next)));
  }, []);
  const setLive = (next: Composition) => setHist((h) => ({ ...h, present: next }));

  // i caratteri inclusi si caricano quando servono: poi si ridisegna
  useEffect(() => {
    // la stessa descrizione del disegno (peso e corsivo compresi), cosi' si misura con il carattere vero e non con il ripiego
    const fonts = new Set(comp.layers.filter((l): l is TextLayer => l.kind === 'text').map((l) => fontString(l, 32)));
    let gone = false;
    Promise.all([...fonts].map((f) => document.fonts?.load(f).catch(() => [])))
      .then(() => {
        if (!gone) setFontsTick((n) => n + 1);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, [comp.layers]);

  // #189: su Linux (WebKitGTK) un canvas dentro una scheda nascosta (display:none) puo' perdere i pixel; tornando alla scheda
  // o quando il motore restituisce il contesto si ridisegna tutto, invece di lasciare l'anteprima vuota
  const [repaintTick, setRepaintTick] = useState(0);
  useEffect(() => {
    const c = canvas.current;
    if (!c) return;
    const again = () => setRepaintTick((n) => n + 1);
    c.addEventListener('contextrestored', again);
    return () => c.removeEventListener('contextrestored', again);
  }, []);

  // disegno dell'immagine vera (quella che si trasmette)
  useLayoutEffect(() => {
    const c = canvas.current;
    const ctx = c?.getContext('2d');
    if (!c || !ctx) return;
    if (c.width !== W) c.width = W;
    if (c.height !== H) c.height = H;
    renderComposition(ctx, comp, bg, tokens, rxPic);
  }, [comp, bg, rxPic, tokens, W, H, fontsTick, barActive, repaintTick]);

  // maniglie della selezione su un canvas a parte, alla risoluzione dello schermo (nitide)
  const drawOverlay = useCallback(() => {
    const o = overlay.current;
    const c = canvas.current;
    if (!o || !c) return;
    const rect = c.getBoundingClientRect();
    const dpr = window.devicePixelRatio || 1;
    o.width = Math.max(1, Math.round(rect.width * dpr));
    o.height = Math.max(1, Math.round(rect.height * dpr));
    const ctx = o.getContext('2d');
    const mctx = c.getContext('2d');
    if (!ctx || !mctx) return;
    ctx.clearRect(0, 0, o.width, o.height);
    const layer = comp.layers.find((l) => l.id === selected);
    if (!layer || layer.hidden) return;
    // ogni punto si porta dai pixel dell'immagine a quelli dello schermo su ciascun asse: il riquadro cade sul testo disegnato
    const sx = o.width / W;
    const sy = o.height / H;
    const box = layerBox(mctx, layer, W, H, tokens);
    const at = (lx: number, ly: number) => {
      const q = boxPoint(box, layer.rotation, lx, ly);
      return { x: q.x * sx, y: q.y * sy };
    };
    const corners = [at(-box.w / 2, -box.h / 2), at(box.w / 2, -box.h / 2), at(box.w / 2, box.h / 2), at(-box.w / 2, box.h / 2)];
    const outline = () => {
      ctx.beginPath();
      corners.forEach((q, i) => (i === 0 ? ctx.moveTo(q.x, q.y) : ctx.lineTo(q.x, q.y)));
      ctx.closePath();
      ctx.stroke();
    };
    ctx.save();
    ctx.strokeStyle = '#ffffff';
    ctx.lineWidth = 3 * dpr;
    ctx.setLineDash([]);
    outline();
    ctx.strokeStyle = '#0a84ff';
    ctx.lineWidth = 1.5 * dpr;
    ctx.setLineDash([6 * dpr, 4 * dpr]);
    outline();
    ctx.setLineDash([]);
    const knob = (x: number, y: number) => {
      ctx.beginPath();
      ctx.arc(x, y, 7 * dpr, 0, Math.PI * 2);
      ctx.fillStyle = '#0a84ff';
      ctx.fill();
      ctx.lineWidth = 2 * dpr;
      ctx.strokeStyle = '#ffffff';
      ctx.stroke();
    };
    // maniglia di rotazione: 22 px sopra il lato alto, nella direzione del livello ruotato
    const a = (layer.rotation * Math.PI) / 180;
    const top = at(0, -box.h / 2);
    const rot = { x: top.x + Math.sin(a) * 22 * dpr, y: top.y - Math.cos(a) * 22 * dpr };
    ctx.beginPath();
    ctx.moveTo(top.x, top.y);
    ctx.lineTo(rot.x, rot.y);
    ctx.strokeStyle = '#0a84ff';
    ctx.stroke();
    knob(rot.x, rot.y);
    const res = at(box.w / 2, box.h / 2);
    knob(res.x, res.y);
    ctx.restore();
  }, [comp.layers, selected, tokens, W, H]);

  useEffect(() => {
    drawOverlay();
  }, [drawOverlay, fontsTick, barActive, repaintTick]);
  useEffect(() => {
    const el = stage.current;
    if (!el || typeof ResizeObserver === 'undefined') return;
    const ro = new ResizeObserver(() => drawOverlay());
    ro.observe(el);
    return () => ro.disconnect();
  }, [drawOverlay]);

  const takeFile = useCallback(
    async (file: Blob) => {
      const img = await loadImageFile(file);
      if (!img) {
        setProblem(t('sstv.bg.badFile'));
        return;
      }
      setProblem('');
      setBg(img);
      setTab('photo');
      setHist((h) => historyPush(h, { ...h.present, background: { ...h.present.background, zoom: 1, panX: 0, panY: 0 } }));
    },
    [t],
  );

  /** Porta una foto ricevuta nel riquadro sopra l'immagine da trasmettere (uno solo: una nuova sostituisce la vecchia), pronta da spostare e ridimensionare. */
  const takeReceived = useCallback(
    async (file: Blob, at?: { x: number; y: number }) => {
      const img = await loadImageFile(file);
      if (!img) {
        setProblem(t('sstv.bg.badFile'));
        return null;
      }
      setProblem('');
      setRxPic(img);
      const aspect = img.width / Math.max(1, img.height);
      let layer = imageLayer(aspect, W / H);
      if (at) {
        // trascinata sull'anteprima: il centro cade dove si lascia, tenendo il riquadro dentro l'immagine
        const hw = layer.w / 2;
        const hh = (layer.w * (W / H)) / layer.aspect / 2;
        layer = { ...layer, x: Math.min(Math.max(at.x, hw), Math.max(hw, 1 - hw)), y: Math.min(Math.max(at.y, hh), Math.max(hh, 1 - hh)) };
      }
      setHist((h) => historyPush(h, { ...h.present, layers: [...h.present.layers.filter((l) => l.kind !== 'image'), layer] }));
      setSelected(layer.id);
      setTab('layers');
      return img;
    },
    [t, W, H],
  );
  // «Aggiungi la foto ricevuta» dalla scheda Livelli: sempre l'ultima arrivata (#189); se non ce n'e', quella gia' portata qui
  const addReceived = async () => {
    const blob = await lastReceived?.();
    if (blob) {
      await takeReceived(blob);
      return;
    }
    if (rxPic) {
      const layer = imageLayer(rxPic.width / Math.max(1, rxPic.height), W / H);
      add(layer);
    }
  };

  // «Rispondi» / «Usa come sfondo» dalla cronologia
  useEffect(() => {
    if (!incoming) return;
    if (incoming.asPicture) void takeReceived(incoming.blob);
    else void takeFile(incoming.blob);
    if (incoming.call) setCall(incoming.call);
    // eslint-disable-next-line react-hooks/exhaustive-deps -- si agisce una volta per richiesta (seq), come per lo sfondo
  }, [incoming]);

  // incolla una foto (Ctrl+V) quando il compositore e' in vista
  useEffect(() => {
    const onPaste = (e: ClipboardEvent) => {
      if (!stage.current || stage.current.offsetParent === null) return;
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA')) return;
      const item = [...(e.clipboardData?.items ?? [])].find((i) => i.type.startsWith('image/'));
      const file = item?.getAsFile();
      if (file) {
        e.preventDefault();
        void takeFile(file);
      }
    };
    window.addEventListener('paste', onPaste);
    return () => window.removeEventListener('paste', onPaste);
  }, [takeFile]);

  // annulla/ripeti da tastiera
  // i valori di adesso per i tasti rapidi (l'ascolto dei tasti si monta una volta sola)
  const keys = useRef({ sending: false, canTransmit: false, transmit: () => {}, onChanged: () => {} });
  useEffect(() => {
    const onKey = (e: KeyboardEvent) => {
      if (!stage.current || stage.current.offsetParent === null) return;
      // F1 trasmette l'immagine, Esc ferma la trasmissione: valgono anche mentre si scrive in una casella
      if (e.key === 'F1') {
        e.preventDefault();
        if (!keys.current.sending && keys.current.canTransmit) keys.current.transmit();
        return;
      }
      if (e.key === 'Escape' && keys.current.sending) {
        e.preventDefault();
        void sstvAbort().then(keys.current.onChanged);
        return;
      }
      const target = e.target as HTMLElement | null;
      if (target && (target.tagName === 'INPUT' || target.tagName === 'TEXTAREA' || target.tagName === 'SELECT')) return;
      if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'z') {
        e.preventDefault();
        setHist((h) => (e.shiftKey ? historyRedo(h) : historyUndo(h)));
      } else if ((e.ctrlKey || e.metaKey) && e.key.toLowerCase() === 'y') {
        e.preventDefault();
        setHist(historyRedo);
      } else if ((e.key === 'Delete' || e.key === 'Backspace') && selected) {
        e.preventDefault();
        setHist((h) => historyPush(h, { ...h.present, layers: h.present.layers.filter((l) => l.id !== selected) }));
        setSelected(null);
      }
    };
    window.addEventListener('keydown', onKey);
    return () => window.removeEventListener('keydown', onKey);
  }, [selected]);

  const toImage = (e: { clientX: number; clientY: number }) => {
    const rect = canvas.current?.getBoundingClientRect();
    if (!rect || rect.width === 0) return { x: 0, y: 0, s: 1 };
    return { x: ((e.clientX - rect.left) / rect.width) * W, y: ((e.clientY - rect.top) / rect.height) * H, s: rect.width / W };
  };

  const onDown = (e: RPointerEvent<HTMLCanvasElement>) => {
    const mctx = canvas.current?.getContext('2d');
    if (!mctx) return;
    const p = toImage(e);
    e.currentTarget.setPointerCapture(e.pointerId);
    const before = comp;
    const sel = comp.layers.find((l) => l.id === selected && !l.hidden);
    if (e.button === 0 && sel) {
      const box = layerBox(mctx, sel, W, H, tokens);
      const rot = boxPoint(box, sel.rotation, 0, -box.h / 2 - 22 / p.s);
      const res = boxPoint(box, sel.rotation, box.w / 2, box.h / 2);
      const near = (q: { x: number; y: number }) => Math.hypot(q.x - p.x, q.y - p.y) < 14 / p.s;
      if (near(rot)) {
        drag.current = { kind: 'rotate', id: sel.id, before, cx: box.cx, cy: box.cy };
        return;
      }
      if (near(res)) {
        const base = sel.kind === 'text' ? sel.size : sel.kind === 'image' ? sel.w : 0;
        drag.current = { kind: 'resize', id: sel.id, before, cx: box.cx, cy: box.cy, base, startDist: Math.max(1, Math.hypot(p.x - box.cx, p.y - box.cy)), w0: sel.kind === 'shape' ? sel.w : 0, h0: sel.kind === 'shape' ? sel.h : 0 };
        return;
      }
    }
    if (e.button === 0) {
      for (let i = comp.layers.length - 1; i >= 0; i--) {
        const l = comp.layers[i];
        if (!l || l.hidden) continue;
        const box = layerBox(mctx, l, W, H, tokens);
        const mid = boxPoint(box, l.rotation, 0, 0);
        if (pointInRotatedRect(p.x, p.y, mid.x, mid.y, box.w, box.h, l.rotation)) {
          setSelected(l.id);
          setTab('layers');
          drag.current = { kind: 'move', id: l.id, dx: p.x - l.x * W, dy: p.y - l.y * H, before };
          return;
        }
      }
      setSelected(null);
    }
    // vuoto, tasto destro o due dita: si inquadra la foto
    drag.current = { kind: 'pan', before, x: p.x, y: p.y, panX: comp.background.panX, panY: comp.background.panY };
  };

  const onMove = (e: RPointerEvent<HTMLCanvasElement>) => {
    const d = drag.current;
    if (!d) return;
    const p = toImage(e);
    if (d.kind === 'move') {
      setLive({ ...comp, layers: updateLayer(comp.layers, d.id, { x: Math.max(0, Math.min(1, (p.x - d.dx) / W)), y: Math.max(0, Math.min(1, (p.y - d.dy) / H)) }) });
    } else if (d.kind === 'rotate') {
      let deg = angleFrom(d.cx, d.cy, p.x, p.y);
      // si aggancia ogni 15 gradi se si e' vicini
      const snapTo = Math.round(deg / 15) * 15;
      if (Math.abs(snapTo - deg) < 4) deg = snapTo % 360;
      setLive({ ...comp, layers: updateLayer(comp.layers, d.id, { rotation: deg > 180 ? deg - 360 : deg }) });
    } else if (d.kind === 'resize') {
      const k = Math.max(0.05, Math.hypot(p.x - d.cx, p.y - d.cy) / d.startDist);
      const l = comp.layers.find((x) => x.id === d.id);
      if (l?.kind === 'text') setLive({ ...comp, layers: updateLayer(comp.layers, d.id, { size: Math.max(0.02, Math.min(1, d.base * k)) }) });
      else if (l?.kind === 'image') setLive({ ...comp, layers: updateLayer(comp.layers, d.id, { w: Math.max(0.05, Math.min(1.5, d.base * k)) }) });
      else if (l) setLive({ ...comp, layers: updateLayer(comp.layers, d.id, { w: Math.max(0.02, Math.min(2, d.w0 * k)), h: Math.max(0.02, Math.min(2, d.h0 * k)) }) });
    } else if (d.kind === 'pan' && bg) {
      const dx = (p.x - d.x) / (W / 2);
      const dy = (p.y - d.y) / (H / 2);
      setLive({ ...comp, background: { ...comp.background, panX: Math.max(-1, Math.min(1, d.panX - dx)), panY: Math.max(-1, Math.min(1, d.panY - dy)) } });
    }
  };

  const onUp = () => {
    const d = drag.current;
    drag.current = null;
    if (!d) return;
    setHist((h) => (h.present === d.before ? h : { past: [...h.past, d.before].slice(-60), present: h.present, future: [] }));
  };

  // Ctrl + rotellina sull'anteprima: zoom della foto attorno al punto del mouse (gli strati di testo restano dove sono). La rotellina da sola
  // scorre la pagina come sempre; con Ctrl si ferma lo zoom del browser. Ascolto nativo perche' quello di React e' passivo e non puo' fermarlo.
  const wheelState = useRef({ comp, bg, commit, W, H });
  wheelState.current = { comp, bg, commit, W, H };
  useEffect(() => {
    const el = overlay.current;
    if (!el) return;
    const onWheel = (e: WheelEvent) => {
      if (!(e.ctrlKey || e.metaKey)) return;
      e.preventDefault();
      const { comp: c, bg: photo, commit: save, W: w, H: h } = wheelState.current;
      if (!photo || e.deltaY === 0) return;
      const rect = el.getBoundingClientRect();
      if (rect.width === 0 || rect.height === 0) return;
      const atX = ((e.clientX - rect.left) / rect.width) * w;
      const atY = ((e.clientY - rect.top) / rect.height) * h;
      const b = c.background;
      const next = zoomAround(photo.width, photo.height, w, h, b.fit, b.zoom, b.panX, b.panY, b.zoom * (e.deltaY < 0 ? 1.1 : 1 / 1.1), atX, atY);
      save({ ...c, background: { ...b, ...next } }, 'zoom');
    };
    el.addEventListener('wheel', onWheel, { passive: false });
    return () => el.removeEventListener('wheel', onWheel);
  }, []);

  const sel = comp.layers.find((l) => l.id === selected) ?? null;
  const patchSel = (patch: Partial<TextLayer> | Partial<ShapeLayer> | Partial<ImageLayer>, key: string) => {
    if (sel) commit({ ...comp, layers: updateLayer(comp.layers, sel.id, patch) }, `${sel.id}:${key}`);
  };
  const patchBg = (patch: Partial<Background>, key: string) => commit({ ...comp, background: { ...comp.background, ...patch } }, `bg:${key}`);
  const add = (l: Layer) => {
    commit({ ...comp, layers: [...(l.kind === 'image' ? comp.layers.filter((x) => x.kind !== 'image') : comp.layers), l] });
    setSelected(l.id);
  };

  // trasmissione
  const sending = snap.tx.state === 'sending';
  // stessa disposizione di Ricevi (#189): anteprima e striscia di sintonia sono i riquadri «img» e «tune», con la stessa chiave salvata;
  // si rilegge tornando su Trasmetti (in Ricevi la si puo' aver cambiata)
  const { shown, section, measure, commitLayout, reload, setLayout, layoutSet } = useSstvGrid(true, [W, H, native]);
  useEffect(() => {
    if (barActive) reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [barActive]);
  const txFailed = (e: unknown) => {
    const code = e instanceof ApiError ? e.code : '';
    setProblem(code === 'tx_disabled' ? t('sstv.tx.disabled') : code === 'busy' ? t('sstv.tx.busy') : code === 'no_transmitter' ? t('sstv.tx.notReady') : code === 'digital_unavailable' ? t('sstv.dig.txPending') : e instanceof ApiError && e.detail ? e.detail : t('sstv.tx.error'));
  };
  // `tone`: prima dell'immagine il tono di accesso al ripetitore, solo dal pulsante «Tono + immagine» (F1 e le macro restano senza)
  const transmit = (tone = false) => {
    setProblem('');
    canvas.current?.toBlob((blob) => {
      if (!blob || (!mode && !digital)) return;
      sstvTransmit(digital ? SSTV_DIGITAL_MODE : mode?.id ?? '', blob, theirCall || null, digital ? false : tone).then(onChanged).catch(txFailed);
    }, 'image/png');
  };
  const transmitTone = () => {
    setProblem('');
    markToneOnly();
    sstvTransmitTone().then(onChanged).catch(txFailed);
  };
  const repeater = snap.settings.repeater_tone === true && !digital;
  const toneArgs = { hz: Math.round(snap.settings.repeater_tone_hz ?? 1750), s: String(snap.settings.repeater_tone_s ?? 3) };
  // il pulsante TX della pagina di ricezione chiede di trasmettere l'immagine preparata qui: parte da sola, senza premere ancora «Trasmetti»
  const lastRequest = useRef(sendRequest ?? 0);
  useEffect(() => {
    if (sendRequest === undefined || sendRequest === lastRequest.current) return;
    lastRequest.current = sendRequest;
    if (snap.can_transmit && !sending) transmit();
  });

  const saveTemplate = () => {
    const name = window.prompt(t('sstv.tpl.name'), '')?.trim();
    if (!name) return;
    let background: string | undefined;
    if (bg) {
      const small = document.createElement('canvas');
      const k = Math.min(1, 1280 / Math.max(bg.width, bg.height));
      small.width = Math.round(bg.width * k);
      small.height = Math.round(bg.height * k);
      small.getContext('2d')?.drawImage(bg, 0, 0, small.width, small.height);
      const url = small.toDataURL('image/jpeg', 0.85);
      if (url.length < 1_500_000) background = url;
    }
    // la foto ricevuta dipende dall'ultima immagine arrivata: non entra nei modelli (il riquadro si rimette da «+ Foto ricevuta»)
    const saved = { ...comp, layers: comp.layers.filter((l) => l.kind !== 'image') };
    const next = [...templates.filter((x) => x.name !== name), { name, composition: saved, background }];
    try {
      browserStorage()?.setItem(TEMPLATES_KEY, JSON.stringify(next));
    } catch {
      // spazio del browser finito: si tiene il modello senza foto
      const lighter = next.map((x) => (x.name === name ? { ...x, background: undefined } : x));
      try {
        browserStorage()?.setItem(TEMPLATES_KEY, JSON.stringify(lighter));
      } catch {
        return;
      }
    }
    setTemplates(loadTemplates());
  };
  const useTemplate = async (tpl: SavedTemplate) => {
    commit(tpl.composition);
    setSelected(null);
    if (tpl.background) {
      const blob = await (await fetch(tpl.background)).blob();
      const img = await loadImageFile(blob);
      setBg(img);
    }
  };
  const deleteTemplate = (name: string) => {
    const next = templates.filter((x) => x.name !== name);
    try {
      browserStorage()?.setItem(TEMPLATES_KEY, JSON.stringify(next));
    } catch {
      return;
    }
    setTemplates(next);
  };

  // «Nuova»: si riparte dalla composizione vuota (niente foto, livelli, ritocchi); modelli, modo e impostazioni restano. Annullabile con «Annulla»
  const isBlank = !bg && !rxPic && JSON.stringify(comp) === JSON.stringify(emptyComposition());
  const clearAll = async (near: Element) => {
    if (sending || isBlank) return;
    if (!(await askConfirm(t('sstv.clearConfirm'), near))) return;
    commit(emptyComposition());
    setBg(null);
    setRxPic(null);
    setSelected(null);
  };

  const layerName = (l: Layer): string => (l.kind === 'image' ? t('sstv.layer.image') : l.kind === 'text' ? l.text.split('\n')[0] || t('sstv.layer.text') : t(`sstv.layer.${l.shape === 'rect' ? 'rect' : l.shape}` as Key));

  const txGroup = (
      <>
        {sending ? (
          <button type="button" className="glass sstv-btn sstv-btn--danger sstv-btn--big sstv-toolbar-tx" title={t('sstv.tx.stopTip')} onClick={() => void sstvAbort().then(onChanged)}>
            {t('sstv.tx.stop')} <kbd>Esc</kbd>
          </button>
        ) : (
          <>
            <button type="button" className="glass sstv-btn sstv-btn--primary sstv-btn--big sstv-toolbar-tx" title={t('sstv.tx.sendTip')} disabled={!canTransmit} onClick={() => transmit()}>
              {t('sstv.tx.send')} <kbd>F1</kbd>
            </button>
            {repeater ? (
              <>
                <button type="button" className="glass sstv-btn" title={t('sstv.tx.toneSendTip', toneArgs)} disabled={!snap.can_transmit} onClick={() => transmit(true)}>
                  {t('sstv.tx.toneSend')}
                </button>
                <button type="button" className="glass sstv-btn" title={t('sstv.tx.toneOnlyTip', toneArgs)} disabled={!snap.can_transmit} onClick={transmitTone}>
                  {t('sstv.tx.toneOnly')}
                </button>
              </>
            ) : null}
          </>
        )}
        {!sending && snap.tx.state === 'done' ? <span className="sstv-ok sstv-toolbar-state">{t('sstv.tx.done')}</span> : null}
        {!sending && snap.tx.state === 'aborted' ? <span className="sstv-warn sstv-toolbar-state">{t('sstv.tx.aborted')}</span> : null}
        {!sending && snap.tx.state === 'error' ? <span className="sstv-bad sstv-toolbar-state">{snap.tx.message ?? t('sstv.tx.error')}</span> : null}
      </>
  );
  // il modo di trasmissione: nel menu laterale (solo analogico: robustezza e banda del digitale le disegna il menu stesso); da solo, nella barra
  const modeGroup = (
      <>
        {digital ? <DigitalModeFields snap={snap} onChanged={onChanged} disabled={sending} /> : (
        <label className="sstv-field sstv-field--inline sstv-field--mode" title={t('sstv.tx.mode')}>
          <span>{t('sstv.tx.modeShort')}</span>
          <select className="sstv-mode-select" value={modeId} onChange={(e) => setModeId(e.target.value)} disabled={sending}>
            {snap.modes.map((m) => (
              <option key={m.id} value={m.id}>
                {modeLabel(m)}
              </option>
            ))}
          </select>
        </label>
        )}
        {digital ? <DigitalAdvancedMenu snap={snap} onChanged={onChanged} disabled={sending} /> : null}
      </>
  );
  const editGroup = (
        <div className="sstv-toolbar-edit">
          <button type="button" className="glass sstv-btn" disabled={hist.past.length === 0} onClick={() => setHist(historyUndo)}>
            {t('sstv.undo')}
          </button>
          <button type="button" className="glass sstv-btn" disabled={hist.future.length === 0} onClick={() => setHist(historyRedo)}>
            {t('sstv.redo')}
          </button>
          <button
            type="button"
            className="glass sstv-btn"
            title={t('sstv.clearTip')}
            disabled={sending || isBlank}
            onClick={(e) => void clearAll(e.currentTarget)}
          >
            {t('sstv.clear')}
          </button>
          <button type="button" className={native ? 'sstv-native on' : 'sstv-native'} aria-pressed={native} onClick={toggleNative} title={t('sstv.tx.nativeTip')}>
            {t('sstv.view.native')}
          </button>
          <button
            type="button"
            className="sstv-layout-reset"
            disabled={!layoutSet}
            title={t('sstv.layout.resetTip')}
            onClick={() => {
              setLayout({});
              saveLayout({});
            }}
          >
            {t('sstv.layout.reset')}
          </button>
        </div>
  );
  keys.current = { sending, canTransmit, transmit, onChanged };
  return (
    <section ref={section} className="sstv-composer">
      {barSlots ? (
        <>
          {barActive && barSlots.mode && !digital ? createPortal(modeGroup, barSlots.mode) : null}
          {barActive && barSlots.tx ? createPortal(txGroup, barSlots.tx) : null}
          {barActive && barSlots.edit ? createPortal(editGroup, barSlots.edit) : null}
        </>
      ) : (
        <div className="sstv-toolbar">
          {txGroup}
          {modeGroup}
          {editGroup}
        </div>
      )}

      <div className="sstv-editor" style={{ '--sstv-art-w': `min(520px, calc(38vh / var(--ui-zoom, 1) * ${W} / ${H}))`, '--sstv-ar': String(W / H) } as CSSProperties}>
        {/* a sinistra il pannello a schede; a destra l'anteprima (solo con schermo largo), alto quanto l'anteprima */}
        <div className="sstv-center">
          <Movable id="img" layout={shown} onCommit={commitLayout} measure={measure}>
          <div className={native ? 'sstv-previewcard sstv-previewcard--native' : 'sstv-previewcard'}>
          <div
            ref={stage}
            className={`sstv-artboard${dropping ? ' sstv-artboard--drop' : ''}`}
            style={native ? { aspectRatio: `${W} / ${H}`, width: W, height: H } : { aspectRatio: `${W} / ${H}` }}
            onDragOver={(e) => {
              if (Array.from(e.dataTransfer.types ?? []).includes(SSTV_DRAG_TYPE)) {
                e.preventDefault();
                e.dataTransfer.dropEffect = 'copy';
                setDropping(true);
              } else if ([...e.dataTransfer.items].some((i) => i.kind === 'file')) {
                e.preventDefault();
                setDropping(true);
              }
            }}
            onDragLeave={() => setDropping(false)}
            onDrop={(e) => {
              e.preventDefault();
              setDropping(false);
              // un'immagine ricevuta trascinata dalla cronologia: diventa il riquadro «Foto ricevuta», dove la si lascia
              const rxId = e.dataTransfer.getData?.(SSTV_DRAG_TYPE);
              if (rxId) {
                const p = toImage(e);
                void (loadReceived?.(rxId) ?? Promise.resolve(null)).then((blob) => {
                  if (blob) void takeReceived(blob, { x: p.x / W, y: p.y / H });
                  else setProblem(t('sstv.bg.badFile'));
                });
                return;
              }
              const file = [...e.dataTransfer.files].find((f) => f.type.startsWith('image/') || /\.(jpe?g|png|webp|gif|bmp)$/i.test(f.name));
              if (file) void takeFile(file);
              else setProblem(t('sstv.bg.badFile'));
            }}
          >
            <canvas ref={canvas} width={W} height={H} className="sstv-canvas sstv-canvas--edit" />
            <canvas
              ref={overlay}
              className="sstv-overlay"
              onPointerDown={onDown}
              onPointerMove={onMove}
              onPointerUp={onUp}
              onPointerCancel={onUp}
              onContextMenu={(e) => e.preventDefault()}
              aria-label={t('sstv.p.hint')}
            />
            {/* in trasmissione: la linea che scende dove si e' arrivati; sopra, la parte gia' inviata e' piu' scura */}
            {sending ? (
              <>
                <div className="sstv-txsent" style={{ height: `${Math.min(100, snap.tx.progress * 100)}%` }} aria-hidden="true" />
                <div className="sstv-txline" style={{ top: `${Math.min(100, snap.tx.progress * 100)}%` }} aria-hidden="true" />
              </>
            ) : null}
            {!bg && !sending ? <div className="sstv-drop-hint">{t('sstv.bg.drop')}</div> : null}
          </div>
          </div>
          </Movable>

          {/* sotto l'anteprima la stessa striscia di Ricevi (spettro con i segnaposto dei toni, cascata), stesso riquadro spostabile; trasmettendo
              sopra c'e' lo spettro del segnale che parte, alto uguale (la striscia di ricezione resta sotto, nascosta, e tiene la misura: niente salti) */}
          <Movable id="tune" layout={shown} onCommit={commitLayout} measure={measure}>
            <div className={`sstv-txspec-slot${tuning ? '' : ' sstv-txspec-slot--bare'}${sending ? ' is-sending' : ''}`} data-testid="sstv-tx-spectrum-slot">
              {tuning ? <div className="sstv-txspec-rx" aria-hidden={sending || undefined}>{tuning}</div> : null}
              {sending ? (
                <div className="sstv-txspec-tx">
                  <DigitalTuning snap={snap} kind="tx" />
                </div>
              ) : null}
            </div>
          </Movable>

          {/* una sola riga di stato, nello stesso posto della barra della ricezione */}
          <div className="sstv-statusbar" role="status">
            <span className={`sstv-st-state sstv-st-state--${sending ? 'tx' : problem ? 'bad' : snap.can_transmit && !(digital && !snap.digital_tx_available) ? 'ok' : 'idle'}`}>
              <i className="sstv-dot" aria-hidden="true" />
              {sending ? t('sstv.state.sending') : problem ? t('sstv.tx.error') : snap.can_transmit && !(digital && !snap.digital_tx_available) ? t('sstv.status.ready') : t('sstv.status.notReady')}
            </span>
            <span className="sstv-st-item">
              <em>{t('sstv.rx.mode')}</em> <b>{digital ? 'HamDRM' : (snap.modes.find((m) => m.id === modeId)?.name ?? modeId)}</b>
            </span>
            <span className="sstv-st-item">
              <b>{W}×{H}</b>
            </span>
            {sending ? (
              <span className="sstv-st-item sstv-st-grow">
                {t('sstv.tx.progress', { mode: snap.modes.find((m) => m.id === snap.tx.mode)?.name ?? (digital ? 'HamDRM' : ''), done: formatDuration(snap.tx.elapsed_s), total: formatDuration(snap.tx.total_s) })}
              </span>
            ) : null}
            {!sending && snap.tx.state === 'done' ? <span className="sstv-st-item sstv-ok">{t('sstv.tx.done')}</span> : null}
            {!sending && snap.tx.state === 'aborted' ? <span className="sstv-st-item sstv-warn">{t('sstv.tx.aborted')}</span> : null}
            {problem ? (
              <span className="sstv-st-item sstv-bad sstv-st-grow" role="alert" title={problem}>
                {problem}
              </span>
            ) : null}
            {!snap.can_transmit ? (
              <span className="sstv-st-item sstv-st-grow" title={t('sstv.tx.notReady')}>
                {t('sstv.tx.notReady')}
              </span>
            ) : digital && !snap.digital_tx_available ? (
              <span className="sstv-st-item sstv-st-grow" title={t('sstv.dig.txPending')}>
                {t('sstv.dig.txPending')}
              </span>
            ) : null}
          </div>
        </div>

        <aside className="sstv-panel sstv-tabs-panel">
          <div className="sstv-tabs-inner">
            {/* il nominativo della stazione chiamata non e' un comando di trasmissione: entra nel testo con {CALL} e nel log; sta qui, non nella barra */}
            <label className="sstv-callrow" title={t('sstv.tx.toTip')}>
              <span>{t('sstv.tx.to')}</span>
              <input aria-label={t('sstv.tx.to')} value={call} placeholder={station?.dx_call || t('sstv.tx.to')} onChange={(e) => setCall(e.target.value.toUpperCase().replace(/[^A-Z0-9/]/g, '').slice(0, 16))} />
            </label>
            <div
              className="sstv-tabs"
              role="tablist"
              aria-label={t('sstv.tabs.label')}
              onKeyDown={(e) => {
                const step = e.key === 'ArrowRight' ? 1 : e.key === 'ArrowLeft' ? -1 : 0;
                if (!step) return;
                e.preventDefault();
                const next = COMPOSER_TABS[(COMPOSER_TABS.indexOf(tab) + step + COMPOSER_TABS.length) % COMPOSER_TABS.length];
                if (!next) return;
                setTab(next);
                document.getElementById(`sstv-tab-${next}`)?.focus();
              }}
            >
              {COMPOSER_TABS.map((k) => (
                <button key={k} id={`sstv-tab-${k}`} type="button" role="tab" className="sstv-tab" aria-selected={tab === k} aria-controls="sstv-tabbody" tabIndex={tab === k ? 0 : -1} title={t(tabTip[k])} onClick={() => setTab(k)}>
                  {t(tabLabel[k])}
                </button>
              ))}
            </div>
            <div className="sstv-tabbody" id="sstv-tabbody" role="tabpanel" aria-labelledby={`sstv-tab-${tab}`}>
              {tab === 'photo' ? (
                <PhotoTab background={comp.background} hasPhoto={bg !== null} patch={patchBg} onFolderPhoto={(b) => void takeFile(b)} onPick={() => fileInput.current?.click()} />
              ) : null}
              {tab === 'adjust' ? <AdjustTab background={comp.background} hasPhoto={bg !== null} patch={patchBg} onRemove={() => setBg(null)} /> : null}
              {tab === 'layers' ? (
                <>
                  <div className="sstv-add">
                    <button type="button" className="glass sstv-btn" onClick={() => add(textLayer('{MYCALL}'))}>
                      {t('sstv.add.text')}
                    </button>
                    <select
                      className="glass sstv-btn sstv-macro"
                      value=""
                      title={t('sstv.macro.tip')}
                      aria-label={t('sstv.macro.add')}
                      onChange={(e) => {
                        const k = e.target.value;
                        if (k) add(textLayer(t(`sstv.macro.${k}` as Key)));
                      }}
                    >
                      <option value="">{t('sstv.macro.add')}</option>
                      {MACRO_KEYS.map((k) => (
                        <option key={k} value={k}>
                          {t(`sstv.macro.${k}` as Key)}
                        </option>
                      ))}
                    </select>
                    <button type="button" className="glass sstv-btn" title={t('sstv.add.picture.tip')} disabled={!rxPic && !lastReceived} onClick={() => void addReceived()}>
                      {t('sstv.add.picture')}
                    </button>
                    <button type="button" className="glass sstv-btn" onClick={() => add(shapeLayer('rect', { fill: { kind: 'solid', color: '#000000' }, opacity: 0.55, stroke: 0 }))}>
                      {t('sstv.add.rect')}
                    </button>
                    <button type="button" className="glass sstv-btn" onClick={() => add(shapeLayer('ellipse'))}>
                      {t('sstv.add.ellipse')}
                    </button>
                    <button type="button" className="glass sstv-btn" onClick={() => add(shapeLayer('frame'))}>
                      {t('sstv.add.frame')}
                    </button>
                    <button type="button" className="glass sstv-btn" onClick={() => add(shapeLayer('bars', { y: 0.94, w: 1, h: 0.12, filled: true, stroke: 0 }))}>
                      {t('sstv.add.bars')}
                    </button>
                  </div>
                  {loadReceived ? <p className="sstv-hint">{t('sstv.add.picture.drag')}</p> : null}
                  {comp.layers.length === 0 ? <p className="sstv-hint">{t('sstv.layers.empty')}</p> : null}
                  <ol className="sstv-layers">
                    {[...comp.layers].reverse().map((l) => (
                      <li
                        key={l.id}
                        className={`sstv-layer${l.id === selected ? ' sstv-layer--on' : ''}${rowDrag?.over === l.id ? (rowDrag.above ? ' sstv-layer--drop-above' : ' sstv-layer--drop-below') : ''}${rowDrag?.id === l.id ? ' sstv-layer--dragging' : ''}`}
                        draggable
                        title={t('sstv.layer.drag')}
                        onDragStart={(e) => {
                          e.dataTransfer.setData(SSTV_LAYER_DRAG, l.id);
                          e.dataTransfer.effectAllowed = 'move';
                          setRowDrag({ id: l.id, over: null, above: true });
                        }}
                        onDragOver={(e) => {
                          if (!rowDrag) return;
                          e.preventDefault();
                          const r = e.currentTarget.getBoundingClientRect();
                          // la lista va dal davanti (in alto) al dietro (in basso): meta' alta = sopra questa riga
                          const above = e.clientY < r.top + r.height / 2;
                          if (rowDrag.over !== l.id || rowDrag.above !== above) setRowDrag({ ...rowDrag, over: l.id, above });
                        }}
                        onDrop={(e) => {
                          e.preventDefault();
                          if (rowDrag?.over) commit({ ...comp, layers: reorderLayer(comp.layers, rowDrag.id, rowDrag.over, rowDrag.above) });
                          setRowDrag(null);
                        }}
                        onDragEnd={() => setRowDrag(null)}
                      >
                        <button type="button" className="sstv-layer-name" aria-pressed={l.id === selected} onClick={() => setSelected(l.id === selected ? null : l.id)}>
                          <span className={`sstv-layer-kind sstv-layer-kind--${l.kind}`} aria-hidden="true" />
                          <span className={l.hidden ? 'sstv-muted sstv-layer-off' : ''}>{layerName(l)}</span>
                        </button>
                        {/* i comandi stanno sulla stessa riga del nome, piccoli: con tre o quattro testi la lista resta corta */}
                        <span className="sstv-layer-tools">
                          <button type="button" title={t('sstv.layer.up')} aria-label={t('sstv.layer.up')} onClick={() => commit({ ...comp, layers: moveLayer(comp.layers, l.id, 1) })}>
                            ▲
                          </button>
                          <button type="button" title={t('sstv.layer.down')} aria-label={t('sstv.layer.down')} onClick={() => commit({ ...comp, layers: moveLayer(comp.layers, l.id, -1) })}>
                            ▼
                          </button>
                          <button
                            type="button"
                            className={l.hidden ? 'sstv-eye sstv-eye--off' : 'sstv-eye'}
                            title={l.hidden ? t('sstv.layer.showTip') : t('sstv.layer.hideTip')}
                            aria-label={l.hidden ? t('sstv.layer.show') : t('sstv.layer.hide')}
                            aria-pressed={l.hidden}
                            onClick={() => commit({ ...comp, layers: updateLayer(comp.layers, l.id, { hidden: !l.hidden }) })}
                          >
                            <EyeIcon off={l.hidden} />
                          </button>
                          <button type="button" title={t('sstv.layer.dup')} aria-label={t('sstv.layer.dup')} onClick={() => commit({ ...comp, layers: duplicateLayer(comp.layers, l.id) })}>
                            ⧉
                          </button>
                          <button
                            type="button"
                            className="sstv-danger"
                            title={t('sstv.layer.del')}
                            aria-label={t('sstv.layer.del')}
                            onClick={() => {
                              commit({ ...comp, layers: comp.layers.filter((x) => x.id !== l.id) });
                              if (selected === l.id) setSelected(null);
                            }}
                          >
                            ✕
                          </button>
                        </span>
                      </li>
                    ))}
                  </ol>
                  {sel ? <LayerInspector layer={sel} patch={patchSel} /> : null}
                </>
              ) : null}
              {tab === 'templates' ? (
                <>
                  <div className="sstv-tpl-grid">
                    {(['cq', 'reply', 'qsl'] as const).map((k) => (
                      <button
                        key={k}
                        type="button"
                        className="sstv-tpl-card"
                        onClick={() => {
                          commit({ ...comp, layers: presetLayers(k) });
                          setSelected(null);
                        }}
                      >
                        <TemplateThumb composition={{ ...emptyComposition(), layers: presetLayers(k) }} tokens={tokens} />
                        <span>{t(`sstv.tpl.${k}`)}</span>
                      </button>
                    ))}
                  </div>
                  <button type="button" className="glass sstv-btn sstv-wide" onClick={saveTemplate}>
                    {t('sstv.tpl.save')}
                  </button>
                  {templates.length > 0 ? (
                    <>
                      <h4>{t('sstv.tpl.mine')}</h4>
                      <ul className="sstv-templates sstv-tpl-grid">
                        {templates.map((tpl) => (
                          <li key={tpl.name} className="sstv-tpl-item">
                            {/* un clic (o il tasto destro) carica il modello sull'immagine pronta da trasmettere */}
                            <button
                              type="button"
                              className="sstv-tpl-card"
                              title={tpl.name}
                              onClick={() => void useTemplate(tpl)}
                              onContextMenu={(e) => {
                                e.preventDefault();
                                void useTemplate(tpl);
                              }}
                            >
                              <TemplateThumb composition={tpl.composition} background={tpl.background} tokens={tokens} />
                              <span className="sstv-layer-name">{tpl.name}</span>
                            </button>
                            <button type="button" className="sstv-danger" title={t('sstv.tpl.delete')} onClick={() => deleteTemplate(tpl.name)}>
                              {t('sstv.layer.del')}
                            </button>
                          </li>
                        ))}
                      </ul>
                    </>
                  ) : null}
                </>
              ) : null}
            </div>
          </div>
          <input
            ref={fileInput}
            type="file"
            accept="image/jpeg,image/png,image/webp,image/gif,image/bmp,.jpg,.jpeg,.png,.webp,.gif,.bmp"
            hidden
            onChange={(e) => {
              const f = e.target.files?.[0];
              if (f) void takeFile(f);
              e.target.value = '';
            }}
          />
        </aside>
      </div>
    </section>
  );
}

function Field({ label, children }: { label: string; children: ReactNode }) {
  return (
    <label className="sstv-field">
      <span>{label}</span>
      {children}
    </label>
  );
}

function Slider({ label, value, min, max, step, onChange, show, disabled }: { label: string; value: number; min: number; max: number; step: number; onChange: (v: number) => void; show?: string; disabled?: boolean }) {
  return (
    <label className="sstv-field sstv-slider">
      <span>{label}</span>
      <input type="range" min={min} max={max} step={step} value={value} disabled={disabled} onChange={(e) => onChange(Number(e.target.value))} />
      <b>{show ?? value}</b>
    </label>
  );
}

function ColorField({ label, value, onChange }: { label: string; value: string; onChange: (v: string) => void }) {
  const t = useT();
  return (
    <div className="sstv-field sstv-color">
      <span>{label}</span>
      <div className="sstv-color-row">
        <input type="color" value={/^#[0-9a-f]{6}$/i.test(value) ? value : '#ffffff'} onChange={(e) => onChange(e.target.value)} aria-label={label} />
        <div className="sstv-swatches" role="group" aria-label={t('sstv.p.palette')}>
          {PALETTES.flat().map((c, i) => (
            <button key={`${c}${i}`} type="button" className={c === value ? 'sstv-swatch sstv-swatch--on' : 'sstv-swatch'} style={{ background: c }} title={c} onClick={() => onChange(c)} />
          ))}
        </div>
      </div>
    </div>
  );
}

function FillField({ fill, onChange }: { fill: Fill; onChange: (f: Fill) => void }) {
  const t = useT();
  return (
    <div className="sstv-group">
      <div className="sstv-seg" role="group" aria-label={t('sstv.p.fill')}>
        <button type="button" className={fill.kind === 'solid' ? 'on' : ''} onClick={() => onChange({ kind: 'solid', color: fill.kind === 'solid' ? fill.color : fill.from })}>
          {t('sstv.p.solid')}
        </button>
        <button type="button" className={fill.kind === 'gradient' ? 'on' : ''} onClick={() => onChange(fill.kind === 'gradient' ? fill : { kind: 'gradient', from: fill.color, to: '#ff3b30', angle: 90 })}>
          {t('sstv.p.gradient')}
        </button>
      </div>
      {fill.kind === 'solid' ? (
        <ColorField label={t('sstv.p.color')} value={fill.color} onChange={(color) => onChange({ kind: 'solid', color })} />
      ) : (
        <>
          <ColorField label={t('sstv.p.from')} value={fill.from} onChange={(from) => onChange({ ...fill, from })} />
          <ColorField label={t('sstv.p.to')} value={fill.to} onChange={(to) => onChange({ ...fill, to })} />
          <Slider label={t('sstv.p.angle')} value={fill.angle} min={0} max={360} step={15} show={`${fill.angle}°`} onChange={(angle) => onChange({ ...fill, angle })} />
        </>
      )}
    </div>
  );
}

function LayerInspector({ layer, patch }: { layer: Layer; patch: (p: Partial<TextLayer> | Partial<ShapeLayer> | Partial<ImageLayer>, key: string) => void }) {
  const t = useT();
  if (layer.kind === 'image') {
    return (
      <div className="sstv-inspector">
        <h3>{t('sstv.layer.image')}</h3>
        <Slider label={t('sstv.p.width')} value={Math.round(layer.w * 100)} min={5} max={100} step={1} show={`${Math.round(layer.w * 100)} %`} onChange={(v) => patch({ w: v / 100 }, 'w')} />
        <label className="sstv-check">
          <input type="checkbox" checked={layer.frame} onChange={(e) => patch({ frame: e.target.checked }, 'frame')} />
          {t('sstv.p.picFrame')}
        </label>
        {layer.frame ? (
          <>
            <Slider label={t('sstv.p.width')} value={Math.round(layer.frameWidth * 1000)} min={2} max={60} step={1} show={`${Math.round(layer.frameWidth * 1000) / 10} %`} onChange={(v) => patch({ frameWidth: v / 1000 }, 'frameWidth')} />
            <ColorField label={t('sstv.p.color')} value={layer.frameColor} onChange={(frameColor) => patch({ frameColor }, 'frameColor')} />
          </>
        ) : null}
        <Slider label={t('sstv.p.rotation')} value={layer.rotation} min={-180} max={180} step={1} show={`${layer.rotation}°`} onChange={(rotation) => patch({ rotation }, 'rotation')} />
        <p className="sstv-hint">{t('sstv.p.picHint')}</p>
      </div>
    );
  }
  if (layer.kind === 'text') {
    return (
      <div className="sstv-inspector">
        <h3>{t('sstv.layer.text')}</h3>
        <Field label={t('sstv.p.text')}>
          <textarea rows={2} value={layer.text} onChange={(e) => patch({ text: e.target.value }, 'text')} />
        </Field>
        <p className="sstv-hint sstv-tokens" title={t('sstv.p.tokens')}>
          {t('sstv.p.tokens')}
        </p>
        <Field label={t('sstv.p.font')}>
          <select value={layer.font} onChange={(e) => patch({ font: e.target.value }, 'font')} style={{ fontFamily: layer.font }}>
            {FONTS.map((f) => (
              <option key={f.id} value={f.id} style={{ fontFamily: f.id }}>
                {f.label}
              </option>
            ))}
          </select>
        </Field>
        <Slider label={t('sstv.p.size')} value={Math.round(layer.size * 100)} min={2} max={60} step={1} show={`${Math.round(layer.size * 100)} %`} onChange={(v) => patch({ size: v / 100 }, 'size')} />
        {/* grassetto, corsivo e allineamento sulla stessa riga */}
        <div className="sstv-row">
          <div className="sstv-seg">
            <button type="button" className={layer.bold ? 'on' : ''} aria-pressed={layer.bold} onClick={() => patch({ bold: !layer.bold }, 'bold')}>
              <b>{t('sstv.p.bold')}</b>
            </button>
            <button type="button" className={layer.italic ? 'on' : ''} aria-pressed={layer.italic} onClick={() => patch({ italic: !layer.italic }, 'italic')}>
              <i>{t('sstv.p.italic')}</i>
            </button>
          </div>
          <div className="sstv-seg" role="group" aria-label={t('sstv.p.align')}>
            {(['left', 'center', 'right'] as const).map((a) => (
              <button key={a} type="button" className={layer.align === a ? 'on' : ''} title={t(`sstv.p.${a}`)} aria-label={t(`sstv.p.${a}`)} onClick={() => patch({ align: a }, 'align')}>
                {a === 'left' ? '⇤' : a === 'center' ? '↔' : '⇥'}
              </button>
            ))}
          </div>
        </div>
        <h4>{t('sstv.p.fill')}</h4>
        <FillField fill={layer.fill} onChange={(fill) => patch({ fill }, 'fill')} />
        <h4>{t('sstv.p.outline')}</h4>
        <Slider label={t('sstv.p.width')} value={Math.round(layer.outline * 100)} min={0} max={30} step={1} onChange={(v) => patch({ outline: v / 100 }, 'outline')} />
        {layer.outline > 0 ? <ColorField label={t('sstv.p.color')} value={layer.outlineColor} onChange={(outlineColor) => patch({ outlineColor }, 'outlineColor')} /> : null}
        <div className="sstv-row">
          <label className="sstv-check">
            <input type="checkbox" checked={layer.shadow} onChange={(e) => patch({ shadow: e.target.checked }, 'shadow')} />
            {t('sstv.p.shadow')}
          </label>
          <label className="sstv-check">
            <input type="checkbox" checked={layer.box} onChange={(e) => patch({ box: e.target.checked }, 'box')} />
            {t('sstv.p.box')}
          </label>
        </div>
        {layer.shadow ? <ColorField label={t('sstv.p.shadow')} value={layer.shadowColor} onChange={(shadowColor) => patch({ shadowColor }, 'shadowColor')} /> : null}
        {layer.box ? (
          <>
            <ColorField label={t('sstv.p.color')} value={layer.boxColor} onChange={(boxColor) => patch({ boxColor }, 'boxColor')} />
            <Slider label={t('sstv.p.opacity')} value={Math.round(layer.boxOpacity * 100)} min={0} max={100} step={5} show={`${Math.round(layer.boxOpacity * 100)} %`} onChange={(v) => patch({ boxOpacity: v / 100 }, 'boxOpacity')} />
          </>
        ) : null}
        <Slider label={t('sstv.p.rotation')} value={layer.rotation} min={-180} max={180} step={1} show={`${layer.rotation}°`} onChange={(rotation) => patch({ rotation }, 'rotation')} />
        <p className="sstv-hint">{t('sstv.p.hint')}</p>
      </div>
    );
  }
  return (
    <div className="sstv-inspector">
      <h3>{t(`sstv.layer.${layer.shape}` as Key)}</h3>
      {layer.shape !== 'bars' ? (
        <>
          {layer.shape !== 'frame' ? (
            <label className="sstv-check">
              <input type="checkbox" checked={layer.filled} onChange={(e) => patch({ filled: e.target.checked }, 'filled')} />
              {t('sstv.p.filled')}
            </label>
          ) : null}
          {layer.filled || layer.shape === 'frame' ? <FillField fill={layer.fill} onChange={(fill) => patch({ fill }, 'fill')} /> : null}
          <h4>{t('sstv.p.stroke')}</h4>
          <Slider label={t('sstv.p.width')} value={Math.round(layer.stroke * 200)} min={0} max={30} step={1} onChange={(v) => patch({ stroke: v / 200 }, 'stroke')} />
          <ColorField label={t('sstv.p.color')} value={layer.strokeColor} onChange={(strokeColor) => patch({ strokeColor }, 'strokeColor')} />
        </>
      ) : null}
      <Slider label={t('sstv.p.width')} value={Math.round(layer.w * 100)} min={2} max={200} step={1} show={`${Math.round(layer.w * 100)} %`} onChange={(v) => patch({ w: v / 100 }, 'w')} />
      <Slider label={t('sstv.p.height')} value={Math.round(layer.h * 100)} min={2} max={200} step={1} show={`${Math.round(layer.h * 100)} %`} onChange={(v) => patch({ h: v / 100 }, 'h')} />
      <Slider label={t('sstv.p.opacity')} value={Math.round(layer.opacity * 100)} min={5} max={100} step={5} show={`${Math.round(layer.opacity * 100)} %`} onChange={(v) => patch({ opacity: v / 100 }, 'opacity')} />
      <Slider label={t('sstv.p.rotation')} value={layer.rotation} min={-180} max={180} step={1} show={`${layer.rotation}°`} onChange={(rotation) => patch({ rotation }, 'rotation')} />
      <p className="sstv-hint">{t('sstv.p.hint')}</p>
    </div>
  );
}

/** Le foto della cartella scelta nelle Impostazioni SSTV (o gli esempi dell'installatore): una griglia di miniature; un clic e la foto diventa lo sfondo.
 *  Con «Seleziona» se ne scelgono piu' d'una da cancellare dal disco. */
function TxFolderPhotos({ onPhoto }: { onPhoto: (b: Blob) => void }) {
  const t = useT();
  const client = useQueryClient();
  const [problem, setProblem] = useState('');
  const [selecting, setSelecting] = useState(false);
  const [picked, setPicked] = useState<Set<string>>(new Set());
  const list = useQuery({ queryKey: ['sstv-tx-folder'], queryFn: getSstvTxFolder, retry: false, staleTime: 15_000 });
  const files = list.data?.files ?? [];
  if (list.isError || files.length === 0) {
    return list.isError ? null : <p className="sstv-hint">{t('sstv.bg.folderEmpty')}</p>;
  }
  const toggle = (name: string) =>
    setPicked((p) => {
      const n = new Set(p);
      if (n.has(name)) n.delete(name);
      else n.add(name);
      return n;
    });
  const stop = () => {
    setSelecting(false);
    setPicked(new Set());
  };
  const remove = async () => {
    if (picked.size === 0 || !(await askConfirm(t('sstv.sel.confirmPhotos', { n: picked.size })))) return;
    await deleteSstvTxPhotos([...picked]).catch(() => 0);
    stop();
    void client.invalidateQueries({ queryKey: ['sstv-tx-folder'] });
  };
  return (
    <div className="sstv-field sstv-folder">
      <span className="sstv-photos-head">
        {t('sstv.bg.fromFolder')} ({files.length})
        <span className="sstv-hist-tools">
          {selecting ? (
            <>
              <button type="button" className="glass sstv-btn" onClick={() => setPicked(new Set(files.map((f) => f.name)))}>
                {t('sstv.sel.all')}
              </button>
              <button type="button" className="glass sstv-btn sstv-btn--danger" disabled={picked.size === 0} onClick={() => void remove()}>
                {t('sstv.sel.delete', { n: picked.size })}
              </button>
              <button type="button" className="glass sstv-btn" onClick={stop}>
                {t('sstv.sel.done')}
              </button>
            </>
          ) : (
            <button type="button" className="glass sstv-btn" onClick={() => setSelecting(true)}>
              {t('sstv.sel.start')}
            </button>
          )}
        </span>
      </span>
      <ul className="sstv-photos">
        {files.map((f) => (
          <li key={f.name}>
            <button
              type="button"
              className={`sstv-photo${picked.has(f.name) ? ' sstv-photo--picked' : ''}`}
              title={f.name}
              onClick={() => {
                if (selecting) {
                  toggle(f.name);
                  return;
                }
                setProblem('');
                getSstvTxPhoto(f.name).then(onPhoto, () => setProblem(t('sstv.bg.badFile')));
              }}
            >
              <img src={sstvTxPhotoUrl(f.name)} alt={f.name} loading="lazy" />
              {selecting ? <span className="sstv-tick" aria-hidden="true">{picked.has(f.name) ? '✓' : ''}</span> : null}
            </button>
          </li>
        ))}
      </ul>
      {problem ? <small className="sstv-bad">{problem}</small> : null}
    </div>
  );
}

/** Scheda «Foto»: scegliere la foto e come sta nell'immagine. */
function PhotoTab({ background, hasPhoto, patch, onPick, onFolderPhoto }: { background: Background; hasPhoto: boolean; patch: (p: Partial<Background>, key: string) => void; onPick: () => void; onFolderPhoto: (b: Blob) => void }) {
  const t = useT();
  return (
    <>
      <button type="button" className="glass sstv-btn sstv-btn--primary sstv-wide" onClick={onPick}>
        {t('sstv.bg.load')}
      </button>
      <p className="sstv-hint">{t('sstv.bg.dropShort')}</p>
      <TxFolderPhotos onPhoto={onFolderPhoto} />
      {/* i comandi della foto sono sempre in vista (spenti finche' non c'e' una foto) */}
      <div className="sstv-fitrow">
        <div className="sstv-seg" role="group" aria-label={t('sstv.bg.fit')}>
          <button type="button" disabled={!hasPhoto} className={background.fit === 'cover' ? 'on' : ''} onClick={() => patch({ fit: 'cover' }, 'fit')}>
            {t('sstv.bg.cover')}
          </button>
          <button type="button" disabled={!hasPhoto} className={background.fit === 'contain' ? 'on' : ''} onClick={() => patch({ fit: 'contain' }, 'fit')}>
            {t('sstv.bg.contain')}
          </button>
        </div>
      </div>
      {/* «Adatta»: la foto torna tutta dentro l'immagine (intera, centrata, senza zoom) */}
      <button type="button" className="glass sstv-btn sstv-wide" disabled={!hasPhoto} title={t('sstv.bg.fitAllTip')} onClick={() => patch({ fit: 'contain', zoom: 1, panX: 0, panY: 0 }, 'fitAll')}>
        {t('sstv.bg.fitAll')}
      </button>
      <ColorField label={t('sstv.bg.color')} value={background.color} onChange={(color) => patch({ color }, 'color')} />
    </>
  );
}

/** Scheda «Ritocchi»: zoom, spostamento, luminosita', contrasto e saturazione. */
function AdjustTab({ background, hasPhoto, patch, onRemove }: { background: Background; hasPhoto: boolean; patch: (p: Partial<Background>, key: string) => void; onRemove: () => void }) {
  const t = useT();
  const a = background.adjust;
  return (
    <>
      <Slider label={t('sstv.bg.zoom')} value={Math.round(background.zoom * 100)} min={Math.round(ZOOM_MIN * 100)} max={Math.round(ZOOM_MAX * 100)} step={5} show={`${Math.round(background.zoom * 100)} %`} disabled={!hasPhoto} onChange={(v) => patch({ zoom: v / 100 }, 'zoom')} />
      <Slider label={t('sstv.bg.panX')} value={Math.round(background.panX * 100)} min={-100} max={100} step={1} disabled={!hasPhoto} onChange={(v) => patch({ panX: v / 100 }, 'panX')} />
      <Slider label={t('sstv.bg.panY')} value={Math.round(background.panY * 100)} min={-100} max={100} step={1} disabled={!hasPhoto} onChange={(v) => patch({ panY: v / 100 }, 'panY')} />
      <Slider label={t('sstv.bg.brightness')} value={a.brightness} min={-100} max={100} step={1} disabled={!hasPhoto} onChange={(v) => patch({ adjust: { ...a, brightness: v } }, 'brightness')} />
      <Slider label={t('sstv.bg.contrast')} value={a.contrast} min={-100} max={100} step={1} disabled={!hasPhoto} onChange={(v) => patch({ adjust: { ...a, contrast: v } }, 'contrast')} />
      <Slider label={t('sstv.bg.saturation')} value={a.saturation} min={-100} max={100} step={1} disabled={!hasPhoto} onChange={(v) => patch({ adjust: { ...a, saturation: v } }, 'saturation')} />
      <div className="sstv-add">
        <button type="button" className="glass sstv-btn" disabled={!hasPhoto} onClick={() => patch({ adjust: { ...NEUTRAL_ADJUST } }, 'reset')}>
          {t('sstv.bg.reset')}
        </button>
        <button type="button" className="glass sstv-btn sstv-btn--danger" disabled={!hasPhoto} onClick={onRemove}>
          {t('sstv.bg.remove')}
        </button>
      </div>
      <p className="sstv-hint">{t('sstv.bg.panHintShort')}</p>
    </>
  );
}
