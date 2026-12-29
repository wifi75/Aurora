import { useQuery } from '@tanstack/react-query';
import { useEffect, useRef, useState, type PointerEvent as ReactPointerEvent } from 'react';
import { getCallsign, type CallsignInfo } from '../api/client';
import { useT, type Key } from '../i18n';
import { detach, detachedItems, useGroups } from '../lib/detached';
import { browserStorage } from '../lib/theme';
import { useSettings } from '../settings/NativeSettings';
import { useStation } from '../state/station';
import '../styles/qrz-photo.css';

/** L'indirizzo della foto nel motore: la scarica lui da QRZ o HamQTH (una volta, in memoria), il programma non chiama mai i loro siti. */
export function qrzPhotoUrl(call: string): string {
  return `/api/v1/callsign/${encodeURIComponent(call.toUpperCase())}/image`;
}

/** Perche' la foto non c'e': dal motore (`photo_reason` per QRZ, `photo_reason_hamqth` per HamQTH) o `download`/`download_hamqth` se
 * l'immagine non si e' caricata. */
export type QrzPhotoReason =
  | NonNullable<CallsignInfo['photo_reason']>
  | NonNullable<CallsignInfo['photo_reason_hamqth']>
  | 'download'
  | 'download_hamqth';

/** Motivi che valgono per ogni nominativo: la «×» li nasconde fino alla chiusura del programma, non solo per quel DX. */
const FOR_ALL: ReadonlySet<QrzPhotoReason> = new Set(['no_qrz', 'no_subscription', 'no_hamqth']);

/** L'attribuzione che HamQTH chiede a chi usa i suoi dati, uguale in ogni lingua. */
export const HAMQTH_CREDIT = 'Data provided by HamQTH.com';

/** Tutti i motivi da mostrare, QRZ prima e HamQTH dopo (vuoto se c'e' la foto o non si sa ancora); un motore vecchio senza i campi non dice niente. */
export function photoReasons(info: CallsignInfo | undefined, broken: boolean): QrzPhotoReason[] {
  if (!info) return [];
  if (info.person?.photo === true) return broken ? [info.photo_source === 'HamQTH' ? 'download_hamqth' : 'download'] : [];
  return [info.photo_reason, info.photo_reason_hamqth].filter((r): r is NonNullable<typeof r> => r != null);
}

/** Il primo motivo da mostrare, o `null`. */
export function photoReason(info: CallsignInfo | undefined, broken: boolean): QrzPhotoReason | null {
  return photoReasons(info, broken)[0] ?? null;
}

const POS_KEY = 'aurora-qrz-photo-pos';

interface Pos {
  x: number;
  y: number;
}

function readPos(): Pos | null {
  try {
    const p = JSON.parse(browserStorage()?.getItem(POS_KEY) ?? 'null') as Pos | null;
    return p && Number.isFinite(p.x) && Number.isFinite(p.y) ? p : null;
  } catch {
    return null;
  }
}

/** Tiene la finestrella dentro lo schermo: ne resta sempre un pezzo da afferrare (dopo un cambio di schermo o di misura). */
export function clampPos(p: Pos, w: number, h: number, vw: number, vh: number): Pos {
  return { x: Math.min(Math.max(p.x, 60 - w), vw - 60), y: Math.min(Math.max(p.y, 0), vh - Math.min(h, 30)) };
}

const isHamqth = (r: QrzPhotoReason) => r === 'download_hamqth' || r.startsWith('hamqth_') || r === 'no_hamqth';

/**
 * La foto della stazione in QSO dalla ricerca QRZ.com o HamQTH (#162), in una finestrella in basso a destra: solo con «Foto della stazione
 * da QRZ.com» o «... da HamQTH» accesa (spente di fabbrica) e un DX in corso; QRZ prima, HamQTH se QRZ non ne da' una. La ricerca e' quella
 * del riquadro del nominativo (in memoria nel motore). Senza foto la finestrella dice perche' per ogni servizio acceso (ricerca non
 * configurata, senza abbonamento XML di QRZ, nominativo non trovato, nessuna foto, errore). Con HamQTH compare «Data provided by HamQTH.com»,
 * come chiede HamQTH. «×» la nasconde per quel nominativo (per tutti se i motivi valgono per tutti).
 */
export function QrzPhotoCard({ solo = false }: { solo?: boolean }) {
  const t = useT();
  const settings = useSettings();
  const qrzOn = settings.data?.values.QrzPhoto === 'true';
  const hamqthOn = settings.data?.values.HamQTHPhoto === 'true';
  const on = qrzOn || hamqthOn;
  const dx = useStation((s) => s.status?.dx_call ?? '').trim().toUpperCase();
  const [hidden, setHidden] = useState('');
  const [hiddenAll, setHiddenAll] = useState<ReadonlySet<QrzPhotoReason>>(new Set());
  const [broken, setBroken] = useState('');
  const groups = useGroups();
  const away = !solo && detachedItems(groups).includes('qrzphoto');
  const box = useRef<HTMLElement | null>(null);
  const [pos, setPos] = useState<Pos | null>(readPos);
  const drag = (e: ReactPointerEvent<HTMLElement>) => {
    if (solo || (e.target as HTMLElement).closest('button') || !box.current) return;
    const rect = box.current.getBoundingClientRect();
    const dx0 = e.clientX - rect.left;
    const dy0 = e.clientY - rect.top;
    const head = e.currentTarget;
    head.setPointerCapture(e.pointerId);
    let last: Pos = { x: rect.left, y: rect.top };
    const move = (ev: PointerEvent) => {
      last = clampPos({ x: ev.clientX - dx0, y: ev.clientY - dy0 }, rect.width, rect.height, window.innerWidth, window.innerHeight);
      setPos(last);
    };
    const stop = () => {
      head.removeEventListener('pointermove', move);
      head.removeEventListener('pointerup', stop);
      head.removeEventListener('pointercancel', stop);
      try {
        browserStorage()?.setItem(POS_KEY, JSON.stringify(last));
      } catch {
        // senza archivio la posizione vale solo fino alla chiusura
      }
    };
    head.addEventListener('pointermove', move);
    head.addEventListener('pointerup', stop);
    head.addEventListener('pointercancel', stop);
  };
  // finestra rimpicciolita o altro schermo: la finestrella non resta fuori
  useEffect(() => {
    if (solo) return;
    const fit = () => {
      const r = box.current?.getBoundingClientRect();
      setPos((p) => (p && r ? clampPos(p, r.width, r.height, window.innerWidth, window.innerHeight) : p));
    };
    window.addEventListener('resize', fit);
    return () => window.removeEventListener('resize', fit);
  }, [solo]);
  const info = useQuery({ queryKey: ['callsign-photo', dx], queryFn: () => getCallsign(dx), enabled: on && dx !== '', staleTime: 3_600_000, retry: false });
  // nuovo DX: la «×» e l'errore del precedente non valgono piu'
  useEffect(() => {
    setHidden((h) => (h === dx ? h : ''));
  }, [dx]);
  if (away) return null;
  const empty = solo ? (
    <aside className="qrz-photo qrz-photo--solo">
      <p className="qrz-photo__why" role="status">
        {t('qrzphoto.waiting')}
      </p>
    </aside>
  ) : null;
  if (!on || !dx || (!solo && hidden === dx) || info.data?.call !== dx) return empty;
  const reasons = photoReasons(info.data, broken === dx).filter((r) => !hiddenAll.has(r));
  const photo = info.data.person?.photo === true && reasons.length === 0;
  if (!photo && reasons.length === 0) return empty;
  const fromHamqth = photo ? info.data.photo_source === 'HamQTH' : reasons.some(isHamqth);
  const fromQrz = photo ? info.data.photo_source !== 'HamQTH' : reasons.some((r) => !isHamqth(r));
  const title = photo && info.data.photo_source === 'HamQTH' ? t('qrzphoto.titleHamqth', { call: dx }) : t('qrzphoto.title', { call: dx });
  const name = info.data.person ? [info.data.person.fname, info.data.person.name].filter(Boolean).join(' ') : '';
  const hide = () => (reasons.length > 0 && reasons.every((r) => FOR_ALL.has(r)) ? setHiddenAll((s) => new Set([...s, ...reasons])) : setHidden(dx));
  return (
    <aside
      ref={box}
      className={`qrz-photo${solo ? ' qrz-photo--solo' : ''}`}
      aria-label={title}
      style={!solo && pos ? { left: pos.x, top: pos.y, right: 'auto', bottom: 'auto' } : undefined}
    >
      <header className={`qrz-photo__head${solo ? '' : ' qrz-photo__head--drag'}`} onPointerDown={drag} title={solo ? undefined : t('qrzphoto.drag')}>
        <strong>{dx}</strong>
        {name ? <span className="qrz-photo__name">{name}</span> : null}
        {solo ? null : (
          <>
            <button type="button" className="qrz-photo__x qrz-photo__x--first" aria-label={t('win.detach')} title={t('win.detach')} onClick={() => detach('qrzphoto', undefined, { w: 260, h: 340 })}>
              ⧉
            </button>
            <button type="button" className="qrz-photo__x" aria-label={t('qrzphoto.hide')} title={t('qrzphoto.hide')} onClick={hide}>
              ×
            </button>
          </>
        )}
      </header>
      {photo ? (
        <img className="qrz-photo__img" src={qrzPhotoUrl(dx)} alt={title} referrerPolicy="no-referrer" onError={() => setBroken(dx)} />
      ) : (
        reasons.map((r) => (
          <p key={r} className="qrz-photo__why" role="status">
            {t(`qrzphoto.why.${r}` as Key, { call: dx })}
          </p>
        ))
      )}
      <small className="qrz-photo__src">
        {fromQrz ? <span>QRZ.com</span> : null}
        {fromHamqth ? <span>{HAMQTH_CREDIT}</span> : null}
      </small>
    </aside>
  );
}
