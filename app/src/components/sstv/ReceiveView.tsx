import { createPortal } from 'react-dom';
import { useCallback, useEffect, useLayoutEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { getSstvCurrentBlob, sstvCurrentCleanUrl, sstvForce, sstvRx, type SstvSnapshot } from '../../api/client';
import { useT } from '../../i18n';
import { usePrefs } from '../../lib/prefs';
import { useSstvMode } from '../../lib/sstvMode';
import { base64ToBytes, modeLabel, rgbIntoRgba } from '../../lib/sstv';
import { onSstv } from '../../lib/sstvBus';
import { layoutValid, loadLayout, normalizeLayout, sameLayout, saveLayout, type SstvLayout } from '../../lib/sstvLayout';
import { Movable, measureGrid } from './Movable';

/** Ogni quanto si ripulisce l'immagine mentre arriva (con «Pulita» scelta): la pulizia costa, non si rifa' a ogni riga. */
const CLEAN_REFRESH_MS = 4000;

/**
 * Ricezione: l'immagine in arrivo si riempie riga per riga su un canvas alla risoluzione vera del modo, ingrandito senza sfocare
 * (pixel netti; «ingrandimento morbido» a scelta nelle Impostazioni SSTV). Accanto: modo, righe, sincronismo, livello, sintonia, comandi.
 * `tuning` sta sotto il visore, nella stessa colonna (stessi bordi); `log` e' una terza colonna a destra della scheda del modo.
 * Sopra l'immagine il nominativo letto dall'FSK ID; sotto, «Originale / Pulita» per vedere l'immagine pulita dal rumore.
 * La ricezione vive nel servizio del motore: il componente puo' smontarsi e rimontarsi (cambio di pagina) e riprende dall'immagine in corso.
 */
export function ReceiveView({
  snap,
  onChanged,
  onSaved,
  onListen,
  modeSlot,
  viewSlot,
  tuning,
  digitalStatus,
  log,
}: {
  snap: SstvSnapshot;
  onChanged: () => void;
  onSaved: () => void;
  /** L'operatore accende o spegne l'ascolto (la pagina lo tiene acceso finche' non lo spegne lui). */
  onListen?: (on: boolean) => void;
  /** Il posto del menu laterale dove va il modo da forzare (solo analogico); `null` se la vista non e' quella attiva. */
  modeSlot?: HTMLElement | null;
  /** Il posto del menu laterale dove vanno i comandi della vista (Originale, Pulita, Dimensione reale, regolazioni). */
  viewSlot?: HTMLElement | null;
  tuning?: ReactNode;
  /** Le voci di stato della ricezione digitale (al posto di modo, livello e sincronismo dell'analogico). */
  digitalStatus?: ReactNode;
  log?: ReactNode;
}) {
  const t = useT();
  const digital = snap.settings.family === 'digital';
  const canvas = useRef<HTMLCanvasElement>(null);
  const image = useRef<ImageData | null>(null);
  // un'immagine nuova arrivata prima della risposta di `rx/current`: quella risposta (vecchia) non deve coprirla
  const started = useRef(false);
  const [mode, setMode] = useState<string | null>(snap.rx.mode);
  const [rows, setRows] = useState(snap.rx.rows);
  const [size, setSize] = useState({ w: snap.rx.width || 320, h: snap.rx.height || 256 });
  const smooth = usePrefs((s) => s.prefs.sstvSmooth);
  const [note, setNote] = useState<'saved' | 'lost' | null>(null);
  const [forceMode, setForceMode] = useState(snap.settings.lock_mode ?? snap.settings.default_mode);
  // il modo della ricezione lo segue anche il compositore: si trasmette nello stesso modo
  const setRxMode = useSstvMode((s) => s.setRxMode);
  useEffect(() => {
    setRxMode(mode ?? forceMode);
  }, [mode, forceMode, setRxMode]);
  const [fskCall, setFskCall] = useState<string | null>(snap.rx.last_call ?? null);
  const [source, setSource] = useState<string | null>(snap.rx.source ?? null);
  // pulizia dal rumore dell'immagine in arrivo o appena ricevuta: l'originale (e quella salvata) non cambia
  const [clean, setClean] = useState(false);
  // «Dimensione reale»: il visore alla grandezza vera dell'immagine (320x256 e simili), come nei programmi SSTV classici; si ricorda
  const [native, setNative] = useState<boolean>(() => {
    try {
      return window.localStorage.getItem('aurora-sstv-native') === '1';
    } catch {
      return false;
    }
  });
  const toggleNative = () =>
    setNative((on) => {
      try {
        window.localStorage.setItem('aurora-sstv-native', on ? '0' : '1');
      } catch {
        // senza archivio la scelta non si ricorda, ma il visore cambia lo stesso
      }
      return !on;
    });
  const [order, setOrder] = useState(3);
  const [level, setLevel] = useState(0.4);
  const [applied, setApplied] = useState({ order: 3, level: 0.4 });
  const [version, setVersion] = useState(0);
  const [cleanBusy, setCleanBusy] = useState(false);
  const lastClean = useRef(0);
  const rx = snap.rx;
  // disposizione scelta a mano (larghezza e posto dei riquadri dell'immagine e della sintonia), ricordata nel browser
  const [layout, setLayout] = useState<SstvLayout>(loadLayout);
  const layoutSet = Object.keys(layout).length > 0;
  // quella mostrata: la salvata agganciata alla griglia, dentro l'area e senza sovrapposizioni (la salvata non si tocca finche' non la si cambia)
  const section = useRef<HTMLElement>(null);
  const [shown, setShown] = useState<SstvLayout>(layout);
  const shownRef = useRef(shown);
  const tries = useRef(0);
  const hasTuning = Boolean(tuning);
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
  }, [layout, settle, size.w, size.h, native, hasTuning]);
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

  // all'apertura si riprende l'immagine in corso (o l'ultima finita) dal core
  useEffect(() => {
    let gone = false;
    getSstvCurrentBlob()
      .then((blob) => createImageBitmap(blob))
      .then((bmp) => {
        if (gone || started.current || !canvas.current) return;
        const c = canvas.current;
        c.width = bmp.width;
        c.height = bmp.height;
        setSize({ w: bmp.width, h: bmp.height });
        const ctx = c.getContext('2d');
        if (!ctx) return;
        ctx.drawImage(bmp, 0, 0);
        image.current = ctx.getImageData(0, 0, bmp.width, bmp.height);
      })
      .catch(() => undefined);
    return () => {
      gone = true;
    };
  }, []);

  useEffect(() => {
    const id = window.setTimeout(() => setApplied({ order, level }), 350);
    return () => window.clearTimeout(id);
  }, [order, level]);

  useEffect(
    () =>
      onSstv((ev) => {
        if (ev.kind === 'rx_fskid' && ev.call) {
          setFskCall(ev.call);
          return;
        }
        const c = canvas.current;
        if (!c) return;
        if (ev.kind === 'rx_start' && ev.width && ev.height) {
          started.current = true;
          c.width = ev.width;
          c.height = ev.height;
          setSize({ w: ev.width, h: ev.height });
          setMode(ev.mode ?? null);
          setRows(0);
          setNote(null);
          setFskCall(null);
          setSource(ev.message ?? null);
          const ctx = c.getContext('2d');
          if (ctx) {
            ctx.fillStyle = '#000';
            ctx.fillRect(0, 0, ev.width, ev.height);
            image.current = ctx.getImageData(0, 0, ev.width, ev.height);
          }
        } else if (ev.kind === 'rx_rows' && ev.rgb && ev.width && ev.first_row !== undefined) {
          const ctx = c.getContext('2d');
          if (!ctx) return;
          // l'immagine finita puo' avere meno righe (ricezione interrotta): si adatta il canvas
          if (!image.current || image.current.width !== ev.width || (ev.height && image.current.height !== ev.height)) {
            c.width = ev.width;
            c.height = ev.height ?? c.height;
            setSize({ w: c.width, h: c.height });
            image.current = ctx.getImageData(0, 0, c.width, c.height);
          }
          rgbIntoRgba(base64ToBytes(ev.rgb), image.current.data, ev.width, ev.first_row);
          ctx.putImageData(image.current, 0, 0);
          setRows((r) => Math.max(r, ev.first_row! + (ev.rows ?? 0)));
          if (ev.mode) setMode(ev.mode);
          if (Date.now() - lastClean.current > CLEAN_REFRESH_MS) {
            lastClean.current = Date.now();
            setVersion((v) => v + 1);
          }
        } else if (ev.kind === 'rx_done') {
          setNote(ev.image_id ? 'saved' : null);
          if (ev.call) setFskCall(ev.call);
          setVersion((v) => v + 1);
          onSaved();
          onChanged();
        } else if (ev.kind === 'rx_lost') {
          setNote('lost');
          onChanged();
        } else if (ev.kind === 'rx_start') {
          onChanged();
        }
      }),
    [onChanged, onSaved],
  );

  const cleanSrc = sstvCurrentCleanUrl(applied.order, applied.level, version);
  useEffect(() => {
    if (clean) setCleanBusy(true);
  }, [clean, cleanSrc]);

  const modeName = snap.modes.find((m) => m.id === mode)?.name ?? mode ?? '—';
  const total = size.h;
  const syncPct = Math.round((rx.sync || 0) * 100);
  const hasImage = rows > 0 || image.current !== null;
  const act = (fn: () => Promise<void>) => () => {
    fn().then(onChanged, onChanged);
  };
  const sourceText = source === 'sync' ? t('sstv.rx.bySync') : source === 'forced' ? t('sstv.rx.byHand') : source === 'vis' ? t('sstv.rx.byVis') : null;

  // il modo da forzare sta nel menu laterale (sotto «Modo»), come il modo di trasmissione del compositore; in digitale non c'e': HamDRM si aggancia da solo
  const forceBox =
    digital || !modeSlot
      ? null
      : createPortal(
          <>
            <select className="sstv-mode-select" aria-label={t('sstv.rx.mode')} value={forceMode} onChange={(e) => setForceMode(e.target.value)}>
              {snap.modes.map((m) => (
                <option key={m.id} value={m.id}>
                  {modeLabel(m, false)}
                </option>
              ))}
            </select>
            <button
              type="button"
              className="glass sstv-btn"
              title={t('sstv.rx.forceHint')}
              onClick={act(() => {
                onListen?.(true);
                return sstvForce(forceMode);
              })}
            >
              {t('sstv.rx.force')}
            </button>
          </>,
          modeSlot,
        );

  // «Vista»: come si guarda l'immagine (originale o pulita, dimensione reale); nel menu laterale, sotto «Vista»
  const viewBox = viewSlot
    ? createPortal(
        <>
          <span className="sstv-views" role="group" aria-label={t('sstv.clean.title')}>
            <button type="button" className={clean ? '' : 'on'} aria-pressed={!clean} onClick={() => setClean(false)}>
              {t('sstv.clean.original')}
            </button>
            <button type="button" className={clean ? 'on' : ''} aria-pressed={clean} disabled={!hasImage} onClick={() => setClean(true)} title={t('sstv.clean.hint')}>
              {t('sstv.clean.cleaned')}
            </button>
          </span>
          <button type="button" className={native ? 'sstv-native on' : 'sstv-native'} aria-pressed={native} onClick={toggleNative} title={t('sstv.view.nativeTip')}>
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
          {clean ? (
            <>
              <label className="sstv-slider">
                <span>
                  {t('sstv.clean.order')} {order}
                </span>
                <input type="range" min={1} max={6} step={1} value={order} onChange={(e) => setOrder(Number(e.target.value))} />
              </label>
              <label className="sstv-slider">
                <span>
                  {t('sstv.clean.smooth')} {level.toFixed(2)}
                </span>
                <input type="range" min={0.1} max={1} step={0.05} value={level} onChange={(e) => setLevel(Number(e.target.value))} />
              </label>
            </>
          ) : null}
        </>,
        viewSlot,
      )
    : null;

  return (
    <section ref={section} className={log ? 'sstv-rx sstv-rx--log' : 'sstv-rx'} style={{ '--sstv-below': '8.5rem' } as CSSProperties}>
      {forceBox}
      {viewBox}
      <div className="sstv-stage">
        <Movable id="img" layout={shown} onCommit={commitLayout} measure={measure}>
        <div className={native ? 'sstv-screen sstv-screen--native' : 'sstv-screen'} style={native ? { width: size.w, height: size.h, aspectRatio: `${size.w} / ${size.h}` } : { aspectRatio: `${size.w} / ${size.h}` }}>
          <canvas ref={canvas} width={size.w} height={size.h} className={smooth ? 'sstv-canvas' : 'sstv-canvas sstv-canvas--crisp'} aria-label={t('sstv.view.rx')} />
          {clean && hasImage ? (
            <img
              src={cleanSrc}
              alt={t('sstv.clean.cleaned')}
              className={`sstv-canvas sstv-canvas--clean${smooth ? '' : ' sstv-canvas--crisp'}${cleanBusy ? ' sstv-busy' : ''}`}
              onLoad={() => setCleanBusy(false)}
              onError={() => setCleanBusy(false)}
            />
          ) : null}
          {rx.receiving ? <div className="sstv-scanline" style={{ top: `${(rows / Math.max(1, total)) * 100}%` }} aria-hidden="true" /> : null}
          {/* il nominativo dell'FSK ID, accanto all'immagine come nell'MMSSTV */}
          {fskCall ? (
            <span className="sstv-fskid" title={t('sstv.rx.fskIdHint')}>
              {fskCall}
            </span>
          ) : null}
        </div>
        </Movable>
        {tuning ? (
          <Movable id="tune" layout={shown} onCommit={commitLayout} measure={measure}>
            {tuning}
          </Movable>
        ) : null}
        <div className="sstv-statusbar" role="status">
          <span className={`sstv-st-state sstv-st-state--${rx.receiving ? (rows === 0 ? 'sync' : 'rx') : 'idle'}`}>
            <i className="sstv-dot" aria-hidden="true" />
            {rx.receiving ? (rows === 0 ? t('sstv.status.sync') : t('sstv.status.receiving')) : t('sstv.status.waiting')}
          </span>
          {digital ? (
            digitalStatus
          ) : (
            <>
              <span className="sstv-st-item" title={sourceText ?? undefined}>
                <em>{t('sstv.rx.mode')}</em> <b>{modeName}</b>
              </span>
              <span className="sstv-st-item">
                <em>{t('sstv.rx.level')}</em> <b>{rx.listening ? `${Math.round(rx.level_db)} dB` : '—'}</b>
              </span>
              <span className="sstv-st-item">
                <em>{t('sstv.rx.sync')}</em> <b>{rx.receiving || rows > 0 ? `${syncPct} %` : '—'}</b>
              </span>
            </>
          )}
          {note ? (
            <span className={`sstv-st-item sstv-note sstv-note--${note}`}>{note === 'saved' ? t('sstv.rx.saved') : t('sstv.rx.lost')}</span>
          ) : null}
        </div>
      </div>

      <div className="sstv-rx-aside">
      <aside className="sstv-side">
        <div className="sstv-side-title">{t('wefax.card.rx')}</div>
        <dl className="sstv-readouts">
          <div>
            <dt>{t('sstv.rx.fskId')}</dt>
            <dd>
              <b className="sstv-fskid-text">{fskCall ?? '—'}</b>
            </dd>
          </div>
          <div>
            <dt>{t('sstv.rx.lines', { n: rows, total })}</dt>
            <dd>
              <span className="sstv-meter">
                <span style={{ width: `${(rows / Math.max(1, total)) * 100}%` }} />
              </span>
            </dd>
          </div>
          <div>
            <dt>{t('sstv.rx.offset')}</dt>
            <dd>
              <b>{rx.receiving || rows > 0 ? `${rx.offset_hz >= 0 ? '+' : ''}${Math.round(rx.offset_hz)} Hz` : '—'}</b>
            </dd>
          </div>
        </dl>

        <div className="sstv-actions">
          <button type="button" className="glass sstv-btn" disabled={!rx.receiving} onClick={act(() => sstvRx('cancel'))}>
            {t('sstv.rx.cancel')}
          </button>
        </div>
      </aside>
      {log}
      </div>
    </section>
  );
}
