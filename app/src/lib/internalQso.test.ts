import { describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => ({ getLogQsos: vi.fn() }));
import { getLogQsos } from '../api/client';
import { findInternalQso } from './internalQso';

const row = (id: number, call: string, date: string, time: string, band = '20m', mode = 'CW') => ({ id, call, date, time, band, mode, freq_hz: 0, rst_sent: '59', rst_rcvd: '59', grid: '', country: '' });

describe('findInternalQso', () => {
  it('finds the copy of a QSO in the internal log by call, band, mode, day and nearest time', async () => {
    vi.mocked(getLogQsos).mockResolvedValue({ total: 3, qsos: [row(3, 'IU3ABC', '2026-11-29', '10:20:00'), row(2, 'IU3ABC', '2026-11-29', '09:52:00'), row(1, 'IU3ABC', '2026-11-28', '09:52:00')] } as never);
    const q = { date: '2026-11-29T09:55:00Z', call: 'iu3abc', band: '20m', mode: 'CW', rst_sent: '59', rst_rcvd: '59', country: '', grid: '' };
    expect((await findInternalQso(q))?.id).toBe(2);
  });

  it('returns null when nothing matches', async () => {
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [row(1, 'IU3ABC', '2026-11-29', '09:52:00', '40m')] } as never);
    const q = { date: '2026-11-29T09:52:00Z', call: 'IU3ABC', band: '20m', mode: 'CW', rst_sent: '', rst_rcvd: '', country: '', grid: '' };
    expect(await findInternalQso(q)).toBeNull();
  });
});
