import { ApiError, saveFileAs } from '../api/client';
import { saveText } from './foxLog';

/** Com'e' andato il salvataggio: `saved` (con la finestra «Salva con nome», `path` dice dove), `cancelled` o `download` (scaricato dalla pagina). */
export interface SaveOutcome {
  outcome: 'saved' | 'cancelled' | 'download';
  path?: string;
}

/**
 * Salva un testo (per esempio il Cabrillo di un contest). Nel programma Windows apre «Salva con nome» e dice dove e' finito il file; da un
 * browser o dal telefono, dove la finestra non c'e', lo scarica come un normale download della pagina.
 */
export async function saveTextAs(name: string, text: string): Promise<SaveOutcome> {
  try {
    const r = await saveFileAs(name, text);
    return r.cancelled ? { outcome: 'cancelled' } : { outcome: 'saved', path: r.path };
  } catch (e) {
    if (e instanceof ApiError && (e.code === 'save_unavailable' || e.code === 'local_only')) {
      saveText(name, text);
      return { outcome: 'download' };
    }
    throw e;
  }
}
