import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { render, screen, waitFor } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => {
  class ApiError extends Error {
    constructor(
      readonly status: number,
      readonly code: string,
    ) {
      super(`${status} ${code}`);
    }
  }
  return {
    ApiError,
    importLog: vi.fn(),
    importLogChosen: vi.fn(),
    logImportCapabilities: vi.fn(),
    newLogInfo: vi.fn(),
    startNewLog: vi.fn(),
  };
});
import { ApiError, importLog, importLogChosen, logImportCapabilities, newLogInfo, startNewLog } from '../api/client';
import { LogTransfer, NewLogBox, rejectedCsv } from './LogTransfer';

function show() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <LogTransfer />
      <NewLogBox />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  vi.mocked(importLog).mockReset();
  vi.mocked(importLogChosen).mockReset();
  vi.mocked(logImportCapabilities).mockReset().mockResolvedValue({ dialog: false });
  vi.mocked(startNewLog).mockReset();
  vi.mocked(newLogInfo).mockReset().mockResolvedValue({ qsos: 1234, file: 'C:\Aurora\logbook.db', folder: 'C:\Aurora' });
});

describe('LogTransfer', () => {
  it('sends the export to the export page', () => {
    show();
    expect(screen.getByRole('link', { name: 'Esporta ADIF' })).toHaveAttribute('href', '#/esporta');
  });

  it('imports the chosen file and tells what happened', async () => {
    vi.mocked(importLog).mockResolvedValue({ read: 10, added: 7, duplicates: 2, skipped: 1 });
    show();
    const file = new File(['<eor>'], 'wsjtx_log.adi', { type: 'text/plain' });
    await userEvent.upload(screen.getByLabelText('Importa un file ADIF'), file);
    expect(await screen.findByText(/Importati 7 QSO. Già presenti: 2. Scartati: 1. Record letti: 10./)).toBeInTheDocument();
    expect(vi.mocked(importLog)).toHaveBeenCalledWith(file);
  });

  it('with the box ticked asks to update the confirmations and says how many changed (#213)', async () => {
    vi.mocked(importLog).mockResolvedValue({ read: 3, added: 0, duplicates: 3, skipped: 0, confirmed: 2 });
    show();
    const box = screen.getByRole('checkbox', { name: /Aggiorna le conferme/ });
    expect(box).not.toBeChecked();
    await userEvent.click(box);
    const file = new File(['<eor>'], 'lotw.adi', { type: 'text/plain' });
    await userEvent.upload(screen.getByLabelText('Importa un file ADIF'), file);
    expect(await screen.findByText(/Conferme aggiornate in 2 QSO già presenti\./)).toBeInTheDocument();
    expect(vi.mocked(importLog)).toHaveBeenCalledWith(file, { updateConfirmations: true });
  });

  it('lists the records not imported, with reasons, and saves them as CSV', async () => {
    vi.mocked(importLog).mockResolvedValue({
      read: 4,
      added: 1,
      duplicates: 1,
      skipped: 2,
      rejected: [
        { index: 2, reason: 'duplicate', call: 'IU3ABC', band: '20m', mode: 'FT8', date: '20261024', time_on: '170045', existing_date: '20261024', existing_time_on: '170000' },
        { index: 3, reason: 'missing_call_band_or_date', call: '', band: '20m', mode: 'FT8', date: '20261024', time_on: '1710' },
        { index: 4, reason: 'invalid_date', call: 'OE1CCC', band: '15m', mode: 'CW', date: '20261345', time_on: '1200' },
      ],
      truncated: false,
    });
    show();
    await userEvent.upload(screen.getByLabelText('Importa un file ADIF'), new File(['<eor>'], 'a.adi'));
    const open = await screen.findByRole('button', { name: 'Vedi i QSO non importati (3)' });
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    await userEvent.click(open);
    const table = screen.getByRole('table');
    expect(table).toHaveTextContent('Già nel log (QSO del 2026-10-24 17:00:00)');
    expect(table).toHaveTextContent('Manca il nominativo, la banda o la data');
    expect(table).toHaveTextContent('Data o ora non valida');
    expect(table).toHaveTextContent('2026-10-24 17:10:00');
    await userEvent.click(screen.getByRole('button', { name: 'Chiudi' }));
    expect(screen.queryByRole('table')).not.toBeInTheDocument();
    expect(screen.queryByRole('button', { name: /Vedi i QSO/ })).not.toBeInTheDocument();
  });

  it('builds a CSV for Excel', () => {
    const t = (k: string) => k;
    const csv = rejectedCsv(t as never, [{ index: 7, reason: 'invalid_date', call: 'A;B', band: '20m', mode: 'FT8', date: 'x', time_on: '' }]);
    expect(csv.startsWith('﻿')).toBe(true);
    expect(csv).toContain('7;x;"A;B";20m;FT8;logio.rej.r.date\r\n');
  });

  it('in the Windows program opens the native dialog instead of the hidden file input (#200)', async () => {
    vi.mocked(logImportCapabilities).mockResolvedValue({ dialog: true });
    vi.mocked(importLogChosen).mockResolvedValue({ read: 1, added: 1, duplicates: 0, skipped: 0 });
    show();
    const input = screen.getByLabelText<HTMLInputElement>('Importa un file ADIF', { selector: 'input' });
    const inputClick = vi.spyOn(input, 'click');
    await waitFor(() => expect(vi.mocked(logImportCapabilities)).toHaveBeenCalled());
    await userEvent.click(screen.getByRole('checkbox', { name: /Aggiorna le conferme/ }));
    await userEvent.click(screen.getByRole('button', { name: 'Importa un file ADIF' }));
    expect(await screen.findByText(/Importati 1 QSO/)).toBeInTheDocument();
    expect(vi.mocked(importLogChosen)).toHaveBeenCalledWith({ updateConfirmations: true });
    expect(inputClick).not.toHaveBeenCalled();
    expect(vi.mocked(importLog)).not.toHaveBeenCalled();
  });

  it('a cancelled native dialog is not an error, a failed one shows its code', async () => {
    vi.mocked(logImportCapabilities).mockResolvedValue({ dialog: true });
    vi.mocked(importLogChosen).mockResolvedValueOnce({ cancelled: true }).mockRejectedValueOnce(new ApiError(400, 'read_failed'));
    show();
    await waitFor(() => expect(vi.mocked(logImportCapabilities)).toHaveBeenCalled());
    const button = screen.getByRole('button', { name: 'Importa un file ADIF' });
    await waitFor(() => expect(button).toBeEnabled());
    await userEvent.click(button);
    await waitFor(() => expect(vi.mocked(importLogChosen)).toHaveBeenCalledTimes(1));
    await waitFor(() => expect(button).toBeEnabled());
    expect(screen.queryByRole('status')).not.toBeInTheDocument();
    await userEvent.click(button);
    expect(await screen.findByText(/\(400 read_failed\)/)).toBeInTheDocument();
  });

  it('without the native dialog the button opens the file input as before', async () => {
    show();
    const input = screen.getByLabelText<HTMLInputElement>('Importa un file ADIF', { selector: 'input' });
    const inputClick = vi.spyOn(input, 'click');
    await waitFor(() => expect(vi.mocked(logImportCapabilities)).toHaveBeenCalled());
    await userEvent.click(screen.getByRole('button', { name: 'Importa un file ADIF' }));
    expect(inputClick).toHaveBeenCalled();
    expect(vi.mocked(importLogChosen)).not.toHaveBeenCalled();
  });

  it('explains the refusals', async () => {
    vi.mocked(importLog).mockRejectedValueOnce(new ApiError(403, 'local_only'));
    show();
    await userEvent.upload(screen.getByLabelText('Importa un file ADIF'), new File(['x'], 'a.adi'));
    expect(await screen.findByText(/solo dal PC o dalla rete di casa/)).toBeInTheDocument();
    vi.mocked(importLog).mockRejectedValueOnce(new Error('boom'));
    await userEvent.upload(screen.getByLabelText('Importa un file ADIF'), new File(['x'], 'b.adi'));
    await waitFor(() => expect(screen.getByText('Non è stato possibile importare il file.')).toBeInTheDocument());
  });

  describe('new empty log', () => {
    const open = async (first = true) => {
      if (first) show();
      await userEvent.click(screen.getByRole('button', { name: 'Nuovo log vuoto' }));
      return screen.findByRole('alertdialog');
    };

    it('warns with the QSO count, offers the export and has Cancel as the default', async () => {
      const dialog = await open();
      expect(dialog).toHaveTextContent('ATTENZIONE');
      expect(dialog).toHaveTextContent('1234 QSO');
      expect(screen.getByRole('link', { name: 'Esporta prima l’ADIF' })).toHaveAttribute('href', '#/esporta');
      expect(screen.getByRole('button', { name: 'Annulla' })).toHaveFocus();
      // Invio sul pulsante predefinito ed Esc non fanno partire niente
      await userEvent.keyboard('{Enter}');
      expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
      await open(false);
      await userEvent.keyboard('{Escape}');
      expect(screen.queryByRole('alertdialog')).not.toBeInTheDocument();
      expect(vi.mocked(startNewLog)).not.toHaveBeenCalled();
    });

    it('keeps the current log aside and tells where it went', async () => {
      vi.mocked(startNewLog).mockResolvedValue({ archived: 1234, archive: 'C:\Aurora\logbook-archivio-20261113-101500.db' });
      await open();
      await userEvent.click(screen.getByRole('button', { name: /tieni quello attuale/ }));
      expect(vi.mocked(startNewLog)).toHaveBeenCalledWith('keep');
      expect(await screen.findByText(/I 1234 QSO di prima sono in C:\Aurora\logbook-archivio-20261113-101500.db/)).toBeInTheDocument();
    });

    it('deletes only after the red second confirmation with the typed word', async () => {
      vi.mocked(startNewLog).mockResolvedValue({ deleted: 1234 });
      await open();
      await userEvent.click(screen.getByRole('button', { name: /cancella quello attuale/ }));
      expect(screen.getByRole('alertdialog')).toHaveTextContent('I 1234 QSO del log attuale andranno persi per sempre');
      const confirm = screen.getByRole('button', { name: 'Cancella 1234 QSO e crea il log nuovo' });
      expect(confirm).toBeDisabled();
      await userEvent.type(screen.getByRole('textbox'), 'cancel');
      expect(confirm).toBeDisabled();
      await userEvent.type(screen.getByRole('textbox'), 'la');
      expect(confirm).toBeEnabled();
      await userEvent.click(confirm);
      expect(vi.mocked(startNewLog)).toHaveBeenCalledWith('replace');
      expect(await screen.findByText('Log nuovo aperto. 1234 QSO cancellati.')).toBeInTheDocument();
    });

    it('explains a refusal during a QSO and a failed archive', async () => {
      vi.mocked(startNewLog).mockRejectedValueOnce(new ApiError(409, 'qso_in_progress'));
      await open();
      await userEvent.click(screen.getByRole('button', { name: /tieni quello attuale/ }));
      expect(await screen.findByText(/c’è un QSO in corso/)).toBeInTheDocument();
      vi.mocked(startNewLog).mockRejectedValueOnce(new ApiError(502, 'log_write'));
      await userEvent.click(screen.getByRole('button', { name: 'Nuovo log vuoto' }));
      await userEvent.click(await screen.findByRole('button', { name: /tieni quello attuale/ }));
      expect(await screen.findByText(/il log attuale è rimasto com’era/)).toBeInTheDocument();
    });
  });
});
