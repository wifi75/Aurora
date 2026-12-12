import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => ({ getLog4om: vi.fn(), getCallsign: vi.fn(async (call: string) => (call === '9M2EZR' ? { dxcc: { country: 'West Malaysia' } } : null)) }));
import { getLog4om } from '../api/client';
import { useStation } from '../state/station';
import { LOG_COLS_KEY, LOG_EXTRA_KEY, Log4omPanel } from './Log4omPanel';

const qso = (call: string, date: string) => ({ date, call, band: '20m', mode: 'FT4', rst_sent: '', rst_rcvd: '', country: 'Russia', grid: '' });

beforeEach(() => {
  localStorage.removeItem(LOG_COLS_KEY);
  localStorage.removeItem(LOG_EXTRA_KEY);
  useStation.getState().reset();
  vi.mocked(getLog4om).mockReset();
});

describe('Log4omPanel', () => {
  it('fa lampeggiare la riga di un QSO nuovo in cima e non quella iniziale', async () => {
    vi.mocked(getLog4om).mockResolvedValue({ total: 2, qsos: [qso('AA1AA', '2026-10-25 14:22:00Z'), qso('BB2BB', '2026-10-25 14:00:00Z')] });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <Log4omPanel />
      </QueryClientProvider>,
    );
    const first = await screen.findByText('AA1AA');
    expect(first.closest('tr')).not.toHaveClass('log4om-row--flash');
    // la riga lampeggia quando Aurora mette a log il QSO (evento «logged»), non quando Log4OM lo scrive
    vi.mocked(getLog4om).mockResolvedValue({ total: 3, qsos: [qso('CC3CC', '2026-10-25 14:24:00Z'), qso('AA1AA', '2026-10-25 14:22:00Z'), qso('BB2BB', '2026-10-25 14:00:00Z')] });
    await act(async () => {
      useStation.setState({ justLogged: [{ call: 'CC3CC', band: '20m', mode: 'FT4', rst_sent: '', rst_rcvd: '', time_ms: (14 * 3600 + 24 * 60) * 1000, freq_hz: 14_080_000, grid: '', at: Date.now() }] });
      await client.invalidateQueries({ queryKey: ['log4om'] });
    });
    const fresh = await screen.findByText('CC3CC');
    expect(fresh.closest('tr')).toHaveClass('log4om-row--flash');
    expect(screen.getByText('AA1AA').closest('tr')).not.toHaveClass('log4om-row--flash');
  });

  it('mostra il paese calcolato dal nominativo quando il log lo ha vuoto (9M2EZR)', async () => {
    vi.mocked(getLog4om).mockResolvedValue({ total: 1, qsos: [{ ...qso('9M2EZR', '2026-12-12 11:04:00Z'), country: '' }] });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <Log4omPanel />
      </QueryClientProvider>,
    );
    const call = await screen.findByText('9M2EZR');
    await waitFor(() => expect(call.closest('tr')?.querySelector('.lg-c--country')).toHaveTextContent('West Malaysia'));
  });

  it('ha le colonne a griglia spostabili: le celle seguono l’ordine salvato dei titoli', async () => {
    localStorage.setItem(LOG_COLS_KEY, JSON.stringify({ order: ['country', 'call', 'date', 'band', 'mode', 'rst'], widths: { call: 9 } }));
    vi.mocked(getLog4om).mockResolvedValue({ total: 1, qsos: [{ ...qso('AA1AA', '2026-10-25 14:22:00Z'), rst_sent: '-10', rst_rcvd: '-12' }] });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={client}>
        <Log4omPanel />
      </QueryClientProvider>,
    );
    const call = await screen.findByText('AA1AA');
    expect(screen.getAllByRole('columnheader').map((th) => th.dataset.col)).toEqual(['country', 'call', 'date', 'band', 'mode', 'rst']);
    const cells = Array.from(call.closest('tr')?.children ?? []);
    expect(cells[0]).toHaveClass('lg-c--country');
    expect(cells[1]).toBe(call);
    expect(cells[5]).toHaveTextContent('-10/-12');
    // la larghezza scelta a mano viene dal <colgroup>; il paese, elastico, prende lo spazio che avanza
    expect(Array.from(container.querySelectorAll('col')).map((c) => c.style.width)).toEqual(['', '9em', '6.6em', '3.8em', '3.8em', '4.8em']);
  });

  it('le colonne Commento, Nome, QTH e Locatore sono nascoste di fabbrica e si accendono dal menu dei titoli (si ricordano)', async () => {
    vi.mocked(getLog4om).mockResolvedValue({ total: 1, qsos: [{ ...qso('AA1AA', '2026-10-25 14:22:00Z'), grid: 'FN42', name: 'Anna', qth: 'Boston', comment: 'tnx for the QSO' }] });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    const { container } = render(
      <QueryClientProvider client={client}>
        <Log4omPanel />
      </QueryClientProvider>,
    );
    await screen.findByText('AA1AA');
    expect(screen.queryByText('tnx for the QSO')).toBeNull();
    expect(screen.queryByText('Commento')).toBeNull();
    fireEvent.contextMenu(container.querySelector('thead th') as HTMLElement);
    fireEvent.click(await screen.findByRole('menuitemcheckbox', { name: /Commento/ }));
    expect(await screen.findByText('tnx for the QSO')).toBeInTheDocument();
    expect(screen.queryByText('Boston')).toBeNull();
    expect(JSON.parse(localStorage.getItem(LOG_EXTRA_KEY) ?? '[]')).toEqual(['comment']);
  });
});
