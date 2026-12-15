import { act, render } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useStation } from '../state/station';

vi.mock('../lib/voice', () => ({ playAlert: vi.fn() }));
vi.mock('../lib/soundAssign', () => ({ ringState: () => ({ volume: 0.8 }), soundFor: () => 'file:jean-claude.mp3' }));

import { playAlert } from '../lib/voice';
import { QsoLoggedSound } from './QsoLoggedSound';

describe('QsoLoggedSound (#209, #210)', () => {
  beforeEach(() => {
    vi.mocked(playAlert).mockClear();
    useStation.setState({ justLogged: [] });
  });

  it('suona per ogni QSO registrato anche senza il pannello del log', () => {
    render(<QsoLoggedSound />);
    act(() => {
      useStation.getState().apply({ type: 'qso_logged', call: 'IU3ABC', grid: 'IO91', band: '20m', mode: 'FT8', freq_hz: 14_074_000, rst_sent: '-10', rst_rcvd: '-12', time_ms: 1000 });
    });
    expect(playAlert).toHaveBeenCalledWith('file:jean-claude.mp3', 0.8, { event: 'qso_logged', call: 'IU3ABC' });
  });

  it('non suona per un QSO vecchio trovato al montaggio', () => {
    useStation.setState({ justLogged: [{ call: 'IU3ABC', band: '20m', mode: 'FT8', rst_sent: '', rst_rcvd: '', time_ms: 0, freq_hz: 0, grid: '', at: Date.now() - 60_000 }] });
    render(<QsoLoggedSound />);
    expect(playAlert).not.toHaveBeenCalled();
  });
});
