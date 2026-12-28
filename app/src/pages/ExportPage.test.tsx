import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor, within } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { LogQso, LogQsos } from '../api/client';

vi.mock('../api/client', async () => {
  const real = await vi.importActual<typeof import('../api/client')>('../api/client');
  return { ...real, getLogQsos: vi.fn(), saveLogAdif: vi.fn(), editLogQso: vi.fn(), deleteLogQso: vi.fn(), deleteLogQsos: vi.fn() };
});
vi.mock('../lib/toast', () => ({ toast: vi.fn() }));
import { compactIds, deleteLogQso, deleteLogQsos, editLogQso, getLogQsos, saveLogAdif } from '../api/client';
import { toast } from '../lib/toast';
import { ExportPage, filterQsos } from './ExportPage';

function q(id: number, call: string, date: string, band = '20m', mode = 'FT8'): LogQso {
  return { id, date, time: '12:34:56', call, band, mode, freq_hz: 14_074_000, rst_sent: '-08', rst_rcvd: '-12', grid: 'JN45', country: 'Italy' };
}

const LOG: LogQsos = { total: 3, save_dialog: true, qsos: [q(3, 'K1ABC', '2026-10-27', '40m'), q(2, 'DL2XYZ', '2026-10-26', '20m', 'FT4'), q(1, 'JA1AAA', '2026-10-25')] };

function show() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <ExportPage />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.mocked(getLogQsos).mockReset();
  vi.mocked(saveLogAdif).mockReset();
  vi.mocked(toast).mockReset();
  vi.mocked(editLogQso).mockReset();
  vi.mocked(deleteLogQso).mockReset();
});

describe('filterQsos', () => {
  it('keeps the QSOs matching callsign, dates, band and mode', () => {
    const all = LOG.qsos;
    expect(filterQsos(all, { call: 'k1', from: '', to: '', band: '', mode: '' }).map((x) => x.id)).toEqual([3]);
    expect(filterQsos(all, { call: '', from: '2026-10-26', to: '2026-10-26', band: '', mode: '' }).map((x) => x.id)).toEqual([2]);
    expect(filterQsos(all, { call: '', from: '', to: '', band: '20m', mode: 'FT8' }).map((x) => x.id)).toEqual([1]);
  });
});

describe('compactIds', () => {
  it('writes runs as ranges', () => {
    expect(compactIds([10, 1, 2, 3, 7, 9])).toBe('1-3,7,9-10');
    expect(compactIds([])).toBe('');
  });
});

describe('ExportPage', () => {
  it('says when the log is empty', async () => {
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: true });
    show();
    expect(await screen.findByText(/non ha ancora QSO/)).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Salva ADIF…' })).not.toBeInTheDocument();
  });

  it('starts with nothing selected, so deleting by mistake is not possible', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    show();
    expect(await screen.findByText('0 selezionati su 3 mostrati (3 nel log)')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: /Elimina selezionati/ })).toBeDisabled();
    expect(screen.getByRole('button', { name: 'Salva ADIF…' })).toBeDisabled();
  });

  it('saves all of the log with the Windows window after choosing everything', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    vi.mocked(saveLogAdif).mockResolvedValue({ ok: true, cancelled: false, path: 'C:\\log\\aurora.adi', count: 3 });
    show();
    await screen.findByText('K1ABC');
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    expect(await screen.findByText('3 selezionati su 3 mostrati (3 nel log)')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Salva ADIF…' }));
    expect(vi.mocked(saveLogAdif)).toHaveBeenCalledWith({ all: true }, 'adif', false);
    await waitFor(() => expect(vi.mocked(toast)).toHaveBeenCalledWith('Salvati 3 QSO in C:\\log\\aurora.adi', 'ok'));
  });

  it('writes PSK31/PSK63 in the MODE field only when the box for EasyLog is ticked (off by default)', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    vi.mocked(saveLogAdif).mockResolvedValue({ ok: true, cancelled: false, path: 'C:\\log\\aurora.adi', count: 3 });
    show();
    await screen.findByText('K1ABC');
    const box = screen.getByRole('checkbox', { name: /PSK31\/PSK63 nel campo MODE/ });
    expect(box).not.toBeChecked();
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    await userEvent.click(box);
    await userEvent.click(screen.getByRole('button', { name: 'Salva ADIF…' }));
    expect(vi.mocked(saveLogAdif)).toHaveBeenCalledWith({ all: true }, 'adif', true);
  });

  it('saves only the chosen QSOs and tells when the save is cancelled', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    vi.mocked(saveLogAdif).mockResolvedValue({ ok: true, cancelled: true });
    show();
    await screen.findByText('K1ABC');
    expect(screen.getByRole('button', { name: 'Salva ADIF…' })).toBeDisabled();
    await userEvent.click(screen.getByLabelText('Seleziona il QSO con DL2XYZ'));
    await userEvent.click(screen.getByText('JA1AAA'));
    expect(screen.getByText('2 selezionati su 3 mostrati (3 nel log)')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Salva ADIF…' }));
    expect(vi.mocked(saveLogAdif).mock.calls[0]?.[0]).toEqual({ ids: expect.arrayContaining([1, 2]) as number[] });
    await waitFor(() => expect(vi.mocked(toast)).toHaveBeenCalledWith('Salvataggio annullato.', 'info'));
  });

  it('filters by callsign and selects only what is shown', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    show();
    await screen.findByText('K1ABC');
    await userEvent.click(screen.getByRole('button', { name: 'Nessuno' }));
    await userEvent.type(screen.getByRole('searchbox', { name: 'Nominativo' }), 'dl2');
    expect(screen.queryByText('K1ABC')).not.toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    expect(screen.getByText('1 selezionati su 1 mostrati (3 nel log)')).toBeInTheDocument();
  });

  it('offers the download from a phone, with the chosen ids', async () => {
    vi.mocked(getLogQsos).mockResolvedValue({ ...LOG, save_dialog: false });
    show();
    await screen.findByText('K1ABC');
    await userEvent.click(screen.getByLabelText('Seleziona il QSO con K1ABC'));
    const link = screen.getByRole('link', { name: 'Scarica ADIF' });
    expect(link.getAttribute('href')).toBe('/api/v1/log/export.adi?ids=3');
    expect(link.getAttribute('download')).toMatch(/^aurora_log_\d{8}\.adi$/);
  });

  it('opens the correction window with a double click or with «Modifica» and shows the corrected row', async () => {
    vi.mocked(getLogQsos).mockResolvedValueOnce(LOG).mockResolvedValue({ ...LOG, qsos: [q(3, 'K1ABD', '2026-10-27', '40m'), ...LOG.qsos.slice(1)] });
    vi.mocked(editLogQso).mockResolvedValue(q(3, 'K1ABD', '2026-10-27', '40m'));
    show();
    await userEvent.dblClick(await screen.findByText('DL2XYZ'));
    const first = screen.getByRole('dialog', { name: 'Correggi o cancella il QSO' });
    expect(within(first).getByLabelText('Nominativo')).toHaveValue('DL2XYZ');
    await userEvent.click(within(first).getByRole('button', { name: 'Annulla' }));
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    // il doppio clic non cambia la selezione (due clic: messa e tolta)
    expect(screen.getByText('0 selezionati su 3 mostrati (3 nel log)')).toBeInTheDocument();

    await userEvent.click(screen.getByRole('button', { name: 'Modifica il QSO con K1ABC' }));
    const dialog = screen.getByRole('dialog');
    const call = within(dialog).getByLabelText('Nominativo');
    await userEvent.clear(call);
    await userEvent.type(call, 'K1ABD');
    await userEvent.click(within(dialog).getByRole('button', { name: 'Salva' }));
    expect(vi.mocked(editLogQso)).toHaveBeenCalledWith(3, { call: 'K1ABD' });
    // la finestra si chiude e la riga si rilegge dal log
    expect(await screen.findByText('K1ABD')).toBeInTheDocument();
    expect(screen.queryByText('K1ABC')).not.toBeInTheDocument();
    expect(screen.queryByRole('dialog')).not.toBeInTheDocument();
    expect(screen.getByText('0 selezionati su 3 mostrati (3 nel log)')).toBeInTheDocument();
  });

  it('deletes a QSO from the window after the confirmation and forgets it in the selection', async () => {
    vi.mocked(getLogQsos).mockResolvedValueOnce(LOG).mockResolvedValue({ ...LOG, total: 2, qsos: LOG.qsos.slice(1) });
    vi.mocked(deleteLogQso).mockResolvedValue();
    show();
    await screen.findByText('K1ABC');
    await userEvent.click(screen.getByRole('button', { name: 'Modifica il QSO con K1ABC' }));
    await userEvent.click(within(screen.getByRole('dialog')).getByRole('button', { name: 'Elimina' }));
    await userEvent.click(within(await screen.findByRole('alertdialog')).getByRole('button', { name: 'OK' }));
    await waitFor(() => expect(vi.mocked(deleteLogQso)).toHaveBeenCalledWith(3));
    expect(await screen.findByText('0 selezionati su 2 mostrati (2 nel log)')).toBeInTheDocument();
    expect(screen.queryByText('K1ABC')).not.toBeInTheDocument();
  });
});

describe('ExportPage, QSO che arrivano e QSO cancellati', () => {
  it('a new QSO arriving while everything is selected comes up selected, not dimmed', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <ExportPage />
      </QueryClientProvider>,
    );
    expect(await screen.findByText('K1ABC')).toBeInTheDocument();
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    vi.mocked(getLogQsos).mockResolvedValue({ ...LOG, total: 4, qsos: [q(4, 'IU3ABC', '2026-11-22'), ...LOG.qsos] });
    await client.invalidateQueries({ queryKey: ['log-qsos'] });
    const row = (await screen.findByText('IU3ABC')).closest('tr');
    await waitFor(() => expect(row).toHaveClass('export-row--on'));
    expect(screen.getByText('K1ABC').closest('tr')).toHaveClass('export-row--on');
  });

  it('a QSO the user had deselected stays deselected when a new one arrives', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <ExportPage />
      </QueryClientProvider>,
    );
    const first = (await screen.findByText('K1ABC')).closest('tr') as HTMLElement;
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    await userEvent.click(first);
    expect(first).not.toHaveClass('export-row--on');
    vi.mocked(getLogQsos).mockResolvedValue({ ...LOG, total: 4, qsos: [q(4, 'IU3ABC', '2026-11-22'), ...LOG.qsos] });
    await client.invalidateQueries({ queryKey: ['log-qsos'] });
    await screen.findByText('IU3ABC');
    expect(screen.getByText('K1ABC').closest('tr')).not.toHaveClass('export-row--on');
    expect(screen.getByText('IU3ABC').closest('tr')).not.toHaveClass('export-row--on');
  });
});

describe('ExportPage, dopo una cancellazione', () => {
  it('after a deletion nothing is selected, not even the QSOs left', async () => {
    vi.mocked(getLogQsos).mockResolvedValue(LOG);
    vi.mocked(deleteLogQsos).mockResolvedValue({ deleted: 2 });
    const client = new QueryClient({ defaultOptions: { queries: { retry: false } } });
    render(
      <QueryClientProvider client={client}>
        <ExportPage />
      </QueryClientProvider>,
    );
    await screen.findByText('K1ABC');
    await userEvent.click(screen.getByRole('button', { name: 'Seleziona tutti' }));
    // si tolgono dalla scelta K1ABC: restano scelti due, che si cancellano
    await userEvent.click((screen.getByText('K1ABC').closest('tr')) as HTMLElement);
    vi.mocked(getLogQsos).mockResolvedValue({ ...LOG, total: 1, qsos: LOG.qsos.slice(0, 1) });
    await userEvent.click(screen.getByRole('button', { name: /Elimina selezionati/ }));
    await userEvent.click(await screen.findByRole('button', { name: /^OK$/ }));
    await waitFor(() => expect(deleteLogQsos).toHaveBeenCalled());
    await waitFor(() => expect(screen.queryByText('DL2XYZ')).not.toBeInTheDocument());
    await waitFor(() => expect(screen.getByText('K1ABC').closest('tr')).not.toHaveClass('export-row--on'));
  });
});

describe('ExportPage confirmation columns (#164)', () => {
  it('shows one column per service status, Y green and N red, no dates', async () => {
    localStorage.removeItem('aurora-log-qsl-columns');
    const row: LogQso = { ...q(5, 'IU3ABC', '2026-11-20'), services: [{ service: 'lotw', sent: 'Y', rcvd: 'N', sent_date: '20261201', rcvd_date: '', sent_via: '', rcvd_via: '' }] };
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, save_dialog: true, qsos: [row] });
    show();
    const head = await screen.findByRole('columnheader', { name: 'LoTW RX' });
    expect(head).toBeInTheDocument();
    expect(screen.getByRole('columnheader', { name: 'QSL TX' })).toBeInTheDocument();
    expect(screen.queryByRole('columnheader', { name: 'eQSL TX' })).toBeNull();
    expect(screen.getByText('N')).toHaveClass('qsl-flag--no');
    expect(screen.getByText('Y')).toHaveClass('qsl-flag--yes');
    expect(screen.queryByText('2026-12-01')).toBeNull();
  });
});
