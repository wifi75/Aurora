import { useQuery, useQueryClient } from '@tanstack/react-query';
import { useEffect, useRef } from 'react';
import { getOnline, sendPotaSpot } from '../api/client';
import { REMOTE_HOST } from '../lib/phone';
import { usePotaActivator } from '../lib/potaActivation';
import { AUTO_SETTLE_MS, spotKey, validSpotPark } from '../lib/potaSelfSpot';
import { useStatusPick } from '../state/station';

/**
 * Reinvio automatico dello spot POTA (richiesta #176), solo sul PC: con un'attivazione in corso, quando frequenza o modo cambiano e restano
 * fermi 15 secondi, chiede al core di rimandare lo spot. Non fa nulla se l'attivatore, l'autospot o il suo reinvio sono spenti, senza
 * attivazione in corso o al primo stato letto (niente all'avvio). Il core decide il resto: serve prima uno spot manuale riuscito, e mai due
 * spot entro 60 secondi.
 */
export function PotaSelfSpotter() {
  const client = useQueryClient();
  const enabled = usePotaActivator((s) => s.prefs.enabled);
  const park = usePotaActivator((s) => s.prefs.active?.park ?? '');
  const watch = !REMOTE_HOST && enabled && validSpotPark(park);
  const online = useQuery({ queryKey: ['online'], queryFn: getOnline, retry: false, enabled: watch });
  const armed = watch && online.data?.pota_spot === true && online.data?.pota_spot_auto === true;
  const status = useStatusPick(['dial_hz', 'mode']);
  const key = spotKey(status?.dial_hz, status?.mode);
  const seen = useRef<string | null>(null);

  useEffect(() => {
    if (!key) return;
    const previous = seen.current;
    seen.current = key;
    if (!armed || previous === null || previous === key) return;
    let timer = 0;
    let cancelled = false;
    // se il core dice «troppo presto» (meno di 60 s dall'ultimo spot) si riprova una volta sola, allo scadere, se nel frattempo non e' cambiato niente
    const send = (retry: boolean) => {
      sendPotaSpot(park, true)
        .then((r) => {
          if (!cancelled && !retry && !r.ok && r.code === 'too_soon' && r.retry_ms && r.retry_ms > 0) timer = window.setTimeout(() => send(true), r.retry_ms + 1000);
        })
        .catch(() => null)
        .finally(() => void client.invalidateQueries({ queryKey: ['online-pota'] }));
    };
    timer = window.setTimeout(() => send(false), AUTO_SETTLE_MS);
    return () => {
      cancelled = true;
      window.clearTimeout(timer);
    };
  }, [key, armed, park, client]);

  return null;
}
