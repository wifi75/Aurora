import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render as rtlRender, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const engine = vi.hoisted(() => ({
  values: { newDXCCUnconfirmed: 'false', newGridUnconfirmed: 'false' } as Record<string, string>,
}));
const doc = () => ({ values: { ...engine.values }, items: { newDXCCUnconfirmed: { state: 'live' }, newGridUnconfirmed: { state: 'live' } } });
const putEngineSettings = vi.hoisted(() => vi.fn());
vi.mock('../api/client', () => ({
  putBandFilters: vi.fn(async () => undefined),
  getEngineSettings: vi.fn(async () => doc()),
  putEngineSettings,
}));

import { ActivityTagPills } from './ActivityTagPills';
import { defaultFilters, useFilters } from '../lib/filters';
import { usePresets } from '../lib/filterPresets';

const render = (ui: ReactElement) => rtlRender(<QueryClientProvider client={new QueryClient()}>{ui}</QueryClientProvider>);

describe('ActivityTagPills', () => {
  beforeEach(() => {
    useFilters.setState({ filters: defaultFilters() });
    usePresets.setState({ slots: [null, null] });
    engine.values = { newDXCCUnconfirmed: 'false', newGridUnconfirmed: 'false' };
    putEngineSettings.mockReset();
    putEngineSettings.mockImplementation(async (changes: Record<string, string>) => {
      Object.assign(engine.values, changes);
      return doc();
    });
  });

  it('switches «country not confirmed = new DXCC» in the engine settings (off by default)', async () => {
    render(<ActivityTagPills />);
    const pill = await screen.findByRole('button', { name: /new DXCC|DXCC nuovo/ });
    await waitFor(() => expect(pill).not.toBeDisabled());
    expect(pill).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(pill);
    await waitFor(() => expect(putEngineSettings).toHaveBeenCalledWith({ newDXCCUnconfirmed: 'true' }));
    await waitFor(() => expect(pill).toHaveAttribute('aria-pressed', 'true'));
  });

  it('a preset remembers both choices and puts them back in the engine', async () => {
    engine.values = { newDXCCUnconfirmed: 'true', newGridUnconfirmed: 'false' };
    render(<ActivityTagPills />);
    await waitFor(() => expect(document.querySelector('[data-setting="newDXCCUnconfirmed"]')).toHaveAttribute('aria-pressed', 'true'));
    usePresets.getState().save(0, { unconfirmedDxcc: true, unconfirmedGrid: false });
    fireEvent.click(document.querySelector('[data-setting="newDXCCUnconfirmed"]')!);
    await waitFor(() => expect(engine.values.newDXCCUnconfirmed).toBe('false'));
    putEngineSettings.mockClear();
    fireEvent.click(screen.getAllByRole('button', { name: /1$/ })[0]!);
    await waitFor(() => expect(putEngineSettings).toHaveBeenCalledWith({ newDXCCUnconfirmed: 'true', newGridUnconfirmed: 'false' }));
  });

  it('hides a continent from the Filter popup', () => {
    render(<ActivityTagPills />);
    const eu = screen.getByRole('button', { name: 'EU' });
    expect(eu).toHaveAttribute('aria-pressed', 'false');
    fireEvent.click(eu);
    expect(useFilters.getState().filters.hideContinents).toEqual(['EU']);
    expect(screen.getByRole('button', { name: 'EU' })).toHaveAttribute('aria-pressed', 'true');
  });

  it('hides countries and callsigns typed in the Filter popup', () => {
    render(<ActivityTagPills />);
    const [countries, calls] = screen.getAllByRole('textbox');
    fireEvent.change(countries!, { target: { value: 'Japan, Brazil' } });
    fireEvent.blur(countries!);
    fireEvent.change(calls!, { target: { value: 'ja*, iu3abc' } });
    fireEvent.blur(calls!);
    const f = useFilters.getState().filters;
    expect(f.hideCountries).toEqual(['Japan', 'Brazil']);
    expect(f.hideCalls).toEqual(['JA*', 'IU3ABC']);
  });
});
