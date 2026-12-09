import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RadioDisplayHeader } from './RadioDisplayHeader';
import { useRadioDisplay } from '../../lib/radioDisplay';
import { useStation } from '../../state/station';
import { getCat, postFrequency } from '../../api/client';

vi.mock('../../api/client', async (orig) => ({
  ...(await orig<typeof import('../../api/client')>()),
  getCat: vi.fn(),
  postFrequency: vi.fn(),
}));

const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{children}</QueryClientProvider>;

async function mount(wheel: boolean) {
  useRadioDisplay.setState({ pref: { style: 'fluorescent', hidden: false, layout: 'single', wheel } });
  const view = render(<RadioDisplayHeader />, { wrapper });
  act(() => useStation.setState({ status: { dial_hz: 14_074_000, mode: 'FT8', transmitting: false } } as never));
  await waitFor(() => expect(document.querySelectorAll('[data-tune-root] [data-tune-step="1000"]').length).toBeGreaterThan(0));
  // la risposta del CAT (radio collegata) arriva dopo il primo disegno
  await act(() => new Promise((r) => setTimeout(r, 30)));
  return view;
}

const digit = (step: number) => document.querySelector(`[data-tune-root] [data-tune-step="${step}"]`) as Element;

beforeEach(() => {
  vi.mocked(getCat).mockReset().mockResolvedValue({
    config: { backend: 'hamlib', model: 1029, split: 'rig', read_extras: true },
    status: { state: 'connected', rig: { split: false, extras: { tuner: false } } },
  } as never);
  vi.mocked(postFrequency).mockReset().mockResolvedValue({ dial_hz: 0 });
  useStation.getState().reset();
});
afterEach(() => vi.useRealTimers());

describe('tuning from the frequency display (#173)', () => {
  it('adds up the wheel clicks on a digit and sends one frequency after the pause', async () => {
    await mount(true);
    vi.useFakeTimers();
    fireEvent.wheel(digit(1000), { deltaY: -100 });
    fireEvent.wheel(digit(1000), { deltaY: -100 });
    fireEvent.wheel(digit(100), { deltaY: 100 });
    expect(postFrequency).not.toHaveBeenCalled();
    act(() => vi.advanceTimersByTime(400));
    expect(postFrequency).toHaveBeenCalledTimes(1);
    expect(postFrequency).toHaveBeenCalledWith(14_075_900);
  });

  it('does nothing with the wheel when the option is off', async () => {
    await mount(false);
    vi.useFakeTimers();
    fireEvent.wheel(digit(1000), { deltaY: -100 });
    act(() => vi.advanceTimersByTime(1000));
    expect(postFrequency).not.toHaveBeenCalled();
  });

  it('sends nothing while transmitting', async () => {
    await mount(true);
    act(() => useStation.setState({ status: { dial_hz: 14_074_000, mode: 'FT8', transmitting: true } } as never));
    vi.useFakeTimers();
    fireEvent.wheel(digit(1000), { deltaY: -100 });
    act(() => vi.advanceTimersByTime(1000));
    expect(postFrequency).not.toHaveBeenCalled();
  });

  it('types a frequency after a click on the digits, even with the wheel option off', async () => {
    await mount(false);
    fireEvent.click(digit(1000));
    const input = await screen.findByRole('textbox', { name: 'Frequenza della radio' });
    fireEvent.change(input, { target: { value: '7074' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    await waitFor(() => expect(postFrequency).toHaveBeenCalledWith(7_074_000));
  });

  it('keeps the box open with a clear message for a wrong value, and Esc closes it without sending', async () => {
    await mount(false);
    fireEvent.click(digit(1000));
    const input = await screen.findByRole('textbox', { name: 'Frequenza della radio' });
    fireEvent.change(input, { target: { value: '2000 MHz' } });
    fireEvent.keyDown(input, { key: 'Enter' });
    expect(screen.getByRole('alert').textContent).toContain('da 0,1 a 1500 MHz');
    fireEvent.keyDown(input, { key: 'Escape' });
    expect(screen.queryByRole('textbox', { name: 'Frequenza della radio' })).toBeNull();
    expect(postFrequency).not.toHaveBeenCalled();
  });

  it('does not tune with the radio not connected', async () => {
    vi.mocked(getCat).mockResolvedValue({ config: { backend: 'hamlib', model: 1029 }, status: { state: 'disconnected', rig: null } } as never);
    useRadioDisplay.setState({ pref: { style: 'fluorescent', hidden: false, layout: 'single', wheel: true } });
    render(<RadioDisplayHeader />, { wrapper });
    act(() => useStation.setState({ status: { dial_hz: 14_074_000, mode: 'FT8', transmitting: false } } as never));
    await waitFor(() => expect(getCat).toHaveBeenCalled());
    const d = document.querySelector('[data-tune-root] [data-tune-step="1000"]');
    if (d) {
      fireEvent.click(d);
      fireEvent.wheel(d, { deltaY: -100 });
    }
    await new Promise((r) => setTimeout(r, 400));
    expect(screen.queryByRole('textbox', { name: 'Frequenza della radio' })).toBeNull();
    expect(postFrequency).not.toHaveBeenCalled();
  });
});
