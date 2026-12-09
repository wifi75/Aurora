export type BackendKind = 'webgpu' | 'webgl2';

export interface WaterfallBackend {
  readonly kind: BackendKind;
  init(canvas: HTMLCanvasElement): Promise<void>;
  /**
   * Aggiunge una riga: il livello `y` di ogni pixel come byte (`codeOfY`), riscalata alla larghezza della texture.
   * `flag` 1 e 2 disegnano la riga di inizio periodo, verde (solo ricezione) o gialla (si e' trasmesso), come JTDX.
   */
  pushRow(row: Uint8Array, flag?: 0 | 1 | 2): void;
  /** Guadagno e zero della cascata (i cursori Gain e Zero di JTDX, -50...50): valgono subito per tutta la storia gia' scorsa. */
  setTone(gain: number, zero: number): void;
  /** La tavolozza da 256 voci RGBA. */
  setPalette(lut: Uint8Array): void;
  resize(widthPx: number, heightPx: number): void;
  /**
   * Il contesto grafico e' perso (processo GPU di WebView2 ripartito, driver reimpostato, finestra ricreata): da li' il canvas
   * resta bianco e non torna da solo, quindi chi usa il renderer ne crea uno nuovo. Non si chiama dopo `destroy()`.
   */
  onLost?(callback: (reason: string) => void): void;
  destroy(): void;
}

export interface BackendEnv {
  hasWebGPU: boolean;
  hasWebGL2: boolean;
  forced?: BackendKind;
}

/** Sceglie il renderer: WebGPU se c'e', altrimenti WebGL2; un'imposizione vale solo se disponibile. */
export function chooseBackend(env: BackendEnv): BackendKind | 'none' {
  const available = (k: BackendKind) => (k === 'webgpu' ? env.hasWebGPU : env.hasWebGL2);
  if (env.forced && available(env.forced)) return env.forced;
  if (env.hasWebGPU) return 'webgpu';
  if (env.hasWebGL2) return 'webgl2';
  return 'none';
}

async function detect(): Promise<{ hasWebGPU: boolean; hasWebGL2: boolean }> {
  let hasWebGPU = false;
  try {
    hasWebGPU = !!navigator.gpu && !!(await navigator.gpu.requestAdapter());
  } catch {
    hasWebGPU = false;
  }
  // canvas temporaneo: un canvas che ha preso un contesto non puo' cambiarlo
  const probe = document.createElement('canvas');
  const probeGl = probe.getContext('webgl2');
  const hasWebGL2 = !!probeGl;
  // il contesto di prova va rilasciato subito: ogni tentativo ne lasciava uno vivo e al limite del browser (circa 16) i piu' vecchi,
  // cascata compresa, venivano persi
  probeGl?.getExtension('WEBGL_lose_context')?.loseContext();
  return { hasWebGPU, hasWebGL2 };
}

async function instantiate(kind: BackendKind): Promise<WaterfallBackend> {
  if (kind === 'webgpu') return new (await import('./webgpu')).WebGpuWaterfall();
  return new (await import('./webgl2')).WebGl2Waterfall();
}

/** Crea e inizializza il miglior renderer disponibile; ripiega su WebGL2 se WebGPU fallisce. */
export async function createBackend(canvas: HTMLCanvasElement, forced?: BackendKind): Promise<WaterfallBackend | null> {
  const env = { ...(await detect()), forced };
  const first = chooseBackend(env);
  if (first === 'none') return null;
  try {
    const backend = await instantiate(first);
    await backend.init(canvas);
    return backend;
  } catch (error) {
    // un canvas che ha preso un contesto non puo' prenderne un altro: il ripiego
    // su WebGL2 spetta a chi chiama, con un canvas nuovo e `forced: 'webgl2'`
    console.warn(`Renderer ${first} non disponibile`, error);
    return null;
  }
}
