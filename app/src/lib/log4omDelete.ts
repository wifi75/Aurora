import { create } from 'zustand';
import { ApiError } from '../api/client';
import { browserStorage } from './theme';

const KEY = 'aurora.log4om.delete';

function read(): boolean {
  try {
    return browserStorage()?.getItem(KEY) === '1';
  } catch {
    return false;
  }
}

/** «Cancella i QSO anche in Log4OM2»: spenta di fabbrica; con Log4OM2 chiuso e una copia di sicurezza automatica prima di ogni cancellazione. */
export const useLog4omDelete = create<{ on: boolean; set(on: boolean): void }>((set) => ({
  on: read(),
  set: (on) => {
    try {
      browserStorage()?.setItem(KEY, on ? '1' : '0');
    } catch {
      // senza memoria del browser la scelta vale fino alla chiusura
    }
    set({ on });
  },
}));

/** La chiave del testo per il perche' una cancellazione in Log4OM2 non e' riuscita. */
export function l4Failure(error: unknown): 'l4.err.running' | 'l4.err.busy' | 'l4.err.backup' | 'l4.err.gone' | 'l4.err.local' | 'l4.err.write' {
  if (error instanceof ApiError) {
    if (error.code === 'log4om_running') return 'l4.err.running';
    if (error.code === 'log4om_busy') return 'l4.err.busy';
    if (error.code === 'log4om_backup') return 'l4.err.backup';
    if (error.code === 'qso_not_found' || error.code === 'log4om_unavailable') return 'l4.err.gone';
    if (error.code === 'local_only') return 'l4.err.local';
  }
  return 'l4.err.write';
}
