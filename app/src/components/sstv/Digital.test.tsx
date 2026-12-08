import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvSnapshot } from '../../api/client';

vi.mock('../../api/client', () => ({ putSstv: vi.fn(() => Promise.resolve()), sstvTransmitBsr: vi.fn(() => Promise.resolve({})) }));
import { putSstv, sstvTransmitBsr } from '../../api/client';
import { DigitalAdvancedMenu, DigitalModeFields, DigitalRxPanel, FamilySwitch, digitalOf, familyOf } from './Digital';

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
    fireEvent.click(screen.getByRole('radio', { name: 'Digitale (HamDRM)' }));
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

  it('shows sync lamps, signal parameters, level and the segment grid', () => {
    const snap: SstvSnapshot = {
      ...SNAP,
      digital_rx_available: true,
      rx: { ...SNAP.rx, level_db: -23.4, digital: { locked: true, robustness: 'B', bandwidth: 'wide', qam: 'qam64', protection: 'normal', interleave: 'long', fac_ok: true, msc_ok: false, received: 4, total: 0, known: 6, missing: 2, missing_list: [1, 3], quality: 0.5, call: null } },
    };
    const { container } = render(<DigitalRxPanel snap={snap} />);
    expect(screen.getByText(/64-QAM · Protezione: Normale · Interleave: Lungo/)).toBeInTheDocument();
    expect(screen.getByText('TIME/FRAME')).toHaveClass('on');
    expect(screen.getByText('FAC')).toHaveClass('on');
    expect(screen.getByText('MSC')).not.toHaveClass('on');
    expect(screen.getByText('-23 dB')).toBeInTheDocument();
    expect(container.querySelectorAll('.sstv-seg-grid i.ok')).toHaveLength(4);
    expect(container.querySelectorAll('.sstv-seg-grid i.miss')).toHaveLength(2);
  });

  it('draws no grid when not all missing indices are known', () => {
    const snap: SstvSnapshot = { ...SNAP, digital_rx_available: true, rx: { ...SNAP.rx, digital: { locked: true, robustness: 'B', bandwidth: 'wide', received: 4, total: 10, missing: 3, missing_list: [1], quality: 0.5, call: null } } };
    const { container } = render(<DigitalRxPanel snap={snap} />);
    expect(container.querySelector('.sstv-seg-grid')).toBeNull();
  });

  it('saves the advanced options and shows the byte budget', async () => {
    const changed = vi.fn();
    const snap: SstvSnapshot = { ...SNAP, settings: { ...SNAP.settings, family: 'digital' }, digital_capacity_bytes: 12345, digital_max_seconds: 120 };
    render(
      <>
        <DigitalModeFields snap={snap} onChanged={changed} />
        <DigitalAdvancedMenu snap={snap} onChanged={changed} />
      </>,
    );
    expect(screen.getByLabelText('QAM')).toHaveValue('qam16');
    expect(screen.getByLabelText('Reed-Solomon')).toHaveValue('rs2');
    expect(screen.getByText(/in 120 s/)).toBeInTheDocument();
    fireEvent.change(screen.getByLabelText('Interleave'), { target: { value: 'long' } });
    await waitFor(() => expect(changed).toHaveBeenCalled());
    expect(putSstv).toHaveBeenCalledWith(expect.objectContaining({ digital: { robustness: 'B', bandwidth: 'wide', interleave: 'long' } }));
  });
});
