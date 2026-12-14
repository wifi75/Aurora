import { describe, expect, it } from 'vitest';
import { JitterBuffer, LinearResampler, decodePcm16, rxAudioUrl } from './rxAudio';

describe('JitterBuffer', () => {
  it('suona solo dopo la riserva e poi in ordine', () => {
    const b = new JitterBuffer(10, 4);
    const out = new Float32Array(3);
    b.push([1, 2, 3]);
    b.pull(out);
    expect([...out]).toEqual([0, 0, 0]);
    b.push([4]);
    b.pull(out);
    expect([...out]).toEqual([1, 2, 3]);
  });

  it('oltre il tetto butta i campioni vecchi e non cresce', () => {
    const b = new JitterBuffer(5, 1);
    expect(b.push([1, 2, 3, 4])).toBe(0);
    expect(b.push([5, 6, 7])).toBe(2);
    expect(b.length).toBe(5);
    const out = new Float32Array(5);
    b.pull(out);
    expect([...out]).toEqual([3, 4, 5, 6, 7]);
    expect(b.push(Array.from({ length: 12 }, (_, i) => i))).toBe(7);
    expect(b.length).toBe(5);
    b.pull(out);
    expect([...out]).toEqual([7, 8, 9, 10, 11]);
  });

  it('se si svuota da silenzio e riaspetta la riserva', () => {
    const b = new JitterBuffer(10, 3);
    b.push([1, 2, 3]);
    const out = new Float32Array(5);
    b.pull(out);
    expect([...out]).toEqual([1, 2, 3, 0, 0]);
    b.push([9]);
    b.pull(out);
    expect([...out]).toEqual([0, 0, 0, 0, 0]);
  });
});

describe('LinearResampler', () => {
  it('da 8 kHz a 48 kHz moltiplica per sei, anche a pezzi', () => {
    const r = new LinearResampler(8000, 48000);
    let n = 0;
    for (let k = 0; k < 10; k++) n += r.process(new Float32Array(800)).length;
    expect(Math.abs(n - 48000)).toBeLessThanOrEqual(1);
  });

  it('da 8 kHz a 44,1 kHz: il conto torna e il segnale non salta tra i pacchetti', () => {
    const r = new LinearResampler(8000, 44100);
    const tone = Float32Array.from({ length: 8000 }, (_, i) => Math.sin((2 * Math.PI * 500 * i) / 8000));
    const parts: number[] = [];
    for (let k = 0; k < 10; k++) parts.push(...r.process(tone.subarray(k * 800, (k + 1) * 800)));
    expect(Math.abs(parts.length - 44100)).toBeLessThan(3);
    let maxStep = 0;
    for (let i = 1; i < parts.length; i++) maxStep = Math.max(maxStep, Math.abs(parts[i]! - parts[i - 1]!));
    // un tono a 500 Hz cambia al massimo di 2*pi*500/44100 = 0,071 per campione
    expect(maxStep).toBeLessThan(0.08);
  });
});

describe('decodePcm16', () => {
  it('legge interi a 16 bit piccolo endian', () => {
    const buf = new ArrayBuffer(6);
    const v = new DataView(buf);
    v.setInt16(0, 16384, true);
    v.setInt16(2, -32768, true);
    v.setInt16(4, 0, true);
    expect([...decodePcm16(buf)]).toEqual([0.5, -1, 0]);
  });
});

describe('rxAudioUrl', () => {
  it('ws su http e wss su https', () => {
    expect(rxAudioUrl({ protocol: 'http:', host: '192.168.1.5:8787' })).toBe('ws://192.168.1.5:8787/api/v1/audio/rx');
    expect(rxAudioUrl({ protocol: 'https:', host: 'aurora.local' })).toBe('wss://aurora.local/api/v1/audio/rx');
  });
});
