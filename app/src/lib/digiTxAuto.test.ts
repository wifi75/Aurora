import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AUTO_RX_DELAY_MS, armAutoClose, autoShouldClose, autoShouldOpen, type AutoCloseState, type AutoOpenState } from './digiTxAuto';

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
  it('Auto spento o trasmissione non di Auto: non arma niente', () => {
    const close = vi.fn();
    armAutoClose(() => ({ ...done, owned: false }), close);
    vi.advanceTimersByTime(AUTO_RX_DELAY_MS * 3);
    expect(close).not.toHaveBeenCalled();
  });
});
