import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import type { CatConfig } from '../api/client';
import { TransverterGroup } from './TransverterGroup';

const row = { band: '3cm', if_band: '2m', lo_hz: 10_224_000_000, inverted: false };
const config = (use_band: string) => ({ transverter: { enabled: true, bands: [row], use_band } }) as unknown as CatConfig;

describe('Transverter in uso (#197)', () => {
  it('si accende e si spegne per ogni riga', () => {
    const set = vi.fn();
    const { rerender } = render(<TransverterGroup config={config('')} set={set} />);
    const box = screen.getByLabelText('Transverter in uso');
    expect(box).not.toBeChecked();
    fireEvent.click(box);
    expect(set).toHaveBeenLastCalledWith({ transverter: { enabled: true, bands: [row], use_band: '3cm' } });
    rerender(<TransverterGroup config={config('3cm')} set={set} />);
    expect(screen.getByLabelText('Transverter in uso')).toBeChecked();
    fireEvent.click(screen.getByLabelText('Transverter in uso'));
    expect(set).toHaveBeenLastCalledWith({ transverter: { enabled: true, bands: [row], use_band: '' } });
  });

  it('togliendo la riga la scelta si toglie', () => {
    const set = vi.fn();
    render(<TransverterGroup config={config('3cm')} set={set} />);
    fireEvent.click(screen.getByRole('button', { name: 'Togli' }));
    expect(set).toHaveBeenLastCalledWith({ transverter: { enabled: true, bands: [], use_band: '' } });
  });
});
