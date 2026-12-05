import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render as rtlRender, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => ({ ApiError: class ApiError extends Error {}, postDx: vi.fn(), postControl: vi.fn(), postHalt: vi.fn(), getWishlist: vi.fn(), putWishlist: vi.fn() }));
import { getWishlist, postControl, postDx, postHalt, putWishlist } from '../api/client';
import { useEscapeStop } from '../lib/escapeStop';
import { DxManualEntry, validDxCall, validDxGrid } from './DxManualEntry';

function render(ui: ReactElement) {
  return rtlRender(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{ui}</QueryClientProvider>);
}

function EscWatcher() {
  useEscapeStop();
  return null;
}

beforeEach(() => {
  vi.mocked(postDx).mockReset().mockResolvedValue(undefined);
  vi.mocked(postControl).mockReset().mockResolvedValue(undefined);
  vi.mocked(postHalt).mockReset().mockResolvedValue(undefined);
});

describe('validDxCall / validDxGrid', () => {
  it('follow the engine rules', () => {
    expect(validDxCall('iu3abc')).toBe(true);
    expect(validDxCall('DL/IU3ABC/P')).toBe(true);
    expect(validDxCall('AB')).toBe(false);
    expect(validDxCall('ABCDEF')).toBe(false);
    expect(validDxCall('12345')).toBe(false);
    expect(validDxCall('FN42')).toBe(false);
    expect(validDxCall('RR73')).toBe(false);
    expect(validDxCall('IU3-ABC')).toBe(false);
    expect(validDxCall('AB1CDEFGHIJKL')).toBe(false);
    expect(validDxGrid('')).toBe(true);
    expect(validDxGrid('io91')).toBe(true);
    expect(validDxGrid('IO91WM')).toBe(true);
    expect(validDxGrid('IO9')).toBe(false);
    expect(validDxGrid('SS91')).toBe(false);
    expect(validDxGrid('IO91YZ')).toBe(false);
    expect(validDxGrid('IO91W')).toBe(false);
  });
});

describe('DxManualEntry', () => {
  it('opens on click, sends call and grid with Enter and closes', async () => {
    render(<DxManualEntry call="" grid=""><strong>—</strong></DxManualEntry>);
    fireEvent.click(screen.getByText('—'));
    const call = screen.getByLabelText('DX Call');
    expect(call).toHaveFocus();
    fireEvent.change(call, { target: { value: 'iu3abc' } });
    fireEvent.change(screen.getByLabelText('Locatore'), { target: { value: 'io91' } });
    fireEvent.keyDown(call, { key: 'Enter' });
    await waitFor(() => expect(postDx).toHaveBeenCalledWith('IU3ABC', 'IO91'));
    await waitFor(() => expect(screen.queryByLabelText('DX Call')).not.toBeInTheDocument());
  });

  it('shows clear validation errors and does not send', () => {
    render(<DxManualEntry call="" grid=""><strong>—</strong></DxManualEntry>);
    fireEvent.click(screen.getByText('—'));
    const call = screen.getByLabelText('DX Call');
    fireEvent.keyDown(call, { key: 'Enter' });
    expect(screen.getByRole('alert')).toHaveTextContent('Scrivi il nominativo del DX');
    fireEvent.change(call, { target: { value: 'ABCDE' } });
    fireEvent.keyDown(call, { key: 'Enter' });
    expect(screen.getByRole('alert')).toHaveTextContent('Nominativo non valido: ABCDE');
    fireEvent.change(call, { target: { value: 'IU3ABC' } });
    fireEvent.change(screen.getByLabelText('Locatore'), { target: { value: 'IO9' } });
    fireEvent.keyDown(call, { key: 'Enter' });
    expect(screen.getByRole('alert')).toHaveTextContent('Locatore non valido: IO9');
    expect(postDx).not.toHaveBeenCalled();
  });

  it('Esc cancels without stopping the transmission or clearing the DX', () => {
    render(
      <>
        <EscWatcher />
        <DxManualEntry call="IU3ABC" grid="IO91"><strong>IU3ABC</strong></DxManualEntry>
      </>,
    );
    fireEvent.click(screen.getByText('IU3ABC'));
    const call = screen.getByLabelText('DX Call');
    expect(call).toHaveValue('IU3ABC');
    expect(screen.getByLabelText('Locatore')).toHaveValue('IO91');
    fireEvent.keyDown(call, { key: 'Escape' });
    expect(screen.queryByLabelText('DX Call')).not.toBeInTheDocument();
    expect(postDx).not.toHaveBeenCalled();
    expect(postHalt).not.toHaveBeenCalled();
    expect(postControl).not.toHaveBeenCalled();
  });

  it('the × button clears the DX like Clear DX', () => {
    render(<DxManualEntry call="IU3ABC" grid=""><strong>IU3ABC</strong></DxManualEntry>);
    fireEvent.click(screen.getByRole('button', { name: /Togli il DX/ }));
    expect(postControl).toHaveBeenCalledWith('clear_dx');
    expect(postDx).not.toHaveBeenCalled();
  });

  it('the watch button puts the DX in the wanted list and turns the alerts on', async () => {
    const base = { enabled: false, calls: ['K1ABC'], prefixes: [], countries: [], grids: [], bands: [], cooldown_min: 15, from_decodes: true, from_cluster: true, only_cq_73: false, notify_url: '' };
    vi.mocked(getWishlist).mockResolvedValue({ config: base, recent: [] });
    vi.mocked(putWishlist).mockResolvedValue(base);
    render(<DxManualEntry call="IU3ABC/P" grid=""><strong>IU3ABC</strong></DxManualEntry>);
    fireEvent.click(screen.getByRole('button', { name: /Avvisami quando questa stazione compare/ }));
    await waitFor(() => expect(putWishlist).toHaveBeenCalledWith({ ...base, enabled: true, calls: ['K1ABC', 'IU3ABC'] }));
  });

  it('without a DX there is no clear button', () => {
    render(<DxManualEntry call="" grid=""><strong>—</strong></DxManualEntry>);
    expect(screen.queryByRole('button', { name: /Togli il DX/ })).not.toBeInTheDocument();
  });
});
