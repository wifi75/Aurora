import { useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { getCallsign, type CallsignInfo } from '../api/client';
import { useT, type Key } from '../i18n';
import { useSettings } from '../settings/NativeSettings';
import { useStation } from '../state/station';
import '../styles/qrz-photo.css';

/** L'indirizzo della foto nel motore: la scarica lui da QRZ (una volta, in memoria), il programma non chiama mai il sito di QRZ. */
export function qrzPhotoUrl(call: string): string {
  return `/api/v1/callsign/${encodeURIComponent(call.toUpperCase())}/image`;
}

/** Perche' la foto non c'e': dal motore (`photo_reason`) o `download` se l'immagine non si e' caricata. */
export type QrzPhotoReason = NonNullable<CallsignInfo['photo_reason']> | 'download';

/** Motivi che valgono per ogni nominativo: la «×» li nasconde fino alla chiusura del programma, non solo per quel DX. */
const FOR_ALL: ReadonlySet<QrzPhotoReason> = new Set(['no_qrz', 'no_subscription']);

/** Il motivo da mostrare (o `null` se c'e' la foto o non si sa ancora); con un motore vecchio senza `photo_reason` non si mostra niente. */
export function photoReason(info: CallsignInfo | undefined, broken: boolean): QrzPhotoReason | null {
  if (!info) return null;
  if (info.person?.photo === true) return broken ? 'download' : null;
  return info.photo_reason ?? null;
}

/**
 * La foto della stazione in QSO dalla ricerca QRZ.com (#162), in una finestrella in basso a destra: solo con «Foto della stazione da QRZ.com»
 * accesa (spenta di fabbrica) e un DX in corso. La ricerca e' quella del riquadro del nominativo (in memoria nel motore). Senza foto la
 * finestrella dice perche' (QRZ non configurato, senza abbonamento XML, nominativo non trovato, nessuna foto, errore): prima non compariva
 * niente e non si capiva il motivo. «×» la nasconde per quel nominativo (per tutti se il motivo vale per tutti).
 */
export function QrzPhotoCard() {
  const t = useT();
  const settings = useSettings();
  const on = settings.data?.values.QrzPhoto === 'true';
  const dx = useStation((s) => s.status?.dx_call ?? '').trim().toUpperCase();
  const [hidden, setHidden] = useState('');
  const [hiddenAll, setHiddenAll] = useState<ReadonlySet<QrzPhotoReason>>(new Set());
  const [broken, setBroken] = useState('');
  const info = useQuery({ queryKey: ['callsign-photo', dx], queryFn: () => getCallsign(dx), enabled: on && dx !== '', staleTime: 3_600_000, retry: false });
  // nuovo DX: la «×» e l'errore del precedente non valgono piu'
  useEffect(() => {
    setHidden((h) => (h === dx ? h : ''));
  }, [dx]);
  if (!on || !dx || hidden === dx || info.data?.call !== dx) return null;
  const reason = photoReason(info.data, broken === dx);
  if (reason && hiddenAll.has(reason)) return null;
  if (!reason && info.data.person?.photo !== true) return null;
  const name = info.data.person ? [info.data.person.fname, info.data.person.name].filter(Boolean).join(' ') : '';
  const hide = () => (reason && FOR_ALL.has(reason) ? setHiddenAll((s) => new Set([...s, reason])) : setHidden(dx));
  return (
    <aside className="qrz-photo" aria-label={t('qrzphoto.title', { call: dx })}>
      <header className="qrz-photo__head">
        <strong>{dx}</strong>
        {name ? <span className="qrz-photo__name">{name}</span> : null}
        <button type="button" className="qrz-photo__x" aria-label={t('qrzphoto.hide')} title={t('qrzphoto.hide')} onClick={hide}>
          ×
        </button>
      </header>
      {reason ? (
        <p className="qrz-photo__why" role="status">
          {t(`qrzphoto.why.${reason}` as Key, { call: dx })}
        </p>
      ) : (
        <img className="qrz-photo__img" src={qrzPhotoUrl(dx)} alt={t('qrzphoto.title', { call: dx })} referrerPolicy="no-referrer" onError={() => setBroken(dx)} />
      )}
      <small className="qrz-photo__src">QRZ.com</small>
    </aside>
  );
}
