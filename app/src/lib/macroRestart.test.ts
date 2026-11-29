import { describe, expect, it } from 'vitest';
import { createLatestSequencer, restartBox } from './macroRestart';

/** Un motore finto: la coda non ancora modulata si sostituisce a ogni ripartenza, `taken` caratteri sono gia' partiti. */
function fakeEngine() {
  let out = '';
  let pending = '';
  return {
    restart(text: string) {
      const kept = out.length;
      pending = text;
      return Promise.resolve(kept);
    },
    modulate(n: number) {
      out += pending.slice(0, n);
      pending = pending.slice(n);
    },
    finish() {
      out += pending;
      pending = '';
      return out;
    },
  };
}

describe('macro ripremuta', () => {
  const F2 = 'CQ TEST IU3ABC IU3ABC';

  it('F2 tre volte: parte solo l\'ultima intera, dall\'inizio', async () => {
    const eng = fakeEngine();
    const seq = createLatestSequencer();
    let box = '';
    const press = (text: string) => {
      const r = seq.run(() => eng.restart(text));
      return r.done.then((kept) => {
        box = restartBox(box, kept, text);
        return r.gen;
      });
    };
    const g1 = await press(F2);
    eng.modulate(5);
    const g2 = await press(F2);
    eng.modulate(3);
    const g3 = await press(F2);
    expect(seq.isLatest(g1)).toBe(false);
    expect(seq.isLatest(g2)).toBe(false);
    expect(seq.isLatest(g3)).toBe(true);
    expect(eng.finish()).toBe('CQ TECQ ' + F2);
    expect(box).toBe('CQ TECQ ' + F2);
  });

  it('F2 poi F3: F3 sostituisce il resto di F2', async () => {
    const eng = fakeEngine();
    const seq = createLatestSequencer();
    await seq.run(() => eng.restart(F2)).done;
    eng.modulate(8);
    await seq.run(() => eng.restart('TU 73')).done;
    expect(eng.finish()).toBe('CQ TEST TU 73');
  });

  it('le pressioni rapide arrivano al motore in ordine e senza limite', async () => {
    const seq = createLatestSequencer();
    const order: number[] = [];
    const runs = Array.from({ length: 50 }, (_, i) =>
      seq.run(() => new Promise<number>((res) => setTimeout(() => (order.push(i), res(i)), (50 - i) % 7))),
    );
    await Promise.all(runs.map((r) => r.done));
    expect(order).toEqual(Array.from({ length: 50 }, (_, i) => i));
    expect(runs.filter((r) => seq.isLatest(r.gen)).length).toBe(1);
    expect(seq.isLatest(runs[49]!.gen)).toBe(true);
  });

  it('un errore non blocca le pressioni dopo; Esc rende vecchie tutte', async () => {
    const seq = createLatestSequencer();
    const a = seq.run(() => Promise.reject(new Error('busy')));
    const b = seq.run(() => Promise.resolve(2));
    await expect(a.done).rejects.toThrow('busy');
    await expect(b.done).resolves.toBe(2);
    seq.cancel();
    expect(seq.isLatest(b.gen)).toBe(false);
  });

  it('la finestra tiene solo i caratteri gia\' modulati', () => {
    expect(restartBox('CQ TEST IU3ABC', 4, 'TU')).toBe('CQ TTU');
    expect(restartBox('AB', 9, 'X')).toBe('ABX');
    expect(restartBox('AB', -1, 'X')).toBe('X');
  });
});

import { shortKey } from '../components/digi/ControlBar';
describe('tasto nel pulsante', () => {
  it('forma breve', () => {
    expect(shortKey('F1')).toBe('F1');
    expect(shortKey('Ctrl-F2')).toBe('C-F2');
    expect(shortKey('Shift-F12')).toBe('S-F12');
    expect(shortKey('Ctrl-Shift-F3')).toBe('CS-F3');
  });
});

import { macroTxStep as step } from './macroRestart';
import { runMacro as runM, type MacroContext as Ctx } from './macroLang';
import { planMacro as planM } from './macroPlan';

describe('macroTxStep: una macro con solo <RX> mentre si trasmette', () => {
  const c = { mycall: 'iu3abc', myname: '', myqth: '', mywwloc: 'io91wm', call: '', name: '', qth: '', wwloc: '', rstr: '', rsts: '', notes: '', nrr: '', nrs: '', startTime: null, now: new Date(0), dialHz: 0, band: '', modeName: 'RTTY', qsoNumber: 1 } as Ctx;
  const decide = (script: string, busy: boolean) => {
    const p = planM(runM(script, c).steps, busy);
    return { p, s: step(p.text, busy, p.tx !== 'stop' && !p.rxAfter, p.tx === 'stop') };
  };
  it.each(['<RX>', '<RXANDCLEAR>', '<RXC>', '<RXE>'])('%s da solo in trasmissione torna in ricezione a fine testo (come il riferimento)', (m) => {
    expect(decide(m, true).s).toEqual({ kind: 'close' });
  });
  it('<RXC> da solo pulisce poi la finestra', () => {
    expect(decide('<RXC>', true).p.clearAfter).toBe(true);
  });
  it('<TXTOGGLE> in trasmissione chiude a fine testo, non butta il testo', () => {
    expect(decide('<TXTOGGLE>', true).s).toEqual({ kind: 'close' });
  });
  it('senza trasmissione <RX> non chiede niente', () => {
    expect(decide('<RX>', false).s).toEqual({ kind: 'none' });
  });
  it('<RX> prima di <TX>: il testo parte', () => {
    expect(decide('<RX><TX>CQ<RX>', false).s).toEqual({ kind: 'restart', text: 'CQ', open: false });
  });
  it('una macro con testo premuta mentre si trasmette si accoda, non ricomincia', () => {
    expect(decide('<TX>TU 73<RX>', true).s).toEqual({ kind: 'append', text: 'TU 73', open: false });
    expect(decide('<TX>CQ CQ', true).s).toEqual({ kind: 'append', text: 'CQ CQ', open: true });
  });
});
