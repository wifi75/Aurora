import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { LogQso, QslSearchFilter } from '../api/client';

vi.mock('../api/client', async () => {
  const real = await vi.importActual<typeof import('../api/client')>('../api/client');
  return { ...real, searchQsl: vi.fn(), markQsl: vi.fn(), getLotwDownload: vi.fn(() => new Promise(() => {})) };
});
vi.mock('../lib/toast', () => ({ toast: vi.fn() }));
vi.mock('../components/ConfirmHost', () => ({ askConfirm: vi.fn(async () => true) }));
import { markQsl, searchQsl } from '../api/client';
import { askConfirm } from '../components/ConfirmHost';
import { flagsFor, QslManagerPage } from './QslManagerPage';

function q(id: number, call: string, date: string, qslSent = ''): LogQso {
  return {
    id,
    date,
    time: '12:34:56',
    call,
    band: '20m',
    mode: 'FT8',
    freq_hz: 14_074_000,
    rst_sent: '-08',
    rst_rcvd: '-12',
    grid: 'IO91',
    country: 'England',
    services: [{ service: 'qsl', sent: qslSent as '', rcvd: '', sent_date: qslSent ? '20261201' : '', rcvd_date: '', sent_via: qslSent ? 'B' : '', rcvd_via: '' }],
  };
}

const ROWS = [q(3, 'IU3ABC', '2026-11-20', 'Y'), q(2, 'IU3ABC/P', '2026-11-10'), q(1, 'DL1ABC', '2026-11-01')];

function show() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <QslManagerPage />
    </QueryClientProvider>,
  );
}

const today = new Date().toISOString().slice(0, 10).replace(/-/g, '');

beforeEach(() => {
  localStorage.clear();
  localStorage.setItem('aurora.qsl.service', 'qsl'); // le prove sulla carta partono da li'
  vi.mocked(searchQsl).mockReset();
  vi.mocked(markQsl).mockReset();
  vi.mocked(askConfirm).mockClear();
  // 5 trovati, solo 3 mostrati: «Seleziona tutti i trovati» prende anche quelli non mostrati
  vi.mocked(searchQsl).mockImplementation(async (f: QslSearchFilter) => (f.call ? { total: 2, ids: [3, 2], qsos: ROWS.slice(0, 2) } : { total: 5, ids: [3, 2, 1, 9, 8], qsos: ROWS }));
  vi.mocked(markQsl).mockResolvedValue(5);
});

describe('flagsFor', () => {
  it('offers «queued» only for the sent side', () => {
    expect(flagsFor('sent')).toContain('Q');
    expect(flagsFor('rcvd')).not.toContain('Q');
  });
});

describe('QslManagerPage', () => {
  it('opens on LoTW at the first start, then on the last service used', async () => {
    localStorage.clear();
    const first = show();
    expect(screen.getByTestId('qslm-service')).toHaveValue('lotw');
    await waitFor(() => expect(searchQsl).toHaveBeenCalledWith(expect.objectContaining({ service: 'lotw' })));
    await userEvent.selectOptions(screen.getByTestId('qslm-service'), 'eqsl');
    expect(localStorage.getItem('aurora.qsl.service')).toBe('eqsl');
    first.unmount();
    show();
    expect(screen.getByTestId('qslm-service')).toHaveValue('eqsl');
  });

  it('ignores an unknown saved service and opens on LoTW', () => {
    localStorage.setItem('aurora.qsl.service', 'pippo');
    show();
    expect(screen.getByTestId('qslm-service')).toHaveValue('lotw');
  });

  it('lists the QSOs of the chosen service and marks every found QSO in one go', async () => {
    show();
    const table = await screen.findByRole('table', { name: 'QSO trovati' });
    expect(within(table).getAllByRole('row')).toHaveLength(4);
    expect(within(table).getByText('Bureau')).toBeInTheDocument();
    expect(screen.getByTestId('qslm-count')).toHaveTextContent('0 scelti su 5 trovati');
    await userEvent.click(screen.getByTestId('qslm-all'));
    expect(screen.getByTestId('qslm-count')).toHaveTextContent('5 scelti su 5 trovati');
    await userEvent.click(screen.getByTestId('qslm-mark-Y'));
    await waitFor(() => expect(markQsl).toHaveBeenCalledTimes(1));
    expect(askConfirm).toHaveBeenCalled();
    expect(markQsl).toHaveBeenCalledWith({ service: 'qsl', side: 'sent', flag: 'Y', date: today, via: '', ids: [3, 2, 1, 9, 8] });
  });

  it('sends the filters to the search and hides the receipt for send-only services', async () => {
    show();
    await screen.findByRole('table', { name: 'QSO trovati' });
    await userEvent.selectOptions(screen.getByTestId('qslm-service'), 'clublog');
    await waitFor(() => expect(searchQsl).toHaveBeenLastCalledWith(expect.objectContaining({ service: 'clublog', rcvd: '' })));
    expect(within(screen.getByTestId('qslm-side')).queryByRole('option', { name: 'Ricevuta' })).toBeNull();
    await userEvent.type(screen.getByRole('searchbox', { name: 'Nominativo (anche in parte)' }), 'iu3');
    await waitFor(() => expect(searchQsl).toHaveBeenLastCalledWith(expect.objectContaining({ service: 'clublog', call: 'iu3' })));
  });

  it('marks a single QSO received with date, without «queued» on the receipt', async () => {
    show();
    const table = await screen.findByRole('table', { name: 'QSO trovati' });
    await userEvent.click(within(table).getByText('DL1ABC'));
    await userEvent.selectOptions(screen.getByTestId('qslm-side'), 'rcvd');
    expect(screen.queryByTestId('qslm-mark-Q')).toBeNull();
    await userEvent.click(screen.getByTestId('qslm-mark-N'));
    await waitFor(() => expect(markQsl).toHaveBeenCalledWith(expect.objectContaining({ side: 'rcvd', flag: 'N', ids: [1] })));
  });

  it('records a QSL card by callsign', async () => {
    show();
    await userEvent.click(await screen.findByRole('tab', { name: 'Registra cartoline' }));
    await userEvent.type(screen.getByTestId('qslm-card-call'), 'iu3');
    const table = await screen.findByRole('table', { name: 'QSO del nominativo' });
    await userEvent.click(within(table).getByRole('checkbox', { name: /IU3ABC 2026-11-20/ }));
    await userEvent.click(screen.getByTestId('qslm-card-save'));
    await waitFor(() => expect(markQsl).toHaveBeenCalledWith({ service: 'qsl', side: 'rcvd', flag: 'Y', date: today, via: 'B', ids: [3] }));
  });

  it('moves between tabs with the arrow keys', async () => {
    show();
    const first = await screen.findByRole('tab', { name: 'Cerca e segna' });
    first.focus();
    await userEvent.keyboard('{ArrowRight}');
    expect(screen.getByRole('tab', { name: 'Registra cartoline' })).toHaveAttribute('aria-selected', 'true');
    await userEvent.keyboard('{ArrowLeft}{ArrowLeft}');
    expect(screen.getByRole('tab', { name: 'Scarica da LoTW' })).toHaveAttribute('aria-selected', 'true');
  });
});
