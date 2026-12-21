/*
 * La scheda audio su cui suonano gli avvisi sonori (e le anteprime dei suoni). Gli avvisi suonano nel browser/finestra dell'applicazione con
 * WebAudio, quindi la scelta e' di questo dispositivo (come le altre preferenze dell'interfaccia) e non del motore: il motore decide solo
 * ingresso e uscita della radio. Senza scelta suonano sull'uscita predefinita di Windows, come sempre.
 * La scelta si applica con `AudioContext.setSinkId` (Chromium/WebView2); dove manca, la pagina lo dice e non propone niente.
 */

export const ALERT_OUTPUT_KEY = 'aurora-alert-output';

/** Uscita scelta: l'id del browser (cambia da un PC all'altro) e il nome mostrato (serve a ritrovarla e a mostrarla se la scheda e' scollegata). */
export interface AlertOutput {
  id: string;
  label: string;
}

export interface OutputChoice {
  id: string;
  label: string;
}

type SinkContext = { setSinkId?: (id: string) => Promise<void> };

type ReadableStorage = Pick<Storage, 'getItem'> | null;
type WritableStorage = Pick<Storage, 'setItem' | 'removeItem'> | null;

function browserStorage(): Storage | null {
  try {
    return typeof localStorage === 'undefined' ? null : localStorage;
  } catch {
    return null;
  }
}

/** La scelta salvata; `null` = uscita predefinita del sistema. */
export function readAlertOutput(storage: ReadableStorage = browserStorage()): AlertOutput | null {
  try {
    const raw = storage?.getItem(ALERT_OUTPUT_KEY);
    if (!raw) return null;
    const parsed: unknown = JSON.parse(raw);
    if (parsed && typeof parsed === 'object') {
      const { id, label } = parsed as { id?: unknown; label?: unknown };
      if (typeof id === 'string' && id !== '' && id !== 'default') return { id, label: typeof label === 'string' ? label : '' };
    }
  } catch {
    // un valore rovinato vale «predefinita»
  }
  return null;
}

export function writeAlertOutput(value: AlertOutput | null, storage: WritableStorage = browserStorage()): void {
  try {
    if (value === null) storage?.removeItem(ALERT_OUTPUT_KEY);
    else storage?.setItem(ALERT_OUTPUT_KEY, JSON.stringify(value));
  } catch {
    // memoria piena o negata: la scelta vale solo fino alla chiusura
  }
}

/** Il browser sa scegliere l'uscita di un contesto audio? */
export function canChooseAlertOutput(ctx: unknown = typeof AudioContext === 'undefined' ? null : AudioContext.prototype): boolean {
  return !!ctx && typeof (ctx as SinkContext).setSinkId === 'function';
}

/**
 * Manda l'audio del contesto sulla scheda scelta (`null` = predefinita). Se la scheda non c'e' piu' o il browser rifiuta, torna alla
 * predefinita e dice `false`: gli avvisi non devono mai restare muti per una scheda scollegata.
 */
export async function applyAlertOutput(ctx: AudioContext | null, value: AlertOutput | null): Promise<boolean> {
  const sink = ctx as unknown as SinkContext | null;
  if (!sink || typeof sink.setSinkId !== 'function') return value === null;
  try {
    await sink.setSinkId(value?.id ?? '');
    return true;
  } catch {
    try {
      await sink.setSinkId('');
    } catch {
      // niente da fare: resta quella che c'e'
    }
    return value === null;
  }
}

/** Il nome senza il prefisso «Default - » / «Predefinito - » che Chromium mette alla voce predefinita. */
export function cleanOutputLabel(label: string): string {
  return label.replace(/^(default|predefinito|par défaut|standard|predeterminado|predefinição)\s*[-–]\s*/i, '').trim();
}

/** Le uscite audio che il browser vede; senza il permesso dell'audio i nomi sono vuoti (`named` false). */
export async function listAlertOutputs(): Promise<{ outputs: OutputChoice[]; named: boolean }> {
  try {
    const all = await navigator.mediaDevices.enumerateDevices();
    const outs = all.filter((d) => d.kind === 'audiooutput' && d.deviceId !== 'communications');
    const named = outs.length > 0 && outs.every((d) => d.label !== '');
    const outputs = outs
      .filter((d) => d.deviceId !== 'default' && d.label !== '')
      .map((d) => ({ id: d.deviceId, label: cleanOutputLabel(d.label) }));
    return { outputs, named };
  } catch {
    return { outputs: [], named: false };
  }
}

/**
 * Chiede al browser il permesso dell'audio, solo per far comparire i nomi delle schede: il microfono si apre e si chiude subito, niente
 * viene registrato. `false` se l'utente rifiuta o non c'e' un microfono.
 */
export async function unlockOutputNames(): Promise<boolean> {
  try {
    const stream = await navigator.mediaDevices.getUserMedia({ audio: true });
    for (const track of stream.getTracks()) track.stop();
    return true;
  } catch {
    return false;
  }
}

/** Gli stessi nomi, per confrontare quello che dice il motore con quello che dice il browser. */
export function sameDeviceName(a: string, b: string): boolean {
  const x = cleanOutputLabel(a).toLowerCase();
  const y = cleanOutputLabel(b).toLowerCase();
  return x !== '' && y !== '' && (x === y || x.includes(y) || y.includes(x));
}
