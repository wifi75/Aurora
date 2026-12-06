import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render as rtlRender, screen, waitFor } from '@testing-library/react';
import type { ReactElement } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/client')>()),
  getStationInfo: vi.fn(),
  getEngineSettings: vi.fn(),
  putEngineSettings: vi.fn(),
  getLotwDownload: vi.fn(),
  postLotwDownloadRun: vi.fn(),
  postLotwDownloadTest: vi.fn(),
  ApiError: class extends Error {
    constructor(
      readonly status: number,
      readonly code: string,
      readonly retryAfterSecs?: number,
      readonly detail?: string,
    ) {
      super(code);
    }
  },
}));
import * as api from '../api/client';
import type { EngineSettings } from '../api/schemas';
import { translate } from '../i18n';
import { collectEntries, matchEntries } from '../lib/settingsSearch';
import { allPages, resolveNode } from '../lib/settingsTree';
import { SETTINGS_PAGES } from '../pages/SettingsWindow';
import { LotwDownloadTab } from './LotwDownloadTab';

const it_ = (key: Parameters<typeof translate>[1], vars?: Record<string, string | number>) => translate('it', key, vars);

const info = { engine: 'native', tx_allowed: true, udp_listen: '127.0.0.1:2334', udp_forward: [], export_udp: [], export_file: null, audio_device: null, cty_loaded: 0, worked_qsos: 0, limits: { max_consecutive_cycles: 6, max_per_day: 40, dead_man_secs: 120, run_unattended: false } };

function doc(): EngineSettings {
  const live = { state: 'live', apply: 'now' } as const;
  return {
    version: 1,
    file: 'settings-motore.json',
    values: { LoTWDownload: 'false', LoTWUser: 'iu3abc' },
    status: {},
    items: { LoTWDownload: live, LoTWUser: live, LoTWPasswd: live },
    secrets: { LoTWPasswd: true },
  } as unknown as EngineSettings;
}

const status = { lastAttempt: 1_795_168_800, lastOk: 1_795_168_800, result: 'ok', message: '', received: 3, newConfirmed: 2, unmatched: 1, running: false, configured: true, auto: false, manualWaitSecs: 0 };

function render(ui: ReactElement) {
  return rtlRender(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{ui}</QueryClientProvider>);
}

beforeEach(() => {
  vi.mocked(api.getStationInfo).mockReset().mockResolvedValue(info as never);
  vi.mocked(api.getEngineSettings).mockReset().mockResolvedValue(doc());
  vi.mocked(api.getLotwDownload).mockReset().mockResolvedValue(status);
});

describe('LoTW confirmations page', () => {
  it('is a page of «Log, cluster e servizi» and is drawn by the settings window', () => {
    const found = allPages().find((p) => p.page.id === 'lotw');
    expect(found?.family.id).toBe('log');
    expect(resolveNode('lotw').page).toBe('lotw');
    expect(SETTINGS_PAGES.some((p) => p.id === 'lotw' && p.label === 'sw.pg.lotw')).toBe(true);
  });

  it('shows user, password and switch (no interval: it is fixed), the last download and the buttons; its options are found by the search', async () => {
    const { container } = render(<LotwDownloadTab />);
    expect(await screen.findByLabelText(it_('ens.k.LoTWUser'))).toBeInTheDocument();
    expect(screen.getByLabelText(it_('ens.k.LoTWDownload'))).not.toBeChecked();
    expect(screen.queryByLabelText('Ogni (minuti)')).toBeNull();
    expect(screen.queryByTestId('lotwdl-next')).toBeNull();
    expect(screen.getByTestId('ens-LoTWPasswd-saved')).toBeInTheDocument();
    expect(await screen.findByTestId('lotwdl-last')).toHaveTextContent(/3.*2.*1/);
    const entries = collectEntries('lotw', container);
    expect(matchEntries(entries, 'utente lotw').some((e) => e.tab === 'lotw')).toBe(true);
    expect(matchEntries(entries, 'scarico automatico').some((e) => e.tab === 'lotw')).toBe(true);
  });

  it('«Download now» calls the core and a too-early answer is shown', async () => {
    vi.mocked(api.postLotwDownloadRun).mockReset().mockRejectedValue(new api.ApiError(429, 'lotw_too_soon', undefined, 'troppo presto: riprova fra 4 minuti'));
    render(<LotwDownloadTab />);
    const run = await screen.findByTestId('lotwdl-run');
    await waitFor(() => expect(run).not.toBeDisabled());
    fireEvent.click(run);
    await waitFor(() => expect(api.postLotwDownloadRun).toHaveBeenCalled());
    expect(await screen.findByTestId('lotwdl-note')).toHaveTextContent('troppo presto');
  });

  it('with the automatic download on it shows the next download time', async () => {
    const next = 1_795_170_600;
    vi.mocked(api.getLotwDownload).mockResolvedValue({ ...status, auto: true, intervalMin: 30, nextAuto: next });
    render(<LotwDownloadTab />);
    const time = new Date(next * 1000).toLocaleTimeString([], { hour: '2-digit', minute: '2-digit' });
    expect(await screen.findByTestId('lotwdl-next')).toHaveTextContent(it_('lotwdl.next', { time }));
  });

  it('the buttons wait while the manual pause is running', async () => {
    vi.mocked(api.getLotwDownload).mockResolvedValue({ ...status, manualWaitSecs: 200 });
    render(<LotwDownloadTab />);
    const run = await screen.findByTestId('lotwdl-run');
    await waitFor(() => expect(run).toBeDisabled());
    expect(screen.getAllByText(it_('lotwdl.wait', { min: 4 })).length).toBeGreaterThan(0);
  });
});
