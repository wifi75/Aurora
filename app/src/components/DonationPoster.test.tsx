import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { readDonationState, setDonationEnabled } from '../lib/donationPoster';
import { useStation } from '../state/station';
import { DonationPoster, stationIdle } from './DonationPoster';

type Status = NonNullable<ReturnType<typeof useStation.getState>['status']>;
const setStatus = (s: Partial<Status> | null) => useStation.setState({ status: s as Status | null });

describe('locandina delle donazioni (componente)', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers();
  });
  afterEach(() => {
    vi.useRealTimers();
    setStatus(null);
  });

  it('niente trasmissione e niente QSO: solo con Tx spenta; senza stato dal motore si aspetta', () => {
    expect(stationIdle(null)).toBe(false);
    expect(stationIdle({ transmitting: false, tx_enabled: true })).toBe(false);
    expect(stationIdle({ transmitting: true, tx_enabled: false })).toBe(false);
    expect(stationIdle({ transmitting: false, tx_enabled: false })).toBe(true);
  });

  it('durante un QSO aspetta; finito compare, Esc la chiude e conta come «piu tardi»', () => {
    setStatus({ transmitting: false, tx_enabled: true });
    render(<DonationPoster />);
    act(() => void vi.advanceTimersByTime(20_000));
    expect(screen.queryByRole('dialog')).toBeNull();
    act(() => setStatus({ transmitting: false, tx_enabled: false }));
    act(() => void vi.advanceTimersByTime(11_000));
    const dialog = screen.getByRole('dialog');
    expect(dialog.getAttribute('aria-modal')).toBe('true');
    const paypal = screen.getByRole('link');
    expect(paypal.getAttribute('href')).toBe('https://aurora.iu3wjq.com/sostieni/');
    expect(document.activeElement).toBe(paypal);
    expect(readDonationState(localStorage).shown).toBe(1);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(readDonationState(localStorage).donated).toBe(false);
  });

  it('con un altra finestra modale aperta aspetta che si chiuda; fuori dalla Stazione non compare', () => {
    setStatus({ transmitting: false, tx_enabled: false });
    const other = document.createElement('div');
    other.setAttribute('aria-modal', 'true');
    document.body.appendChild(other);
    render(<DonationPoster />);
    act(() => void vi.advanceTimersByTime(30_000));
    expect(screen.queryByRole('dialog')).toBeNull();
    other.remove();
    location.hash = '#/sstv';
    act(() => void vi.advanceTimersByTime(30_000));
    expect(screen.queryByRole('dialog')).toBeNull();
    location.hash = '';
    act(() => void vi.advanceTimersByTime(11_000));
    expect(screen.getByRole('dialog')).toBeTruthy();
  });

  it('«Ho gia donato» la spegne per sempre', () => {
    setStatus({ transmitting: false, tx_enabled: false });
    render(<DonationPoster />);
    act(() => void vi.advanceTimersByTime(11_000));
    const buttons = screen.getAllByRole('button');
    const done = buttons[buttons.length - 1];
    if (!done) throw new Error('pulsante mancante');
    fireEvent.click(done);
    expect(readDonationState(localStorage).donated).toBe(true);
  });
  it("con l'opzione spenta non compare mai e non conta; riaccesa segue le regole di prima", () => {
    setStatus({ transmitting: false, tx_enabled: false });
    setDonationEnabled(false, localStorage);
    const first = render(<DonationPoster />);
    act(() => void vi.advanceTimersByTime(60_000));
    expect(screen.queryByRole('dialog')).toBeNull();
    expect(readDonationState(localStorage).shown).toBe(0);
    first.unmount();
    setDonationEnabled(true, localStorage);
    render(<DonationPoster />);
    act(() => void vi.advanceTimersByTime(11_000));
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(readDonationState(localStorage).shown).toBe(1);
  });
});
