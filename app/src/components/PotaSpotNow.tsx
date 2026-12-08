import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { getPota, sendPotaSpot } from '../api/client';
import { useT } from '../i18n';
import { REMOTE_HOST } from '../lib/phone';
import { validSpotPark } from '../lib/potaSelfSpot';
import '../styles/pota-activator.css';

/**
 * «Spotta ora» e lo stato dell'ultimo spot POTA (richiesta #176), per la pagina delle Impostazioni e il riquadro dell'attivazione.
 * Si mostra solo con l'autospot acceso (`on`); nominativo, frequenza e modo li prende il core, che rifiuta da se' cio' che non va.
 */
export function PotaSpotNow({ on, park, className }: { on: boolean; park: string; className: string }) {
  const t = useT();
  const client = useQueryClient();
  const parkOk = validSpotPark(park);
  const pota = useQuery({ queryKey: ['online-pota'], queryFn: getPota, retry: false, enabled: on && !REMOTE_HOST, refetchInterval: 60_000 });
  const last = pota.data?.spot;
  const [error, setError] = useState<string | null>(null);
  const spot = useMutation({
    mutationFn: () => sendPotaSpot(park, false),
    onSuccess: (r) => {
      setError(r.ok ? null : r.error);
      void client.invalidateQueries({ queryKey: ['online-pota'] });
    },
    onError: () => setError(t('pact.spotFailed')),
  });
  // dal telefono no: il core accetta lo spot solo dal PC
  if (!on || REMOTE_HOST) return null;
  const vars = last ? { time: `${new Date(last.sent_ms).toISOString().slice(11, 19)} UTC`, ref: last.reference, freq: last.frequency, mode: last.mode, error: last.error ?? '' } : null;
  return (
    <div className={className}>
      <button type="button" className="btn" title={t('tip.pact.spotNow')} disabled={!parkOk || spot.isPending} onClick={() => spot.mutate()}>
        {t('pact.spotNow')}
      </button>{' '}
      {error && error !== last?.error ? (
        <span className="pact-msg pact-msg--bad" role="alert">
          {error}
        </span>
      ) : null}
      {last && vars && last.sent_ms > 0 ? (
        <span className={last.ok ? 'pact-msg' : 'pact-msg pact-msg--bad'} role="status">
          {last.ok ? t('pact.spotLastOk', vars) : t('pact.spotLastErr', vars)}
        </span>
      ) : (
        <span className="muted">{t('pact.spotNever')}</span>
      )}
    </div>
  );
}
