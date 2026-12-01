import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AUTO_CLOSING_MAX_MS, AUTO_RX_DELAY_CHOICES_MS, AUTO_RX_DELAY_KEY, AUTO_RX_DELAY_MAX_MS, AUTO_RX_DELAY_MIN_MS, AUTO_RX_DELAY_MS, armAutoClose, clampAutoRxDelayMs, readAutoRxDelayMs, writeAutoRxDelayMs, autoCloseStep, autoShouldClose, autoShouldOpen, closeOnLeave, closingOver, openOutcome, shouldReopen, typedDuringOpen, type AutoCloseState, type AutoOpenState } from './digiTxAuto';

const idle: AutoOpenState = { auto: true, textMode: true, sending: false, opening: false, closing: false, macroBusy: false };
const done: AutoCloseState = { owned: true, sending: true, opening: false, closing: false, macroBusy: false, boxLength: 5, queued: 5, sent: 5 };

describe('autoShouldOpen', () => {
  it('Auto spento: scrivere non apre (tutto come prima)', () => {
    expect(autoShouldOpen({ ...idle, auto: false }, '', 'C')).toBe(false);
  });
  it('Auto acceso: il primo carattere scritto apre', () => {
    expect(autoShouldOpen(idle, '', 'C')).toBe(true);
    expect(autoShouldOpen(idle, 'CQ', 'CQ ')).toBe(true);
  });
  it('apre una volta sola: non con apertura in viaggio, trasmissione gia\' accesa o chiusura in corso', () => {
    expect(autoShouldOpen({ ...idle, opening: true }, 'C', 'CQ')).toBe(false);
    expect(autoShouldOpen({ ...idle, sending: true }, 'C', 'CQ')).toBe(false);
    expect(autoShouldOpen({ ...idle, closing: true }, 'C', 'CQ')).toBe(false);
  });
  it('Backspace, Taglia, Pulisci e soli spazi non aprono', () => {
    expect(autoShouldOpen(idle, 'CQ', 'C')).toBe(false);
    expect(autoShouldOpen(idle, 'CQ', '')).toBe(false);
    expect(autoShouldOpen(idle, '', '  ')).toBe(false);
    expect(autoShouldOpen(idle, 'CQ', 'CQ')).toBe(false);
  });
  it('fonia (SSB): mai', () => {
    expect(autoShouldOpen({ ...idle, textMode: false }, '', 'C')).toBe(false);
  });
  it('macro in viaggio: la trasmissione e\' della macro, nessuna seconda apertura', () => {
    expect(autoShouldOpen({ ...idle, macroBusy: true }, '', 'C')).toBe(false);
  });
});

describe('autoShouldClose', () => {
  it('testo tutto uscito: si chiude', () => {
    expect(autoShouldClose(done)).toBe(true);
  });
  it('testo ancora da uscire o non ancora passato al motore: non si chiude', () => {
    expect(autoShouldClose({ ...done, sent: 3 })).toBe(false);
    expect(autoShouldClose({ ...done, boxLength: 7 })).toBe(false);
  });
  it('scritto e cancellato prima che partisse: coda vuota, si chiude comunque (niente portante accesa per sempre)', () => {
    expect(autoShouldClose({ ...done, boxLength: 0, queued: 0, sent: 0 })).toBe(true);
  });
  it('trasmissione aperta con TX o da una macro: Auto non la chiude', () => {
    expect(autoShouldClose({ ...done, owned: false })).toBe(false);
    expect(autoShouldClose({ ...done, macroBusy: true })).toBe(false);
  });
  it('gia\' ferma (Esc, fine) o gia\' in chiusura: niente', () => {
    expect(autoShouldClose({ ...done, sending: false })).toBe(false);
    expect(autoShouldClose({ ...done, closing: true })).toBe(false);
    expect(autoShouldClose({ ...done, opening: true })).toBe(false);
  });
});

describe('armAutoClose', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('testo finito: chiude dopo la pausa, non prima', () => {
    const close = vi.fn();
    armAutoClose(() => done, close);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS - 1);
    expect(close).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(close).toHaveBeenCalledTimes(1);
  });
  it('un tasto premuto durante la pausa disarma: nessuna chiusura', () => {
    const close = vi.fn();
    const disarm = armAutoClose(() => done, close);
    vi.advanceTimersByTime(500);
    disarm();
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(close).not.toHaveBeenCalled();
  });
  it('Esc durante la pausa (trasmissione gia\' ferma): nessuna chiusura', () => {
    const close = vi.fn();
    let s = done;
    armAutoClose(() => s, close);
    s = { ...done, sending: false, owned: false };
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(close).not.toHaveBeenCalled();
  });
  it('macro premuta durante la pausa: la chiude la macro, non Auto', () => {
    const close = vi.fn();
    let s = done;
    armAutoClose(() => s, close);
    s = { ...done, owned: false };
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(close).not.toHaveBeenCalled();
  });
  it('trasmissione non di Auto (TX a mano, macro): non arma niente', () => {
    const close = vi.fn();
    armAutoClose(() => ({ ...done, owned: false }), close);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS * 3);
    expect(close).not.toHaveBeenCalled();
  });
  it('Auto spento a meta\': la trasmissione aperta da Auto si chiude lo stesso a fine testo (il PTT non resta acceso)', () => {
    // la chiusura non dipende da Auto acceso: lo stato non lo contiene nemmeno, conta solo `owned`
    const close = vi.fn();
    armAutoClose(() => done, close);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(close).toHaveBeenCalledTimes(1);
  });
  it('WORDMODE: l\'ultima parola senza spazio parte dopo la pausa, poi si chiude', () => {
    const close = vi.fn();
    const flush = vi.fn();
    let s: AutoCloseState = { ...done, boxLength: 12, queued: 9, sent: 9 };
    armAutoClose(() => s, close, flush, () => true);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(flush).toHaveBeenCalledTimes(1);
    expect(close).not.toHaveBeenCalled();
    // la parola e' passata al motore ed e' uscita: il giro dopo chiude
    s = { ...done, boxLength: 12, queued: 12, sent: 12 };
    armAutoClose(() => s, close, flush, () => true);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS);
    expect(close).toHaveBeenCalledTimes(1);
  });
});

describe('pausa scelta dall operatore', () => {
  beforeEach(() => vi.useFakeTimers());
  afterEach(() => vi.useRealTimers());

  it('senza impostazione la pausa vale 1,5 s (come prima)', () => {
    expect(AUTO_RX_DELAY_MS).toBe(1500);
    expect(readAutoRxDelayMs(null)).toBe(1500);
    expect(readAutoRxDelayMs({ getItem: () => null })).toBe(1500);
    expect(readAutoRxDelayMs({ getItem: () => '' })).toBe(1500);
    expect(readAutoRxDelayMs({ getItem: () => { throw new Error('no'); } })).toBe(1500);
  });
  it('il ritardo scelto viene usato: chiude dopo quel tempo, non prima', () => {
    for (const ms of AUTO_RX_DELAY_CHOICES_MS) {
      const close = vi.fn();
      armAutoClose(() => done, close, undefined, undefined, ms);
      vi.advanceTimersByTime(ms - 1);
      expect(close).not.toHaveBeenCalled();
      vi.advanceTimersByTime(1);
      expect(close).toHaveBeenCalledTimes(1);
    }
  });
  it('senza parametro la pausa resta 1,5 s', () => {
    const close = vi.fn();
    armAutoClose(() => done, close);
    vi.advanceTimersByTime(1499);
    expect(close).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(close).toHaveBeenCalledTimes(1);
  });
  it('limiti: sotto 0,3 s vale 0,3 s, sopra 3 s vale 3 s', () => {
    expect(clampAutoRxDelayMs(0)).toBe(AUTO_RX_DELAY_MIN_MS);
    expect(clampAutoRxDelayMs(-50)).toBe(300);
    expect(clampAutoRxDelayMs(299)).toBe(300);
    expect(clampAutoRxDelayMs(99999)).toBe(AUTO_RX_DELAY_MAX_MS);
    expect(clampAutoRxDelayMs(3001)).toBe(3000);
    expect(clampAutoRxDelayMs(800)).toBe(800);
    const close = vi.fn();
    armAutoClose(() => done, close, undefined, undefined, 10);
    vi.advanceTimersByTime(299);
    expect(close).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(close).toHaveBeenCalledTimes(1);
    const late = vi.fn();
    armAutoClose(() => done, late, undefined, undefined, 60000);
    vi.advanceTimersByTime(2999);
    expect(late).not.toHaveBeenCalled();
    vi.advanceTimersByTime(1);
    expect(late).toHaveBeenCalledTimes(1);
  });
  it('valori non numerici o infiniti tornano a 1,5 s', () => {
    for (const v of ['abc', NaN, Infinity, undefined, null, {}, '', '  ']) expect(clampAutoRxDelayMs(v)).toBe(1500);
    expect(clampAutoRxDelayMs('800')).toBe(800);
  });
  it('si salva e si rilegge, limitata', () => {
    const data: Record<string, string> = {};
    const st = { getItem: (k: string) => data[k] ?? null, setItem: (k: string, v: string) => { data[k] = v; } };
    expect(writeAutoRxDelayMs(st, 500)).toBe(500);
    expect(data[AUTO_RX_DELAY_KEY]).toBe('500');
    expect(readAutoRxDelayMs(st)).toBe(500);
    expect(writeAutoRxDelayMs(st, 50000)).toBe(3000);
    expect(readAutoRxDelayMs(st)).toBe(3000);
    data[AUTO_RX_DELAY_KEY] = 'xx';
    expect(readAutoRxDelayMs(st)).toBe(1500);
    data[AUTO_RX_DELAY_KEY] = '10';
    expect(readAutoRxDelayMs(st)).toBe(300);
    expect(() => writeAutoRxDelayMs({ setItem: () => { throw new Error('no'); } }, 500)).not.toThrow();
  });
  it('un nuovo tasto fa ripartire la pausa da capo (disarma e riarma)', () => {
    const close = vi.fn();
    let disarm = armAutoClose(() => done, close, undefined, undefined, 800);
    vi.advanceTimersByTime(700);
    disarm();
    disarm = armAutoClose(() => done, close, undefined, undefined, 800);
    vi.advanceTimersByTime(700);
    expect(close).not.toHaveBeenCalled();
    vi.advanceTimersByTime(100);
    expect(close).toHaveBeenCalledTimes(1);
  });
});

describe('autoCloseStep', () => {
  it('senza WORDMODE una parte non passata al motore non chiude e non manda', () => {
    expect(autoCloseStep({ ...done, boxLength: 7 })).toBeNull();
  });
  it('con WORDMODE la parte rimasta si manda solo quando il resto e\' uscito', () => {
    expect(autoCloseStep({ ...done, boxLength: 7 }, true)).toBe('flush');
    expect(autoCloseStep({ ...done, boxLength: 7, sent: 3 }, true)).toBeNull();
  });
});

describe('corse dell\'apertura e della chiusura', () => {
  it('Esc durante l\'apertura: alla risposta si ferma subito, senza prendere la trasmissione', () => {
    expect(openOutcome(true)).toBe('abort');
    expect(openOutcome(false)).toBe('take');
  });
  it('testo scritto mentre l\'apertura viaggiava: si accoda, non sparisce', () => {
    expect(typedDuringOpen('C', 'CQ ')).toBe('Q ');
    expect(typedDuringOpen('CQ', 'CQ')).toBe('');
    // la casella non continua il testo aperto (cancellato durante il viaggio): niente da accodare
    expect(typedDuringOpen('CQ', 'X')).toBe('');
  });
  it('chiusura bloccata: si lascia quando lo snapshot dice fermo, anche senza evento', () => {
    expect(closingOver(true, false, 0, 1)).toBe(true);
    expect(closingOver(true, true, 0, 1)).toBe(false);
  });
  it('chiusura bloccata: si lascia dopo il tempo massimo anche se lo snapshot dice ancora sending', () => {
    expect(closingOver(true, true, 1000, 1000 + AUTO_CLOSING_MAX_MS - 1)).toBe(false);
    expect(closingOver(true, true, 1000, 1000 + AUTO_CLOSING_MAX_MS)).toBe(true);
    expect(closingOver(false, false, 0, 1e9)).toBe(false);
  });
  it('lasciando la pagina: si chiude solo la trasmissione di Auto ancora accesa', () => {
    expect(closeOnLeave(true, true)).toBe(true);
    expect(closeOnLeave(false, true)).toBe(false);
    expect(closeOnLeave(true, false)).toBe(false);
  });
  it('riapertura dopo la chiusura: solo con tutto in ordine e Auto acceso', () => {
    const ok = { reopen: true, closing: false, sending: false, progressEmpty: true, auto: true, box: 'TU', macroBusy: false };
    expect(shouldReopen(ok)).toBe(true);
    expect(shouldReopen({ ...ok, reopen: false })).toBe(false);
    expect(shouldReopen({ ...ok, auto: false })).toBe(false);
    expect(shouldReopen({ ...ok, progressEmpty: false })).toBe(false);
    expect(shouldReopen({ ...ok, sending: true })).toBe(false);
    expect(shouldReopen({ ...ok, closing: true })).toBe(false);
    expect(shouldReopen({ ...ok, box: '  ' })).toBe(false);
    expect(shouldReopen({ ...ok, macroBusy: true })).toBe(false);
  });
});
