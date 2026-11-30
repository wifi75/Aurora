import { act, render } from '@testing-library/react';
import { beforeEach, describe, expect, it } from 'vitest';
import { useToasts } from '../lib/toast';
import { useStation } from '../state/station';
import { alertText } from './TxPanel';
import { TX_STOPPED_TOAST_MS, TxStoppedToast } from './TxStoppedToast';

const setAlerts = (tx_alerts: unknown[]) =>
  useStation.getState().apply({ type: 'status', dial_hz: 14_074_000, mode: 'FT8', tx_enabled: true, transmitting: false, decoding: false, de_call: 'IU3ABC', de_grid: 'IO91', tx_alerts } as never);
const t = ((key: string, p?: Record<string, unknown>) => `${key}${p?.call ? `:${p.call}` : ''}`) as never;

beforeEach(() => {
  useToasts.setState({ toasts: [] });
  useStation.getState().reset();
});

describe('TxStoppedToast', () => {
  it('shows one 30-second notification per stop and not again while the same alert stays in the status', () => {
    render(<TxStoppedToast />);
    act(() => setAlerts([{ kind: 'tx_stopped', detail: 'finished|K1ABC' }]));
    expect(useToasts.getState().toasts).toHaveLength(1);
    expect(useToasts.getState().toasts[0]?.ms).toBe(TX_STOPPED_TOAST_MS);
    expect(TX_STOPPED_TOAST_MS).toBe(30_000);
    act(() => setAlerts([{ kind: 'tx_stopped', detail: 'finished|K1ABC' }]));
    expect(useToasts.getState().toasts).toHaveLength(1);
  });

  it('shows the stop even when info notifications are turned off (it used to be a red bar always visible)', async () => {
    const { useToastPrefs, defaultToastPrefs } = await import('../lib/toastPrefs');
    const before = useToastPrefs.getState().prefs;
    const off = defaultToastPrefs();
    off.show.info = false;
    useToastPrefs.setState({ prefs: off });
    try {
      render(<TxStoppedToast />);
      act(() => setAlerts([{ kind: 'tx_stopped', detail: 'finished|K1ABC' }]));
      expect(useToasts.getState().toasts).toHaveLength(1);
    } finally {
      useToastPrefs.setState({ prefs: before });
    }
  });

  it('shows nothing for other alerts and a new one after the alert went away', () => {
    render(<TxStoppedToast />);
    act(() => setAlerts([{ kind: 'high_swr', value: 5, limit: 2.5 }]));
    expect(useToasts.getState().toasts).toHaveLength(0);
    act(() => setAlerts([{ kind: 'tx_stopped', detail: 'finished|K1ABC' }]));
    act(() => setAlerts([]));
    useToasts.setState({ toasts: [] });
    act(() => setAlerts([{ kind: 'tx_stopped', detail: 'finished|K1ABC' }]));
    expect(useToasts.getState().toasts).toHaveLength(1);
  });
});

describe('alertText of a stop', () => {
  it('names the station when it is known and does not write a dash when it is not', () => {
    expect(alertText({ kind: 'tx_stopped', detail: 'finished|K1ABC' } as never, t)).toBe('tx.alert.stopped.finished:K1ABC');
    expect(alertText({ kind: 'tx_stopped', detail: 'finished|' } as never, t)).toBe('tx.alert.stopped.finished_nocall');
    expect(alertText({ kind: 'tx_stopped', detail: 'single_qso|' } as never, t)).toBe('tx.alert.stopped.single_qso_nocall');
    expect(alertText({ kind: 'tx_stopped', detail: 'watchdog|' } as never, t)).toBe('tx.alert.stopped.watchdog');
  });
});
