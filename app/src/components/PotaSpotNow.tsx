import { useMutation, useQuery, useQueryClient } from '@tanstack/react-query';
import { useState } from 'react';
import { getPota, sendPotaSpot } from '../api/client';
import { useT } from '../i18n';
import { REMOTE_HOST } from '../lib/phone';
import { spotErrorKey, validSpotPark } from '../lib/potaSelfSpot';
import '../styles/pota-activator.css';

/**
 * «Spotta ora» e lo stato dell'ultimo spot POTA (richiesta #176), per la pagina delle Impostazioni e il riquadro dell'attivazione.
 * Si mostra solo con l'autospot acceso (`on`) e sul PC; nominativo, frequenza e modo li prende il core, che rifiuta da se' cio' che non va
 * e dice il motivo con un codice tradotto qui (per un codice sconosciuto resta il testo del core).
 */
export function PotaSpotNow({ on, park, className }: { on: boolean; park: string; className: string }) {
  const t = useT();
  const client = useQueryClient();
  const parkOk = validSpotPark(park);
  const pota = useQuery({ queryKey: ['online-pota'], queryFn: getPota, retry: false, enabled: on && !REMOTE_HOST, refetchInterval: 60_000 });
  const last = pota.data?.spot;
  const [error, setError] = useState<string | null>(null);
  const reason = (code: string | null | undefined, detail: string | undefined, fallback: string | null) => {
    const key = spotErrorKey(code);
    return key ? t(key, { detail: detail ?? '' }) : (fallback ?? '');
  };
  const spot = useMutation({
    mutationFn: () => sendPotaSpot(park, false),
    onSuccess: (r) => {
      // un errore della rete o di POTA finisce anche nello stato dell'ultimo spot: qui si mostra solo cio' che non e' partito
      const sentAndFailed = !r.ok && (r.code === 'rejected' || r.code === 'http' || r.code === 'network');
      setError(r.ok || sentAndFailed ? null : reason(r.code, r.detail, r.error));
      void client.invalidateQueries({ queryKey: ['online-pota'] });
    },
    onError: () => setError(t('pact.spotFailed')),
  });
  // dal telefono no: il core accetta lo spot solo dal PC
  if (!on || REMOTE_HOST) return null;
  const vars = last
    ? { time: `${new Date(last.sent_ms).toISOString().slice(11, 19)} UTC`, ref: last.reference, freq: last.frequency, mode: last.mode, error: reason(last.code, last.detail, last.error) }
    : null;
  return (
    <div className={className}>
      <button type="button" className="btn" title={t('tip.pact.spotNow')} disabled={!parkOk || spot.isPending} onClick={() => spot.mutate()}>
        {t('pact.spotNow')}
      </button>{' '}
      {!parkOk ? <span className="pact-bad">{t('pact.parkInvalid')}</span> : null}
      {error ? (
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
