import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvSnapshot } from '../../api/client';

vi.mock('../../api/client', () => ({ putSstv: vi.fn(() => Promise.resolve()), sstvTransmitBsr: vi.fn(() => Promise.resolve({})) }));
import { putSstv, sstvTransmitBsr } from '../../api/client';
import { DigitalRxPanel, FamilySwitch, digitalOf, familyOf } from './Digital';

const SNAP: SstvSnapshot = {
  rx: { listening: true, receiving: false, mode: null, width: 320, height: 256, rows: 0, sync: 0, offset_hz: 0, level_db: -40, last_image: null },
  tx: { state: 'idle', mode: null, progress: 0, elapsed_s: 0, total_s: 0, message: null },
  settings: { default_mode: 'M1', auto_save: true, save_tx: false, auto_receive: false, lock_mode: null, folder: '', tx_folder: '', rx_offset_hz: 0, tx_offset_hz: 0, slant_ppm: 0 },
  folder: '',
  can_transmit: true,
  modes: [],
};

beforeEach(() => vi.mocked(putSstv).mockClear());

describe('SSTV digitale', () => {
  it('an old engine without the field is analog, with B and wide as defaults', () => {
    expect(familyOf(SNAP)).toBe('analog');
    expect(digitalOf(SNAP)).toEqual({ robustness: 'B', bandwidth: 'wide' });
  });

  it('switches the family by hand and keeps the other settings', async () => {
    const changed = vi.fn();
    render(<FamilySwitch snap={SNAP} onChanged={changed} />);
    expect(screen.getByRole('radio', { name: 'Analogico' })).toHaveAttribute('aria-checked', 'true');
    fireEvent.click(screen.getByRole('radio', { name: 'Digitale' }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(putSstv).toHaveBeenCalledWith(expect.objectContaining({ family: 'digital', default_mode: 'M1', digital: { robustness: 'B', bandwidth: 'wide' } }));
    // la famiglia gia' scelta non si risalva
    fireEvent.click(screen.getByRole('radio', { name: 'Analogico' }));
    expect(putSstv).toHaveBeenCalledTimes(1);
  });

  it('says plainly that the digital receiver is not ready yet', () => {
    render(<DigitalRxPanel snap={{ ...SNAP, digital_rx_available: false }} />);
    expect(screen.getByRole('status')).toHaveTextContent('ricevitore digitale non è ancora pronto');
  });

  it('shows lock, progress and quality while receiving', () => {
    const snap: SstvSnapshot = { ...SNAP, digital_rx_available: true, rx: { ...SNAP.rx, digital: { locked: true, robustness: 'E', bandwidth: 'narrow', received: 12, total: 40, quality: 0.83, call: 'IU3ABC' } } };
    render(<DigitalRxPanel snap={snap} />);
    expect(screen.getByText(/Agganciato: modo E, Stretta/)).toBeInTheDocument();
    expect(screen.getByText(/Da IU3ABC/)).toBeInTheDocument();
    expect(screen.getByRole('progressbar')).toHaveAttribute('aria-valuenow', '30');
    expect(screen.getByText('Segmenti 12 su 40')).toBeInTheDocument();
    expect(screen.getByText('83%')).toBeInTheDocument();
  });

  it('shows the missing segments of an incomplete file and sends the BSR', async () => {
    const changed = vi.fn();
    const snap: SstvSnapshot = { ...SNAP, digital_rx_available: true, digital_tx_available: true, rx: { ...SNAP.rx, digital: { locked: false, robustness: null, bandwidth: null, received: 30, total: 40, quality: 0.5, call: null, missing: 10, missing_list: [3, 4, 5], bsr_ready: true } } };
    render(<DigitalRxPanel snap={snap} onChanged={changed} />);
    expect(screen.getByText('File incompleto: mancano 10 segmenti su 40')).toHaveAttribute('title', '3, 4, 5');
    fireEvent.click(screen.getByRole('button', { name: 'Invia BSR' }));
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(sstvTransmitBsr).toHaveBeenCalledTimes(1);
  });

  it('offers no BSR while sending or without a transmitter', () => {
    const snap: SstvSnapshot = { ...SNAP, digital_rx_available: true, digital_tx_available: true, tx: { ...SNAP.tx, state: 'sending' }, rx: { ...SNAP.rx, digital: { locked: false, robustness: null, bandwidth: null, received: 1, total: 2, quality: 0, call: null, missing: 1, bsr_ready: true } } };
    render(<DigitalRxPanel snap={snap} />);
    expect(screen.getByRole('button', { name: 'Invia BSR' })).toBeDisabled();
  });

  it('waits for a signal when nothing is locked', () => {
    render(<DigitalRxPanel snap={{ ...SNAP, digital_rx_available: true, rx: { ...SNAP.rx, digital: null } }} />);
    expect(screen.getByText('In attesa di un segnale HamDRM…')).toBeInTheDocument();
  });
});
