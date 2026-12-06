import { useQuery } from '@tanstack/react-query';
import { getSatDoppler } from '../../api/client';
import { useT } from '../../i18n';
import '../../styles/sat-bg.css';

/**
 * Spia «DOPPLER» nella barra in alto, fuori dalla pagina dei satelliti: compare solo mentre il Doppler sta muovendo la radio in secondo
 * piano (opzione «Doppler in secondo piano», #165). La lettura non tiene aperta la pagina dei satelliti. Un clic porta alla pagina.
 */
export function SatDopplerLed() {
  const t = useT();
  const q = useQuery({
    queryKey: ['sat-doppler'],
    queryFn: getSatDoppler,
    retry: false,
    // senza satelliti nel motore (404) si riguarda di rado
    refetchInterval: (query) => (query.state.status === 'error' ? 60_000 : 3000),
  });
  if (!q.data?.active) return null;
  const tip = t('sat.bgLedTip', { name: q.data.name || '—' });
  return (
    <a className="sat-bg-led" href="#/satelliti" title={tip} aria-label={tip} data-testid="sat-bg-led">
      <span className="sat-bg-led-dot" aria-hidden="true" />
      {t('sat.bgLed')}
    </a>
  );
}
