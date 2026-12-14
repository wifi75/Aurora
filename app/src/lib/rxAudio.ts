/**
 * Ascolto dal telefono dell'audio ricevuto dal PC (`/api/v1/audio/rx`): PCM 16 bit mono a 8 kHz, pacchetti di 100 ms.
 *
 * Qui la logica pura (coda con tetto che butta i campioni vecchi, ricampionamento lineare con lo stato tra un pacchetto e l'altro) e il
 * riproduttore Web Audio (ScriptProcessor: funziona anche su http in rete di casa, dove l'AudioWorklet non c'e'). Spento di fabbrica: si accende
 * solo dal menu della barra in alto e non si ricorda (a ogni apertura della pagina riparte spento).
 */

/** Frequenza dei campioni in arrivo (la dice anche il primo messaggio del motore). */
export const SOURCE_RATE = 8000;
/** Riserva di partenza: si comincia a suonare con 0,3 s in coda. */
export const TARGET_SECS = 0.3;
/** Tetto della coda: oltre 1 s si buttano i campioni piu' vecchi (il telefono resta vicino al tempo reale). */
export const MAX_SECS = 1;

/** Coda circolare di campioni con un tetto: chi scrive troppo butta i piu' vecchi, chi legge senza dati riceve silenzio. */
export class JitterBuffer {
  private readonly data: Float32Array;
  private start = 0;
  private count = 0;
  private primed = false;

  constructor(
    private readonly capacity: number,
    private readonly target: number,
  ) {
    this.data = new Float32Array(capacity);
  }

  get length(): number {
    return this.count;
  }

  /** Aggiunge campioni; se non ci stanno si buttano i piu' vecchi. Ritorna quanti ne ha buttati. */
  push(samples: ArrayLike<number>): number {
    let dropped = 0;
    let src = 0;
    let n = samples.length;
    if (n > this.capacity) {
      dropped += n - this.capacity;
      src = n - this.capacity;
      n = this.capacity;
    }
    const over = this.count + n - this.capacity;
    if (over > 0) {
      this.start = (this.start + over) % this.capacity;
      this.count -= over;
      dropped += over;
    }
    for (let i = 0; i < n; i++) {
      this.data[(this.start + this.count + i) % this.capacity] = samples[src + i]!;
    }
    this.count += n;
    if (this.count >= this.target) this.primed = true;
    return dropped;
  }

  /** Riempie `out`: finche' la riserva non e' pronta, o se la coda si svuota, silenzio (e si aspetta di nuovo la riserva). */
  pull(out: Float32Array): void {
    if (!this.primed) {
      out.fill(0);
      return;
    }
    const n = Math.min(out.length, this.count);
    for (let i = 0; i < n; i++) out[i] = this.data[(this.start + i) % this.capacity]!;
    out.fill(0, n);
    this.start = (this.start + n) % this.capacity;
    this.count -= n;
    if (this.count === 0) this.primed = false;
  }
}

/** Ricampionamento lineare da `from` a `to` Hz, con l'ultimo campione e la fase tenuti tra un pacchetto e l'altro (niente clic ai bordi). */
export class LinearResampler {
  private readonly step: number;
  private pos = 0;
  private last = 0;
  private started = false;

  constructor(from: number, to: number) {
    this.step = from / to;
  }

  process(input: Float32Array): Float32Array {
    if (input.length === 0) return new Float32Array(0);
    // `pos` conta dal campione `last` (indice -1 rispetto a `input`)
    const at = (i: number) => (i < 0 ? this.last : input[i]!);
    if (!this.started) {
      this.last = input[0]!;
      this.started = true;
    }
    const out: number[] = [];
    while (this.pos < input.length) {
      const i = Math.floor(this.pos) - 1;
      const frac = this.pos - Math.floor(this.pos);
      out.push(at(i) * (1 - frac) + at(i + 1) * frac);
      this.pos += this.step;
    }
    this.pos -= input.length;
    this.last = input[input.length - 1]!;
    return Float32Array.from(out);
  }
}

/** Da un pacchetto binario PCM 16 bit piccolo endian a campioni -1..1. */
export function decodePcm16(buf: ArrayBuffer): Float32Array {
  const view = new DataView(buf);
  const n = Math.floor(buf.byteLength / 2);
  const out = new Float32Array(n);
  for (let i = 0; i < n; i++) out[i] = view.getInt16(i * 2, true) / 32768;
  return out;
}

export function rxAudioUrl(loc: Pick<Location, 'protocol' | 'host'> = location): string {
  return `${loc.protocol === 'https:' ? 'wss' : 'ws'}://${loc.host}/api/v1/audio/rx`;
}

export type RxAudioState = 'off' | 'starting' | 'on' | 'blocked' | 'error' | 'paused';

type AudioCtor = typeof AudioContext;

/** Il riproduttore: si crea e si avvia SOLO dentro il gestore di un tocco (iPhone). */
export class RxAudioPlayer {
  private ctx: AudioContext | null = null;
  private node: ScriptProcessorNode | null = null;
  private socket: WebSocket | null = null;
  private buffer: JitterBuffer | null = null;
  private resampler: LinearResampler | null = null;
  bytes = 0;

  constructor(private readonly onState: (s: RxAudioState) => void) {}

  /** Va chiamata in modo sincrono dal clic: crea l'AudioContext e chiede `resume()` prima di ogni attesa. */
  start(): void {
    this.stop();
    const Ctor: AudioCtor | undefined = window.AudioContext ?? (window as unknown as { webkitAudioContext?: AudioCtor }).webkitAudioContext;
    if (!Ctor) {
      this.onState('error');
      return;
    }
    // iPhone: senza questo l'interruttore del silenzioso spegne l'audio della pagina
    try {
      const session = (navigator as unknown as { audioSession?: { type: string } }).audioSession;
      if (session) session.type = 'playback';
    } catch {
      // non c'e': pazienza
    }
    let ctx: AudioContext;
    try {
      ctx = new Ctor();
    } catch {
      this.onState('error');
      return;
    }
    this.ctx = ctx;
    const resumed = ctx.resume();
    const rate = ctx.sampleRate;
    this.buffer = new JitterBuffer(Math.round(rate * MAX_SECS), Math.round(rate * TARGET_SECS));
    this.resampler = new LinearResampler(SOURCE_RATE, rate);
    const node = ctx.createScriptProcessor(2048, 0, 1);
    node.onaudioprocess = (e) => this.buffer?.pull(e.outputBuffer.getChannelData(0));
    node.connect(ctx.destination);
    this.node = node;
    this.onState('starting');
    void resumed
      .then(() => {
        if (this.ctx !== ctx) return;
        if (ctx.state !== 'running') {
          this.onState('blocked');
          return;
        }
        this.open();
      })
      .catch(() => {
        if (this.ctx === ctx) this.onState('blocked');
      });
  }

  private open(): void {
    const socket = new WebSocket(rxAudioUrl());
    socket.binaryType = 'arraybuffer';
    socket.onmessage = (e) => {
      if (!(e.data instanceof ArrayBuffer) || !this.buffer || !this.resampler) return;
      this.bytes += e.data.byteLength;
      this.buffer.push(this.resampler.process(decodePcm16(e.data)));
    };
    socket.onopen = () => this.onState('on');
    socket.onclose = () => {
      if (this.socket === socket) {
        this.socket = null;
        this.onState('error');
      }
    };
    this.socket = socket;
  }

  /** Dopo il blocco dello schermo il contesto resta sospeso: serve un tocco per riprendere. */
  isSuspended(): boolean {
    return this.ctx !== null && this.ctx.state !== 'running';
  }

  stop(): void {
    const socket = this.socket;
    this.socket = null;
    socket?.close();
    if (this.node) {
      this.node.onaudioprocess = null;
      this.node.disconnect();
    }
    this.node = null;
    void this.ctx?.close().catch(() => undefined);
    this.ctx = null;
    this.buffer = null;
    this.resampler = null;
    this.bytes = 0;
  }
}
