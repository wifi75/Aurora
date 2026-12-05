import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { RadioDisplayHeader } from './RadioDisplayHeader';
import { RADIO_DISPLAY_STYLES, useRadioDisplay } from '../../lib/radioDisplay';
import { useStation } from '../../state/station';
import { getCat } from '../../api/client';

vi.mock('../../api/client', async (orig) => ({
  ...(await orig<typeof import('../../api/client')>()),
  getCat: vi.fn(),
}));

const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{children}</QueryClientProvider>;

beforeEach(() => {
  vi.mocked(getCat).mockReset().mockResolvedValue({
    config: { backend: 'hamlib', model: 1029, split: 'rig', read_extras: true },
    status: { state: 'connected', rig: { split: false, extras: { tuner: false } } },
  } as never);
  useStation.getState().reset();
});

// il tasto SPLIT deve esserci in ogni disposizione e stile del display (nella 1.1.0 mancava nella disposizione unica)
describe('SPLIT button in every display layout and style', () => {
  for (const layout of ['single', 'pair'] as const) {
    for (const style of RADIO_DISPLAY_STYLES) {
      it(`is shown with layout ${layout}, style ${String(style)}`, async () => {
        useRadioDisplay.setState({ pref: { style, hidden: false, layout } } as never);
        render(<RadioDisplayHeader />, { wrapper });
        await waitFor(() => expect(screen.getAllByRole('button', { name: /^SPLIT/ }).length).toBeGreaterThan(0));
      });
    }
  }
});
