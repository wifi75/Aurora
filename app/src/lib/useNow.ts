import { useEffect, useState } from 'react';

/**
 * L'ora corrente (ms) rinfrescata ogni `everyMs` solo con la finestra visibile: con la finestra nascosta o ridotta a icona
 * l'orologio non ridisegna il componente, e al ritorno si aggiorna subito. Serve solo per cio' che si mostra (orologi, eta',
 * conti alla rovescia): lo stato e i dati non dipendono da questo.
 */
export function useNow(everyMs: number): number {
  const [now, setNow] = useState(() => Date.now());
  useEffect(() => {
    const tick = () => {
      if (document.visibilityState !== 'hidden') setNow(Date.now());
    };
    const id = window.setInterval(tick, everyMs);
    document.addEventListener('visibilitychange', tick);
    return () => {
      window.clearInterval(id);
      document.removeEventListener('visibilitychange', tick);
    };
  }, [everyMs]);
  return now;
}
