import { describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { rxWindowRows, stickyRxWindowRows } from './rxWindowRows';

const row = (id: number, freq_hz: number, text: string): DecodedMessage => ({ id, time_ms: 45_000_000 + id, snr: -10, delta_time: 0.2, freq_hz, text, tag: null });

describe('rxWindowRows', () => {
  const rows = [
    row(1, 1500, 'CQ DX BB2BB FN42'),
    row(2, 2300, 'IU3ABC BB2BB -10'),
    row(3, 2400, 'K1ABC BB2BB RR73'),
    row(4, 900, 'CQ CC3CC JO31'),
  ];
  const base = { rxHz: 1500, windowHz: 50, myCall: 'IU3ABC', dxCall: 'BB2BB' };

  it('keeps the rows near the Rx frequency and the messages to me', () => {
    expect(rxWindowRows(rows, { ...base, allOfDx: false }).map((d) => d.id)).toEqual([1, 2]);
  });

  it('adds every message sent by the station in QSO, wherever it is, when asked', () => {
    expect(rxWindowRows(rows, { ...base, allOfDx: true }).map((d) => d.id)).toEqual([1, 2, 3]);
  });
});

describe('stickyRxWindowRows (#173)', () => {
  it('keeps the rows already shown when the Rx frequency moves, and adds the new ones', () => {
    const kept = new Set<number>();
    const first = [row(1, 1500, 'K1ABC TO9W -05'), row(2, 900, 'CQ CC3CC JO31')];
    const opts = { rxHz: 1500, windowHz: 50, myCall: 'IU3ABC', dxCall: null, allOfDx: false };
    expect(stickyRxWindowRows(first, opts, kept).map((d) => d.id)).toEqual([1]);
    const next = [row(3, 2000, 'TO9W IU3ABC IO91'), ...first];
    expect(stickyRxWindowRows(next, { ...opts, rxHz: 2000 }, kept).map((d) => d.id)).toEqual([3, 1]);
  });
});
