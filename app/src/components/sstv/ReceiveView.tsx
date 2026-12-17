import { createPortal } from 'react-dom';
import { useEffect, useRef, useState, type CSSProperties, type ReactNode } from 'react';
import { getSstvCurrentBlob, sstvCleanLive, sstvForce, sstvRx, type SstvSnapshot } from '../../api/client';
import { useT } from '../../i18n';
import { usePrefs } from '../../lib/prefs';
import { useSstvMode } from '../../lib/sstvMode';
import { base64ToBytes, modeLabel, rgbIntoRgba } from '../../lib/sstv';
import { onSstv } from '../../lib/sstvBus';
import { saveLayout } from '../../lib/sstvLayout';
import { clampLook, loadLook, LOOK_MAX, LOOK_MIN, DEFAULT_LOOK, lookFilter, saveLook, type SstvLook } from '../../lib/sstvLook';
import { Movable } from './Movable';
import { SstvSquelch } from './SstvSquelch';
import { useSstvGrid } from './useSstvGrid';

/** Ogni quanto la pagina ricorda al core che ha «Pulita» accesa (il core la considera spenta dopo 15 s senza battito). */
const CLEAN_BEAT_MS = 5000;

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
  // luminosita' e contrasto (#218): solo come si guarda l'immagine, il file salvato e la decodifica non cambiano; si ricordano
  const [look, setLookState] = useState<SstvLook>(loadLook);
  const setLook = (next: SstvLook) => {
    setLookState(next);
    saveLook(next);
  };
  const filter = lookFilter(look);
  // «Ripristina» riporta ai valori di fabbrica (115 %): spento quando ci si e' gia'
  const lookNeutral = look.brightness === DEFAULT_LOOK.brightness && look.contrast === DEFAULT_LOOK.contrast;
  const [order, setOrder] = useState(3);
  const [level, setLevel] = useState(0.4);
  const [applied, setApplied] = useState({ order: 3, level: 0.4 });
  const [cleanBusy, setCleanBusy] = useState(false);
  // la vista «Pulita» si riempie con le righe pulite spinte dal core (rx_clean_rows), di pari passo con l'originale
  const cleanCanvas = useRef<HTMLCanvasElement>(null);
  const cleanImage = useRef<{ el: HTMLCanvasElement; data: ImageData } | null>(null);
  const cleanParams = useRef(applied);
  cleanParams.current = applied;
  const cleanId = useRef(`clean-${Math.random().toString(36).slice(2)}`);
  const rx = snap.rx;
  // disposizione dei riquadri agganciata alla griglia (stessa logica e stessa chiave salvata di Trasmetti)
  const { setLayout, shown, section, measure, commitLayout, layoutSet, reload } = useSstvGrid(Boolean(tuning), [size.w, size.h, native]);
  // tornando su Ricevi si rilegge la disposizione (in Trasmetti la si puo' aver cambiata: stessa chiave)
  const active = Boolean(viewSlot);
  useEffect(() => {
    if (active) reload();
    // eslint-disable-next-line react-hooks/exhaustive-deps
  }, [active]);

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

  // «Pulita» accesa: il core pulisce in diretta solo per chi lo chiede; si rinnova finche' resta accesa e si spegne all'uscita
  useEffect(() => {
    if (!clean) return;
    const id = cleanId.current;
    const beat = () => {
      sstvCleanLive(id, applied.order, applied.level, true).catch(() => undefined);
    };
    setCleanBusy(true);
    beat();
    const timer = window.setInterval(beat, CLEAN_BEAT_MS);
    return () => window.clearInterval(timer);
  }, [clean, applied.order, applied.level]);
  useEffect(() => {
    if (!clean) return;
    const id = cleanId.current;
    return () => {
      const p = cleanParams.current;
      sstvCleanLive(id, p.order, p.level, false).catch(() => undefined);
    };
  }, [clean]);

  useEffect(
    () =>
      onSstv((ev) => {
        if (ev.kind === 'rx_fskid' && ev.call) {
          setFskCall(ev.call);
          return;
        }
        if (ev.kind === 'rx_clean_rows') {
          const p = cleanParams.current;
          const cc = cleanCanvas.current;
          // righe pulite con altre regolazioni (un'altra pagina, o una richiesta superata) o vista spenta: non sono per noi
          if (!cc || !ev.rgb || !ev.width || ev.first_row === undefined || ev.clean_order !== p.order || Math.abs((ev.clean_smooth ?? -1) - p.level) > 1e-3) return;
          const ctx = cc.getContext('2d');
          if (!ctx) return;
          const h = ev.height ?? cc.height;
          let img = cleanImage.current;
          if (!img || img.el !== cc || img.data.width !== ev.width || img.data.height !== h) {
            cc.width = ev.width;
            cc.height = h;
            img = { el: cc, data: ctx.getImageData(0, 0, ev.width, h) };
            cleanImage.current = img;
          }
          rgbIntoRgba(base64ToBytes(ev.rgb), img.data.data, ev.width, ev.first_row);
          ctx.putImageData(img.data, 0, 0);
          setCleanBusy(false);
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
          // anche la pulita riparte da capo: le righe nuove arrivano dal core man mano
          const cc = cleanCanvas.current;
          if (cc) {
            cc.width = ev.width;
            cc.height = ev.height;
          }
          cleanImage.current = null;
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
        } else if (ev.kind === 'rx_done') {
          setNote(ev.image_id ? 'saved' : null);
          if (ev.call) setFskCall(ev.call);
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
          <label className="sstv-slider">
            <span>
              {t('sstv.look.brightness')} {Math.round(look.brightness * 100)}%
            </span>
            <input type="range" min={LOOK_MIN} max={LOOK_MAX} step={0.05} value={look.brightness} aria-label={t('sstv.look.brightness')} onChange={(e) => setLook({ ...look, brightness: clampLook(Number(e.target.value)) })} />
          </label>
          <label className="sstv-slider">
            <span>
              {t('sstv.look.contrast')} {Math.round(look.contrast * 100)}%
            </span>
            <input type="range" min={LOOK_MIN} max={LOOK_MAX} step={0.05} value={look.contrast} aria-label={t('sstv.look.contrast')} onChange={(e) => setLook({ ...look, contrast: clampLook(Number(e.target.value)) })} />
          </label>
          <button type="button" className="sstv-layout-reset" disabled={lookNeutral} title={t('sstv.look.resetTip')} onClick={() => setLook(DEFAULT_LOOK)}>
            {t('sstv.look.reset')}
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
          <canvas ref={canvas} width={size.w} height={size.h} className={smooth ? 'sstv-canvas' : 'sstv-canvas sstv-canvas--crisp'} style={filter ? { filter } : undefined} aria-label={t('sstv.view.rx')} />
          {clean && hasImage ? (
            <canvas
              ref={cleanCanvas}
              width={size.w}
              height={size.h}
              role="img"
              aria-label={t('sstv.clean.cleaned')}
              style={filter ? { filter } : undefined}
              className={`sstv-canvas sstv-canvas--clean${smooth ? '' : ' sstv-canvas--crisp'}${cleanBusy ? ' sstv-busy' : ''}`}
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
        {digital ? null : <SstvSquelch snap={snap} onChanged={onChanged} />}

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
