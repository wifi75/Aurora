import { useEffect, useRef, useState } from 'react';
import { useQuery, useQueryClient } from '@tanstack/react-query';
import { getCat, putCat, searchCat4om, type Cat4omFoundRadio } from '../../api/client';
import { useT } from '../../i18n';
import { usePhone } from '../../lib/phone';
import type { RadioDisplayStyle } from '../../lib/radioDisplay';
import { useStation } from '../../state/station';

/** Pausa tra due ricerche delle radio del gruppo: l'elenco non si chiede a ogni render (e si ricarica comunque all'apertura del menu). */
const REFRESH_MS = 45_000;

/**
 * Con Cat4OM e almeno due radio nel gruppo: menu a tendina a sinistra del display (stesso punto e stessi colori del blocchetto RIG di
 * OmniRig) per cambiare radio con un clic, senza le Impostazioni (issue #142). Il cambio e' sempre una scelta dell'utente, mai da solo,
 * ed e' bloccato mentre si trasmette. Imposta solo `cat4om_radio`: frequenza, modo e potenza non vengono scritti.
 */
export function Cat4omRadioSwitch({ style }: { style: RadioDisplayStyle }) {
  const t = useT();
  const qc = useQueryClient();
  const phone = usePhone();
  const transmitting = useStation((s) => s.status?.transmitting ?? false);
  const cat = useQuery({ queryKey: ['cat'], queryFn: getCat, retry: false, refetchInterval: 3000 });
  const config = cat.data?.config;
  const active = config?.backend === 'cat4om' && !phone;
  const radios = useQuery({
    queryKey: ['cat4om-radios', config?.cat4om_management ?? '', config?.cat4om_address ?? '', config?.cat4om_key ?? ''],
    queryFn: () => searchCat4om({ management: config?.cat4om_management ?? '', address: config?.cat4om_address ?? '', key: config?.cat4om_key ?? '' }),
    enabled: active,
    retry: false,
    staleTime: REFRESH_MS,
    refetchInterval: REFRESH_MS,
  });
  const [open, setOpen] = useState(false);
  const root = useRef<HTMLDivElement>(null);
  const [pos, setPos] = useState<{ left: number; top: number } | null>(null);

  useEffect(() => {
    if (!open) return;
    const away = (e: MouseEvent) => {
      if (root.current && !root.current.contains(e.target as Node)) setOpen(false);
    };
    const key = (e: KeyboardEvent) => {
      if (e.key === 'Escape') setOpen(false);
    };
    document.addEventListener('mousedown', away);
    document.addEventListener('keydown', key);
    return () => {
      document.removeEventListener('mousedown', away);
      document.removeEventListener('keydown', key);
    };
  }, [open]);
  // trasmissione iniziata a menu aperto: il menu si chiude
  useEffect(() => {
    if (transmitting) setOpen(false);
  }, [transmitting]);

  if (!config || !active) return null;
  // le radio del gruppo in uso; senza gruppo scelto, quello che ne ha (l'unico, o il primo in funzione)
  const groups = radios.data?.groups ?? [];
  const group = groups.find((g) => g.id !== '' && g.id === config.cat4om_group) ?? groups.find((g) => g.radios.length > 0 && g.running) ?? groups.find((g) => g.radios.length > 0);
  const list: Cat4omFoundRadio[] = group?.radios ?? [];
  if (list.length < 2) return null;
  const current = config.cat4om_radio ?? '';
  const currentRadio = list.find((r) => r.id === current || r.name === current);
  const busy = transmitting || !!cat.data?.status.rig?.ptt;
  const label = (r: Cat4omFoundRadio) => r.name || r.model || r.id;
  const note = (r: Cat4omFoundRadio) =>
    r.claimed_by ? t('cat.cat4om.switch.claimed', { by: r.claimed_by }) : r.status !== 'connected' && r.status !== 'unknown' ? t('cat.cat4om.switch.offline') : '';
  const toggle = () => {
    if (busy) return;
    if (!open) {
      const r = root.current?.getBoundingClientRect();
      // la scala dell'interfaccia e' un CSS `zoom` sull'intera pagina: le coordinate di un elemento `fixed` valgono nello spazio zoomato,
      // quelle del rettangolo del pulsante no (senza questa divisione il menu si apriva spostato a sinistra)
      const zoom = Number.parseFloat(getComputedStyle(document.documentElement).getPropertyValue('--ui-zoom')) || 1;
      if (r) setPos({ left: r.left / zoom, top: (r.bottom + 4) / zoom });
      void radios.refetch();
    }
    setOpen(!open);
  };
  const choose = (r: Cat4omFoundRadio) => {
    setOpen(false);
    if (busy || r === currentRadio) return;
    void putCat({ ...config, cat4om_radio: r.id })
      .then(() => qc.invalidateQueries({ queryKey: ['cat'] }))
      .catch(() => undefined);
  };
  return (
    <div ref={root} className={`rd-rigsw rd-rigsw--${style} rd-radiosw`} title={busy ? t('tip.cat.cat4om.switch.tx') : t('tip.cat.cat4om.switch')}>
      <span className="rd-rigsw-label">{t('cat.cat4om.switch.label')}</span>
      <button
        type="button"
        className="rd-rigsw-btn rd-radiosw-btn"
        aria-haspopup="listbox"
        aria-expanded={open}
        aria-label={t('tip.cat.cat4om.switch')}
        disabled={busy}
        onClick={toggle}
      >
        {currentRadio ? label(currentRadio) : '—'} ▾
      </button>
      {open && pos ? (
        <ul className="rd-radiosw-menu" role="listbox" style={{ left: pos.left, top: pos.top }}>
          {list.map((r) => {
            const on = r === currentRadio;
            const n = note(r);
            return (
              <li key={r.id} role="option" aria-selected={on}>
                <button type="button" className={on ? 'rd-radiosw-item rd-radiosw-item--on' : 'rd-radiosw-item'} onClick={() => choose(r)}>
                  <span>{label(r)}</span>
                  {n ? <small>{n}</small> : null}
                </button>
              </li>
            );
          })}
        </ul>
      ) : null}
    </div>
  );
}
