import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

vi.mock('../../api/client', () => ({ getSatDoppler: vi.fn() }));
import { getSatDoppler } from '../../api/client';
import { DopplerBackgroundButton } from './DopplerBackgroundButton';
import { SatDopplerLed } from './SatDopplerLed';

describe('DopplerBackgroundButton', () => {
  it('is off with the LED dark, and turns on with a click', () => {
    const onToggle = vi.fn();
    render(<DopplerBackgroundButton on={false} moving={false} onToggle={onToggle} />);
    const btn = screen.getByRole('button');
    expect(btn).toHaveAttribute('aria-pressed', 'false');
    expect(btn.getAttribute('title')).toBeTruthy();
    expect(screen.getByTestId('sat-bg-btn-led').className).toBe('sat-bg-btn-led');
    fireEvent.click(btn);
    expect(onToggle).toHaveBeenCalledWith(true);
    expect(screen.queryByRole('status')).toBeNull();
  });

  it('shows a steady LED when on and a blinking one while Doppler is moving the radio', () => {
    const { rerender } = render(<DopplerBackgroundButton on moving={false} onToggle={vi.fn()} />);
    expect(screen.getByRole('button')).toHaveAttribute('aria-pressed', 'true');
    expect(screen.getByTestId('sat-bg-btn-led').className).toContain('sat-bg-btn-led--on');
    rerender(<DopplerBackgroundButton on moving onToggle={vi.fn()} />);
    expect(screen.getByTestId('sat-bg-btn-led').className).toContain('sat-bg-btn-led--moving');
    expect(screen.getByRole('status')).toBeInTheDocument();
  });

  it('never blinks when the option is off', () => {
    render(<DopplerBackgroundButton on={false} moving onToggle={vi.fn()} />);
    expect(screen.getByTestId('sat-bg-btn-led').className).toBe('sat-bg-btn-led');
  });
});

function showLed() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SatDopplerLed />
    </QueryClientProvider>,
  );
}

describe('SatDopplerLed', () => {
  it('stays hidden when Doppler is not moving the radio in the background', async () => {
    vi.mocked(getSatDoppler).mockResolvedValue({ doppler_on: true, background: true, active: false, name: 'RS-44' });
    showLed();
    await waitFor(() => expect(getSatDoppler).toHaveBeenCalled());
    expect(screen.queryByTestId('sat-bg-led')).toBeNull();
  });

  it('appears with the satellite name and links to the Satellites page', async () => {
    vi.mocked(getSatDoppler).mockResolvedValue({ doppler_on: true, background: true, active: true, name: 'RS-44' });
    showLed();
    const led = await screen.findByTestId('sat-bg-led');
    expect(led).toHaveTextContent('DOPPLER');
    expect(led).toHaveAttribute('href', '#/satelliti');
    expect(led.getAttribute('title')).toContain('RS-44');
  });
});
