import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { RadioExtras } from './RadioExtras';
import { useStation } from '../../state/station';
import { getCat, postSplitOff, postSplitOn } from '../../api/client';

vi.mock('../../api/client', async (orig) => ({
  ...(await orig<typeof import('../../api/client')>()),
  getCat: vi.fn(),
  postSplitOn: vi.fn(),
  postSplitOff: vi.fn(),
}));

const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{children}</QueryClientProvider>;

function catWith(split: 'none' | 'rig' | 'emulate', rigSplit: boolean | null) {
  return { config: { backend: 'hamlib', model: 1029, split, read_extras: true }, status: { state: 'connected', rig: { split: rigSplit, extras: {} } } };
}

async function splitButton() {
  return waitFor(() => screen.getByRole('button', { name: /^SPLIT/ }));
}

beforeEach(() => {
  vi.mocked(getCat).mockReset();
  vi.mocked(postSplitOn).mockReset().mockResolvedValue(undefined);
  vi.mocked(postSplitOff).mockReset().mockResolvedValue(undefined);
  useStation.getState().reset();
});

describe('SPLIT under TUNE', () => {
  it('is shown off with split enabled in the settings and a click turns it on', async () => {
    vi.mocked(getCat).mockResolvedValue(catWith('rig', false) as never);
    render(<RadioExtras />, { wrapper });
    const btn = await splitButton();
    expect(btn.getAttribute('aria-pressed')).toBe('false');
    expect(btn.className).not.toContain('rx-chip--split');
    fireEvent.click(btn);
    await waitFor(() => expect(postSplitOn).toHaveBeenCalledTimes(1));
    expect(postSplitOff).not.toHaveBeenCalled();
  });

  it('is shown on (yellow) when the radio is in split and a click turns it off', async () => {
    vi.mocked(getCat).mockResolvedValue(catWith('rig', true) as never);
    render(<RadioExtras />, { wrapper });
    const btn = await splitButton();
    await waitFor(() => expect(btn.getAttribute('aria-pressed')).toBe('true'));
    expect(btn.className).toContain('rx-chip--split');
    fireEvent.click(btn);
    await waitFor(() => expect(postSplitOff).toHaveBeenCalledTimes(1));
    expect(postSplitOn).not.toHaveBeenCalled();
  });

  it('is not shown with split «None» and the radio in simplex', async () => {
    vi.mocked(getCat).mockResolvedValue(catWith('none', false) as never);
    render(<RadioExtras />, { wrapper });
    await waitFor(() => expect(getCat).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByRole('button', { name: /^SPLIT/ })).toBeNull();
  });

  it('is disabled while transmitting', async () => {
    vi.mocked(getCat).mockResolvedValue(catWith('rig', false) as never);
    act(() => useStation.setState({ status: { transmitting: true } as never }));
    render(<RadioExtras />, { wrapper });
    const btn = await splitButton();
    expect((btn as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(btn);
    expect(postSplitOn).not.toHaveBeenCalled();
  });

  it('with emulated split explains instead of sending a command', async () => {
    vi.mocked(getCat).mockResolvedValue(catWith('emulate', false) as never);
    render(<RadioExtras />, { wrapper });
    const btn = await splitButton();
    fireEvent.click(btn);
    await new Promise((r) => setTimeout(r, 20));
    expect(postSplitOn).not.toHaveBeenCalled();
  });
});
