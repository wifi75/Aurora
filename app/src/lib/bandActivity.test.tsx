import { render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { DecodeList } from '../components/DecodeList';
import { bandRowsWithRxWindow } from './bandActivity';

const at = (h: number, m: number, s: number) => ((h * 60 + m) * 60 + s) * 1000;
let next = 1;
const rx = (time_ms: number, text: string, snr = -12): DecodedMessage => ({ id: next++, time_ms, snr, delta_time: 0.2, freq_hz: 1200 + next * 10, text, tag: null });

// la sequenza dello screenshot di #193 (Pere): UT0UE chiama CQ, gli rispondo, mi da' RR73, gli mando 73; nel frattempo altre stazioni
const activity: DecodedMessage[] = [
  rx(at(9, 58, 45), 'CQ UT0UE KN29'),
  rx(at(9, 58, 45), 'CQ F5RMK JN18'),
  rx(at(9, 59, 15), 'CQ UT0UE KN29'),
  rx(at(9, 59, 15), 'CQ 4Z5PT KM72'),
  rx(at(9, 59, 45), 'CQ UT0UE KN29'),
  rx(at(9, 59, 45), 'CQ SV5AZK KM46'),
  rx(at(10, 0, 15), 'CQ F5RMK JN18'),
  rx(at(10, 0, 45), 'IU3ABC UT0UE RR73', -21),
  rx(at(10, 0, 45), 'CQ 4Z5PT KM72'),
].reverse();

describe('Attivita\' di banda con «Messaggi del QSO solo nella Finestra RX» (#193)', () => {
  it('keeps the newest message of the station in QSO, during and right after the QSO', () => {
    const rows = bandRowsWithRxWindow(activity, 'IU3ABC', 'UT0UE');
    // il messaggio a me resta solo nella Finestra RX; il suo ultimo CQ resta qui, gli altri CQ e le altre stazioni come prima
    expect(rows.filter((d) => d.text.includes('UT0UE')).map((d) => d.time_ms)).toEqual([at(9, 59, 45)]);
    expect(rows.some((d) => d.text === 'IU3ABC UT0UE RR73')).toBe(false);
    expect(rows.filter((d) => !d.text.includes('UT0UE'))).toEqual(activity.filter((d) => !d.text.includes('UT0UE')));
    render(<DecodeList decodes={rows} myGrid="IO91wm" myCall="IU3ABC" dxCall="UT0UE" onReply={() => {}} allColumns />);
    expect(screen.getAllByText(/UT0UE/).length).toBeGreaterThan(0);
  });

  it('without a DX in QSO it changes nothing but the messages to me', () => {
    expect(bandRowsWithRxWindow(activity, 'IU3ABC', null)).toEqual(activity.filter((d) => !d.text.startsWith('IU3ABC')));
  });
});
