import { getLogQsos, type Log4omQso, type LogQso } from '../api/client';

/** Minuti dall'inizio del giorno di un'ora `HH:MM[:SS]`. */
function minutes(time: string): number {
  const [h, m] = time.split(':');
  return Number(h) * 60 + Number(m);
}

/**
 * Il QSO di una riga della scheda Log (che puo' essere del log di Log4OM2, in sola lettura, o appena salvato e senza numero) cercato nel log
 * interno di Aurora: stesso nominativo, banda e modo, nello stesso giorno, con l'ora piu' vicina (entro 15 minuti). `null` se non c'e'.
 */
export async function findInternalQso(q: Log4omQso): Promise<LogQso | null> {
  const all = await getLogQsos();
  const day = q.date.slice(0, 10);
  const at = minutes(q.date.slice(11, 16));
  let best: LogQso | null = null;
  let bestGap = Infinity;
  for (const c of all.qsos) {
    if (c.call.toUpperCase() !== q.call.toUpperCase() || c.band.toLowerCase() !== q.band.toLowerCase() || c.mode.toUpperCase() !== q.mode.toUpperCase()) continue;
    if (c.date !== day) continue;
    const gap = Math.abs(minutes(c.time) - at);
    if (gap <= 15 && gap < bestGap) {
      best = c;
      bestGap = gap;
    }
  }
  return best;
}
