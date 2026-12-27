import { useQuery } from '@tanstack/react-query';
import { getControls } from '../api/client';

/**
 * La frequenza (Hz) che va nel log di un QSO (#248). Di fabbrica e' quella vera del segnale: la radio piu' il tono audio (in USB), come JTDX;
 * con «Nel log scrivi solo la frequenza della radio» acceso e' quella della radio (7.074 e non 7.075). Senza la radio (0) non si scrive niente.
 */
export function loggedFreqHz(dialHz: number, toneHz: number, dialOnly: boolean): number {
  if (!(dialHz > 0)) return 0;
  return dialOnly ? dialHz : dialHz + Math.round(toneHz);
}

/** L'interruttore del motore «log_dial_only» (spento di fabbrica); senza il motore proprio vale spento. */
export function useLogDialOnly(): boolean {
  const controls = useQuery({ queryKey: ['controls'], queryFn: getControls, refetchInterval: 3000, retry: false });
  return controls.data?.log_dial_only === true;
}
