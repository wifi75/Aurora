import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, render as plainRender, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { StationStatus } from '../api/schemas';
import { useStation } from '../state/station';
import { defaultPrefs, usePrefs } from '../lib/prefs';
import { defaultLotwView, useLotwView } from '../lib/lotw';

vi.mock('../api/client', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/client')>()),
  getDxcc: vi.fn(() => Promise.resolve({ country: '' })),
  getLogQsos: vi.fn(),
}));
vi.mock('./CallsignTip', async (importOriginal) => ({
  ...(await importOriginal<typeof import('./CallsignTip')>()),
  knownCallsign: vi.fn(() => undefined),
}));
import { getLogQsos, type CallsignInfo, type LogQso } from '../api/client';
import { knownCallsign } from './CallsignTip';
import { DxPill } from './DxPill';

function render(ui: ReactElement) {
  return plainRender(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{ui}</QueryClientProvider>);
}

const base: StationStatus = {
  dial_hz: 21_074_000, mode: 'FT8', tx_enabled: false, transmitting: false, decoding: true,
  de_call: 'AA1AA', de_grid: 'FN42',
};

describe('DxPill', () => {
  it('puts the station being called in evidence', () => {
    render(<DxPill status={{ ...base, dx_call: 'BB2BB', dx_grid: 'KK00' }} />);
    const dx = screen.getByText('BB2BB');
    expect(dx.closest('.pill--dx')).not.toBeNull();
    expect(screen.getByText('KK00')).toBeInTheDocument();
  });

  it('shows flag and country from the messages of that station', () => {
    useStation.setState({ decodes: [{ id: 1, time_ms: 0, snr: -5, delta_time: 0.1, freq_hz: 1000, text: 'CQ DO1ID JO41', tag: null, country: 'Fed. Rep. of Germany' }] });
    const { container } = render(<DxPill status={{ ...base, dx_call: 'DO1ID', dx_grid: 'JO41' }} />);
    expect(screen.getByText('Fed. Rep. of Germany')).toBeInTheDocument();
    expect(container.querySelector('.pill--dx .fi-de')).not.toBeNull();
    useStation.setState({ decodes: [] });
  });

  it('shows nothing when nobody is being called', () => {
    const { container } = render(<DxPill status={base} />);
    expect(container.querySelector('.pill--dx')).toBeNull();
  });
});

const qso = (band: string, mode: string, services: LogQso['services'] = []): LogQso => ({
  id: 1, date: '2026-12-01', time: '10:00:00', call: 'BB2BB', band, mode, freq_hz: 14_074_000, rst_sent: '-10', rst_rcvd: '-12', grid: '', country: '', services,
});
const svc = (service: 'lotw' | 'eqsl' | 'clublog' | 'qrz' | 'qsl', rcvd: 'Y' | 'N') => ({ service, sent: 'Y' as const, rcvd, sent_date: '', rcvd_date: '', sent_via: '', rcvd_via: '' });
const on20 = { ...base, dial_hz: 14_074_000, dx_call: 'BB2BB' };
const recent = new Date(Date.now() - 20 * 86_400_000).toISOString().slice(0, 10);
const lotwDecode = { id: 5, time_ms: 0, snr: -5, delta_time: 0.1, freq_hz: 1000, text: 'CQ BB2BB KK00', tag: null, lotw_last_upload: recent };

describe('DxPill: LoTW and confirmations of the DX (#187)', () => {
  afterEach(() => {
    usePrefs.setState({ prefs: defaultPrefs() });
    useStation.setState({ decodes: [] });
    vi.mocked(getLogQsos).mockReset();
  });

  it('shows nothing and reads no log with the option off (factory default)', async () => {
    useStation.setState({ decodes: [lotwDecode] });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('20m', 'FT8')], save_dialog: false });
    render(<DxPill status={on20} />);
    await screen.findByText('BB2BB');
    expect(screen.queryByTestId('dx-lotw')).toBeNull();
    expect(screen.queryByTestId('dx-qsl-state')).toBeNull();
    expect(getLogQsos).not.toHaveBeenCalled();
  });

  it('shows the LoTW badge for a DX that uses LoTW', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    useStation.setState({ decodes: [lotwDecode] });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: false });
    render(<DxPill status={on20} />);
    expect(await screen.findByTestId('dx-lotw')).toHaveTextContent('LoTW');
    expect(screen.queryByTestId('dx-qsl-state')).toBeNull();
  });

  it('shows the LoTW badge even with «mark LoTW users» of band activity off, and keeps it when the DX leaves the recent messages', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    useLotwView.setState({ view: { ...defaultLotwView(), enabled: false } });
    useStation.setState({ decodes: [lotwDecode] });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: false });
    render(<DxPill status={on20} />);
    expect(await screen.findByTestId('dx-lotw')).toHaveTextContent('LoTW');
    act(() => useStation.setState({ decodes: [{ ...lotwDecode, id: 9, text: 'CQ CC3CC JO31', lotw_last_upload: null }] }));
    expect(screen.getByTestId('dx-lotw')).toBeInTheDocument();
    useLotwView.setState({ view: defaultLotwView() });
  });

  it('does not give the DX the LoTW date of the station that called him (only the sender of a message counts)', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    // UA9XYZ trasmette ed e' su LoTW; BB2BB e' solo il destinatario
    useStation.setState({ decodes: [{ ...lotwDecode, text: 'BB2BB UA9XYZ -10' }, { ...lotwDecode, id: 6, text: 'CQ <BB2BB> UA9XYZ LO87' }] });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: false });
    render(<DxPill status={on20} />);
    await waitFor(() => expect(getLogQsos).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByTestId('dx-lotw')).toBeNull();
  });

  it('does not trust the «accepts LoTW» flag of QRZ.com without the ARRL list (or with an old upload)', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    const person = { fname: '', name: '', city: '', country: '', lotw: true, source: 'QRZ.com' };
    const info: CallsignInfo = { call: 'BB2BB', dxcc: null, person, lookup: 'found', subscriber: null, message: null, lotw_last_upload: null };
    vi.mocked(knownCallsign).mockReturnValue(info);
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: false });
    const { unmount } = render(<DxPill status={on20} />);
    await waitFor(() => expect(getLogQsos).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByTestId('dx-lotw')).toBeNull();
    unmount();
    vi.mocked(knownCallsign).mockReturnValue({ ...info, lotw_last_upload: '2019-03-01' });
    render(<DxPill status={on20} />);
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByTestId('dx-lotw')).toBeNull();
    vi.mocked(knownCallsign).mockReturnValue(undefined);
  });

  it('says worked or confirmed (with the services) on this band and mode only', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 2, qsos: [qso('20m', 'FT8', [svc('lotw', 'Y'), svc('eqsl', 'N'), svc('qrz', 'Y')]), qso('40m', 'FT8')], save_dialog: false });
    const { unmount } = render(<DxPill status={on20} />);
    expect(await screen.findByTestId('dx-qsl-state')).toHaveTextContent('✔ LoTW, QRZ');
    unmount();
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('20m', 'FT8', [svc('lotw', 'N')])], save_dialog: false });
    render(<DxPill status={on20} />);
    const worked = await screen.findByTestId('dx-qsl-state');
    expect(worked).not.toHaveTextContent('✔');
    expect(worked.className).not.toContain('pill-dx-badge--ok');
  });

  it('counts the paper QSL card as a confirmation and ignores Club Log (upload only in Aurora)', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('20m', 'FT8', [svc('clublog', 'Y'), svc('qsl', 'Y')])], save_dialog: false });
    const { unmount } = render(<DxPill status={on20} />);
    expect(await screen.findByTestId('dx-qsl-state')).toHaveTextContent('✔ QSL');
    expect(screen.getByTestId('dx-qsl-state')).not.toHaveTextContent('Club Log');
    unmount();
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('20m', 'FT8', [svc('clublog', 'Y')])], save_dialog: false });
    render(<DxPill status={on20} />);
    const worked = await screen.findByTestId('dx-qsl-state');
    expect(worked).not.toHaveTextContent('✔');
  });

  it('reads the log again when a QSO is logged, so «worked» appears without reopening the window', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 0, qsos: [], save_dialog: false });
    render(<DxPill status={on20} />);
    await waitFor(() => expect(getLogQsos).toHaveBeenCalledTimes(1));
    await new Promise((r) => setTimeout(r, 20));
    expect(getLogQsos).toHaveBeenCalledTimes(1);
    expect(screen.queryByTestId('dx-qsl-state')).toBeNull();
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('20m', 'FT8')], save_dialog: false });
    act(() => useStation.setState((s) => ({ qsosLogged: s.qsosLogged + 1 })));
    expect(await screen.findByTestId('dx-qsl-state')).toBeInTheDocument();
    expect(getLogQsos).toHaveBeenCalledTimes(2);
  });

  it('shows nothing for a DX without data (no LoTW, not in the log on this band and mode)', async () => {
    usePrefs.setState({ prefs: { ...defaultPrefs(), txDxQsl: true } });
    vi.mocked(getLogQsos).mockResolvedValue({ total: 1, qsos: [qso('40m', 'FT8', [svc('lotw', 'Y')])], save_dialog: false });
    render(<DxPill status={on20} />);
    await waitFor(() => expect(getLogQsos).toHaveBeenCalled());
    await new Promise((r) => setTimeout(r, 20));
    expect(screen.queryByTestId('dx-lotw')).toBeNull();
    expect(screen.queryByTestId('dx-qsl-state')).toBeNull();
  });
});
