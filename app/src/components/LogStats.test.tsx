import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { LogStatsResponse } from '../api/client';

vi.mock('../api/client', () => ({ getLogStats: vi.fn() }));
import { getLogStats } from '../api/client';
import { LogStats } from './LogStats';

const hours = Array.from({ length: 7 }, () => Array.from({ length: 24 }, () => 0));
hours[0]![8] = 3;
const data: LogStatsResponse = {
  total: 300,
  confirmed: 150,
  calls: 200,
  by_month: [10, 20, 30, 40, 50, 60, 70, 10, 5, 3, 1, 1],
  by_band: [{ key: '40m', qsos: 100 }, { key: '20m', qsos: 200 }],
  by_mode: [{ key: 'FT8', qsos: 250 }, { key: 'CW', qsos: 50 }],
  by_hour: hours,
  confirmed_by: [{ key: 'lotw', qsos: 120 }, { key: 'qsl', qsos: 30 }, { key: 'eqsl', qsos: 0 }, { key: 'qrz', qsos: 10 }],
  farthest: { call: 'VK2ABC', grid: 'QF56', km: 16500, date: '20260101' },
  years: [2026, 2025],
  bands: ['40m', '20m'],
  modes: ['CW', 'FT8'],
  dxcc: { worked: 80, total: 340 },
  waz: { worked: 30, total: 40 },
  was: { worked: 12, total: 50 },
};

function show() {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <LogStats />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.mocked(getLogStats).mockReset().mockResolvedValue(data);
});

describe('LogStats', () => {
  it('shows the cards, the charts, the awards and the hour map from the core aggregates', async () => {
    show();
    await waitFor(() => expect(screen.getByText('VK2ABC · QF56')).toBeInTheDocument());
    expect(screen.getByText('80/340')).toBeInTheDocument();
    expect(screen.getByText('12/50')).toBeInTheDocument();
    expect(screen.getByText('LoTW')).toBeInTheDocument();
    // 7 x 24 caselle, una piena
    const cells = document.querySelectorAll('.lstats-cell');
    expect(cells).toHaveLength(168);
    expect(document.querySelectorAll('.lstats-cell--4')).toHaveLength(1);
    expect(document.querySelectorAll('.lstats-vbar')).toHaveLength(12);
    // bande dalla piu' lunga
    const labels = [...document.querySelectorAll('.lstats-hbar-l')].map((e) => e.textContent);
    expect(labels.slice(0, 2)).toEqual(['40m', '20m']);
  });

  it('asks the core again with the chosen filter', async () => {
    show();
    await screen.findByText('VK2ABC · QF56');
    fireEvent.change(screen.getAllByRole('combobox')[0]!, { target: { value: '2025' } });
    await waitFor(() => expect(getLogStats).toHaveBeenLastCalledWith({ year: '2025' }));
  });

  it('says when no QSO matches', async () => {
    vi.mocked(getLogStats).mockResolvedValue({ ...data, total: 0 });
    show();
    expect(await screen.findByText(/QSO/, { selector: 'p' })).toBeInTheDocument();
  });
});
