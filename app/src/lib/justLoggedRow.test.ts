import { describe, expect, it } from 'vitest';
import { useStation } from '../state/station';

describe('justLogged', () => {
  it('porta con se la frequenza e il locatore del QSO appena salvato', () => {
    useStation.setState({ justLogged: [] });
    useStation.getState().apply({ type: 'qso_logged', call: 'IU3ABC', grid: 'IO91', band: '20m', mode: 'CW', freq_hz: 14_028_031, rst_sent: '59', rst_rcvd: '59', time_ms: 1000 });
    const row = useStation.getState().justLogged[0];
    expect(row?.freq_hz).toBe(14_028_031);
    expect(row?.grid).toBe('IO91');
  });
});
