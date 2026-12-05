import { useQuery } from '@tanstack/react-query';
import { useEffect, useState } from 'react';
import { getCallsign } from '../api/client';
import { useT } from '../i18n';
import { useSettings } from '../settings/NativeSettings';
import { useStation } from '../state/station';
import '../styles/qrz-photo.css';

/** L'indirizzo della foto nel motore: la scarica lui da QRZ (una volta, in memoria), il programma non chiama mai il sito di QRZ. */
export function qrzPhotoUrl(call: string): string {
  return `/api/v1/callsign/${encodeURIComponent(call.toUpperCase())}/image`;
}

/**
 * La foto della stazione in QSO dalla ricerca QRZ.com (#162), in una finestrella in basso a destra: solo con «Foto della stazione da QRZ.com»
 * accesa (spenta di fabbrica) e un DX in corso. La ricerca e' quella del riquadro del nominativo (in memoria nel motore); senza foto, senza
 * abbonamento o con un errore non compare niente. «×» la nasconde per quel nominativo.
 */
export function QrzPhotoCard() {
  const t = useT();
  const settings = useSettings();
  const on = settings.data?.values.QrzPhoto === 'true';
  const dx = useStation((s) => s.status?.dx_call ?? '').trim().toUpperCase();
  const [hidden, setHidden] = useState('');
  const [broken, setBroken] = useState('');
  const info = useQuery({ queryKey: ['callsign-photo', dx], queryFn: () => getCallsign(dx), enabled: on && dx !== '', staleTime: 3_600_000, retry: false });
  // nuovo DX: la «×» e l'errore del precedente non valgono piu'
  useEffect(() => {
    setHidden((h) => (h === dx ? h : ''));
  }, [dx]);
  if (!on || !dx || hidden === dx || broken === dx || info.data?.call !== dx || info.data.person?.photo !== true) return null;
  const name = [info.data.person.fname, info.data.person.name].filter(Boolean).join(' ');
  return (
    <aside className="qrz-photo" aria-label={t('qrzphoto.title', { call: dx })}>
      <header className="qrz-photo__head">
        <strong>{dx}</strong>
        {name ? <span className="qrz-photo__name">{name}</span> : null}
        <button type="button" className="qrz-photo__x" aria-label={t('qrzphoto.hide')} title={t('qrzphoto.hide')} onClick={() => setHidden(dx)}>
          ×
        </button>
      </header>
      <img className="qrz-photo__img" src={qrzPhotoUrl(dx)} alt={t('qrzphoto.title', { call: dx })} referrerPolicy="no-referrer" onError={() => setBroken(dx)} />
      <small className="qrz-photo__src">QRZ.com</small>
    </aside>
  );
}
