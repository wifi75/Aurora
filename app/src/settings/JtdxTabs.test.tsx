import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render as rtlRender, screen, waitFor, within } from '@testing-library/react';
import type { ReactElement } from 'react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => ({
  getStationInfo: vi.fn(),
  getEngineSettings: vi.fn(),
  putEngineSettings: vi.fn(),
  getAutomation: vi.fn(),
  getControls: vi.fn(),
  postControl: vi.fn(),
  putAutomation: vi.fn(),
  ApiError: class extends Error {
    constructor(
      readonly status: number,
      readonly code: string,
    ) {
      super(code);
    }
  },
}));
import * as api from '../api/client';
import type { EngineSettings } from '../api/schemas';
import { translate } from '../i18n';
import { useNotify } from '../lib/notify';
import { useNotifyView } from '../lib/notifyView';
import { usePrefs } from '../lib/prefs';
import { useStation } from '../state/station';
import type { StationStatus } from '../api/schemas';
import { ListBehaviorChecks, NativeGeneral, NativeNotifications, NativeSequence, NativeTxOptions } from './JtdxTabs';

const it_ = (key: Parameters<typeof translate>[1], vars?: Record<string, string | number>) => translate('it', key, vars);

const info = { engine: 'native', tx_allowed: true, udp_listen: '127.0.0.1:2334', udp_forward: [], export_udp: [], export_file: null, audio_device: null, cty_loaded: 0, worked_qsos: 0, limits: { max_consecutive_cycles: 6, max_per_day: 40, dead_man_secs: 120, run_unattended: false } };

const LIVE_NOW = [
  'SeqAnswerCQCount', 'SeqAnswerCQCounterValue', 'SeqAnswerInCallCount', 'SeqAnswerInCallCounterValue', 'SeqSentRReportCount', 'SeqSentRReportCounterValue', 'SeqSentRR7373Count',
  'SeqSentRR7373CounterValue', 'SeqHaltTxReplyOther', 'SplitSwitchKeepsCalling', 'StrictDirectionalCQ', 'CallPriorityCQ', 'MaxDistance', 'TxWatchdogTimer', 'TxQSYAllowed', 'callsignLogFiltering', 'gridLogFiltering', 'timeFromLogFiltering', 'newPotential', '73RR73Marker',
  ...['newCQZ', 'newITUZ', 'newDXCC', 'newGrid', 'newPx', 'newCall'].flatMap((k) => [k, `${k}Band`, `${k}BandMode`]),
];

function doc(values: Record<string, string> = {}): EngineSettings {
  const items: EngineSettings['items'] = {};
  for (const k of LIVE_NOW) items[k] = { state: 'live', apply: 'now' };
  items.MyCall = { state: 'live', apply: 'restart' };
  items.MyGrid = { state: 'live', apply: 'restart' };
  items.MonitorOFF = { state: 'live', apply: 'restart' };
  items.Region = { state: 'live', apply: 'now' };
  items.Type2MsgGen = { state: 'live', apply: 'now', note: 'jt_only' };
  const base: Record<string, string> = {
    MyCall: 'IU3ABC', MyGrid: 'IO91wm', MonitorOFF: 'false', Region: 'ALL', Type2MsgGen: 'type_2_msg_3_full',
    SeqAnswerCQCount: 'false', SeqAnswerCQCounterValue: '2', SeqAnswerInCallCount: 'false', SeqAnswerInCallCounterValue: '3',
    SeqSentRReportCount: 'true', SeqSentRReportCounterValue: '5', SeqSentRR7373Count: 'true', SeqSentRR7373CounterValue: '5',
    SeqHaltTxReplyOther: 'true', SplitSwitchKeepsCalling: 'false', StrictDirectionalCQ: 'false', TxWatchdogTimer: '6', TxQSYAllowed: 'true',
    callsignLogFiltering: 'false', gridLogFiltering: 'false', timeFromLogFiltering: '', newPotential: 'false', '73RR73Marker': 'true',
  };
  for (const k of ['newCQZ', 'newITUZ', 'newDXCC', 'newGrid', 'newPx', 'newCall']) {
    const on = k === 'newDXCC' || k === 'newCall';
    base[k] = String(on);
    base[`${k}Band`] = String(on);
    base[`${k}BandMode`] = String(on);
  }
  return { version: 1, file: 'settings-motore.json', values: { ...base, ...values }, items };
}

function render(ui: ReactElement) {
  return rtlRender(<QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{ui}</QueryClientProvider>);
}

beforeEach(() => {
  vi.mocked(api.getStationInfo).mockReset().mockResolvedValue(info);
  vi.mocked(api.getEngineSettings).mockReset().mockResolvedValue(doc());
  vi.mocked(api.putEngineSettings).mockReset();
  vi.mocked(api.getControls).mockReset().mockResolvedValue({ autoseq: true, single_qso: false, skip_tx1: true, answer_b4: false });
  vi.mocked(api.postControl).mockReset().mockResolvedValue(undefined as never);
  useNotifyView.getState().reset();
  useNotify.getState().reset();
  usePrefs.getState().reset();
});

describe('List and command options (browser preferences)', () => {
  it('«LoTW and confirmations of the DX» in the Transmit window is off by default and the click turns it on (#187)', () => {
    render(<ListBehaviorChecks />);
    const box = screen.getByLabelText(it_('pref.txDxQsl'));
    expect(box).not.toBeChecked();
    expect(usePrefs.getState().prefs.txDxQsl).toBe(false);
    fireEvent.click(box);
    expect(usePrefs.getState().prefs.txDxQsl).toBe(true);
    expect(box).toBeChecked();
  });
});

describe('Sequence tab (as in JTDX)', () => {
  it('has the four short scenarios, each with its counter, plus the two stop options', async () => {
    render(<NativeSequence />);
    for (const label of ['seq2.answerCq', 'seq2.answerInCall', 'seq2.sentRReport', 'seq2.sentRR7373'] as const) {
      expect(await screen.findByLabelText(it_(label))).toBeInTheDocument();
    }
    expect(screen.getByLabelText(it_('seq2.haltReplyOther'))).toBeChecked();
    expect(screen.getByLabelText(it_('seq2.strictCq'))).not.toBeChecked();
    // #182: spenta di fabbrica, accanto a «Ferma il Tx...»
    expect(screen.getByLabelText(it_('seq2.splitSwitchOnly'))).not.toBeChecked();
    // acceso a 5 come la configurazione di sempre; spento = numero fermo
    expect(screen.getByLabelText(`${it_('seq2.sentRReport')} (${it_('seq2.times')})`)).toHaveValue(5);
    expect(screen.getByLabelText(`${it_('seq2.sentRReport')} (${it_('seq2.times')})`)).toBeEnabled();
    expect(screen.getByLabelText(`${it_('seq2.answerCq')} (${it_('seq2.times')})`)).toBeDisabled();
  });

  it('sends the changed counters together with Apply and takes effect without a restart', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc({ SeqAnswerCQCount: 'true', SeqAnswerCQCounterValue: '3' }));
    render(<NativeSequence />);
    fireEvent.click(await screen.findByLabelText(it_('seq2.answerCq')));
    fireEvent.change(screen.getByLabelText(`${it_('seq2.answerCq')} (${it_('seq2.times')})`), { target: { value: '3' } });
    fireEvent.click(screen.getByLabelText(it_('seq2.strictCq')));
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ SeqAnswerCQCount: 'true', SeqAnswerCQCounterValue: '3', StrictDirectionalCQ: 'true' }));
    expect(await screen.findByText(it_('ens.applied'))).toBeInTheDocument();
  });
});

describe('Sequence tab switches', () => {
  it('shows and changes the very same state as the QSO panel (the controls), and sends the two priorities with Apply', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc({ CallPriorityCQ: 'true', MaxDistance: 'true' }));
    render(<NativeSequence />);
    const autoseq = await screen.findByLabelText(it_('seq2.autoseq'));
    await waitFor(() => expect(autoseq).toBeChecked());
    expect(screen.getByLabelText(it_('seq2.skipTx1'))).toBeChecked();
    expect(screen.getByLabelText(it_('seq2.single'))).not.toBeChecked();
    fireEvent.click(screen.getByLabelText(it_('seq2.single')));
    await waitFor(() => expect(api.postControl).toHaveBeenCalledWith('single_qso', true));
    fireEvent.click(screen.getByLabelText(it_('seq2.prioCq')));
    fireEvent.click(screen.getByLabelText(it_('seq2.maxDist')));
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ CallPriorityCQ: 'true', MaxDistance: 'true' }));
  });
});

describe('Notifications tab (as in JTDX)', () => {
  it('has the six «new» rows with per band, per mode and also a sound, dependent on the first box', async () => {
    render(<NativeNotifications />);
    const cqz = await screen.findByLabelText(it_('not2.cqz'));
    expect(cqz).not.toBeChecked();
    // «per banda» e «per modo» della riga spenta sono bloccati; quella accesa (paese) no
    const grid = document.querySelector('.jt-grid') as HTMLElement;
    const boxes = ['newCQZBand', 'newITUZBand', 'newDXCCBand'].map((k) => grid.querySelector(`[data-setting="${k}"]`) as HTMLInputElement);
    expect(boxes[0]).toBeDisabled();
    expect(boxes[2]).toBeEnabled();
    expect(boxes[2]).toBeChecked();
    fireEvent.click(cqz);
    expect(boxes[0]).toBeEnabled();
  });

  it('sends the highlights with Apply (never the display choices)', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc({ newCQZ: 'true', newCQZBand: 'true' }));
    render(<NativeNotifications />);
    fireEvent.click(await screen.findByLabelText(it_('not2.cqz')));
    const grid = document.querySelector('.jt-grid') as HTMLElement;
    fireEvent.click(within(grid).getAllByLabelText(it_('not2.perBand'))[0]!);
    fireEvent.click(screen.getByLabelText(it_('not2.strike')));
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ newCQZ: 'true', newCQZBand: 'true' }));
  });

  it('worked options: strike by default, underline excludes strike, they need at least one «new» highlight', async () => {
    render(<NativeNotifications />);
    const strike = await screen.findByLabelText(it_('not2.strike'));
    const underline = screen.getByLabelText(it_('not2.underline'));
    expect(strike).toBeChecked();
    expect(underline).toBeDisabled();
    fireEvent.click(strike);
    expect(useNotifyView.getState().view.workedStriked).toBe(false);
    expect(underline).toBeEnabled();
    fireEvent.click(underline);
    expect(useNotifyView.getState().view.workedUnderlined).toBe(true);
    expect(screen.getByLabelText(it_('not2.strike'))).toBeDisabled();
    fireEvent.click(screen.getByLabelText(it_('not2.hide')));
    expect(useNotifyView.getState().view.workedDontShow).toBe(true);
    fireEvent.click(screen.getByLabelText(it_('not2.invert')));
    expect(useNotifyView.getState().view.invert).toBe(true);
  });

  it('with no «new» highlight on the worked options are off (there is no «already worked» without them)', async () => {
    vi.mocked(api.getEngineSettings).mockResolvedValue(doc({ newDXCC: 'false', newCall: 'false' }));
    render(<NativeNotifications />);
    expect(await screen.findByLabelText(it_('not2.strike'))).toBeDisabled();
    expect(screen.getByLabelText(it_('not2.strike'))).not.toBeChecked();
    expect(screen.getByLabelText(it_('not2.hide'))).not.toBeChecked();
  });

  it('shows the worked preview struck, and underlined when chosen', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.strike'));
    const sample = () => [...document.querySelectorAll('.jt-sample')].pop() as HTMLElement;
    expect(sample()).toHaveClass('jt-sample--strike');
    fireEvent.click(screen.getByLabelText(it_('not2.strike')));
    fireEvent.click(screen.getByLabelText(it_('not2.underline')));
    expect(sample()).toHaveClass('jt-sample--underline');
    expect(sample()).not.toHaveClass('jt-sample--strike');
  });

  it('every voice of the tab works and what Aurora does not use is not shown', async () => {
    render(<NativeNotifications />);
    expect(await screen.findByLabelText(it_('not2.alertDx'))).toBeEnabled();
    expect(screen.queryByLabelText(it_('not2.markHint'))).toBeNull();
    expect(screen.getByLabelText(it_('not2.alertMy'))).toBeChecked();
    const blue = screen.getByLabelText(it_('not2.markBlue'));
    expect(blue).toBeEnabled();
    fireEvent.click(screen.getByLabelText(it_('not2.markRed')));
    expect(blue).toBeDisabled();
  });

  it('the alerts of each row (play alert sound, per band) are saved at once and «per band» needs the alert', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    const grid = document.querySelector('.jt-grid') as HTMLElement;
    const plays = within(grid).getAllByLabelText(it_('not2.playAlert'));
    expect(plays).toHaveLength(5);
    const dxccOb = grid.querySelector('[data-alert="alertDxccOb"]') as HTMLInputElement;
    expect(dxccOb).toBeDisabled();
    fireEvent.click(plays[2]!);
    expect(useNotifyView.getState().view.alertDxcc).toBe(true);
    expect(dxccOb).toBeEnabled();
    fireEvent.click(dxccOb);
    expect(useNotifyView.getState().view.alertDxccOb).toBe(true);
    fireEvent.click(plays[2]!);
    expect(useNotifyView.getState().view).toMatchObject({ alertDxcc: false, alertDxccOb: false });
    fireEvent.click(screen.getByLabelText(it_('not2.alertDx')));
    expect(useNotifyView.getState().view.alertDxCall).toBe(true);
  });

  it('keeps the silence while transmitting and the alert switch; the sound is chosen per row', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    expect(screen.queryByLabelText(it_('not2.soundPick'))).toBeNull();
    expect(screen.getByLabelText(it_('not2.muteTx'))).toBeChecked();
    fireEvent.click(screen.getByLabelText(it_('not2.muteTx')));
    expect(JSON.parse(localStorage.getItem('aurora-alerts') ?? '{}').muteWhileTx).toBe(false);
    expect(screen.getAllByRole('checkbox', { name: it_('alert.button') }).length).toBeGreaterThan(0);
    localStorage.removeItem('aurora-alerts');
  });

  it('every message type has its sound menu with «none» first, saved at once, and a test button', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    const pick = screen.getByLabelText(it_('snd.choose', { name: it_('kind.new_zone') })) as HTMLSelectElement;
    expect(pick.value).toBe('');
    expect(pick.options[0]!.textContent).toBe(it_('snd.none'));
    expect(pick.querySelectorAll('option').length).toBeGreaterThanOrEqual(35);
    expect(pick.querySelectorAll('optgroup').length).toBeGreaterThanOrEqual(5);
    fireEvent.change(pick, { target: { value: 'gong' } });
    expect(JSON.parse(localStorage.getItem('aurora-sound-assign') ?? '{}').map.new_zone).toBe('gong');
    expect(useNotify.getState().notify.sound.new_zone).toBe(true);
    fireEvent.change(pick, { target: { value: '' } });
    expect(JSON.parse(localStorage.getItem('aurora-sound-assign') ?? '{}').map.new_zone).toBeNull();
    expect(screen.getAllByRole('button', { name: /^Prova il suono:/ }).length).toBeGreaterThanOrEqual(17);
  });

  it('the Sounds box: assign different sounds, remove them all', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    fireEvent.click(screen.getByRole('button', { name: it_('snd.auto') }));
    const map = JSON.parse(localStorage.getItem('aurora-sound-assign') ?? '{}').map as Record<string, string>;
    expect(new Set(Object.values(map)).size).toBe(Object.keys(map).length);
    fireEvent.click(screen.getByRole('button', { name: it_('snd.clear') }));
    expect(Object.values(JSON.parse(localStorage.getItem('aurora-sound-assign') ?? '{}').map).every((v) => v === null)).toBe(true);
  });

  it('the display choices of the engine tab are real: different background, DX call and grid highlight, sound at the first message', async () => {
    render(<NativeNotifications />);
    const cyan = await screen.findByLabelText(it_('not2.cyan'));
    expect(cyan).toBeDisabled();
    fireEvent.click(screen.getByLabelText(it_('not2.diffBg')));
    expect(useNotifyView.getState().view.differentBackground).toBe(true);
    expect(cyan).toBeEnabled();
    expect(cyan).toBeChecked();
    fireEvent.click(screen.getByLabelText(it_('not2.yellow')));
    expect(useNotifyView.getState().view.diffYellow).toBe(true);
    expect(screen.getByLabelText(it_('not2.hlDxCall'))).toBeChecked();
    fireEvent.click(screen.getByLabelText(it_('not2.hlDxGrid')));
    fireEvent.click(screen.getByLabelText(it_('not2.soundFirst')));
    expect(useNotifyView.getState().view).toMatchObject({ highlightDxGrid: true, beepFirst: true });
  });

  it('an «also a sound» box turns on the sound of both message types of the row', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    const grid = document.querySelector('.jt-grid') as HTMLElement;
    const sounds = within(grid).getAllByLabelText(it_('not2.alsoSound'));
    // di base il paese suona (nuovo e su nuova banda); il clic li spegne tutti e due, un altro li riaccende
    expect(useNotify.getState().notify.sound).toMatchObject({ new_dxcc: true, new_dxcc_band: true });
    fireEvent.click(sounds[2]!);
    expect(useNotify.getState().notify.sound).toMatchObject({ new_dxcc: false, new_dxcc_band: false, new_call: false });
    fireEvent.click(sounds[2]!);
    expect(useNotify.getState().notify.sound).toMatchObject({ new_dxcc: true, new_dxcc_band: true });
  });
});

describe('Notifications table', () => {
  it('is a real table: fixed column headers, one row per kind and «already worked» last', async () => {
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    const table = document.querySelector('.jt-grid') as HTMLElement;
    expect(within(table).getAllByRole('columnheader').map((h) => h.textContent)).toEqual([
      it_('not2.colKind'), it_('not2.colHighlight'), it_('not2.perBand'), it_('not2.perMode'), it_('not2.alsoSound'), it_('not2.colAlert'), it_('not2.perBand'),
    ]);
    const rows = within(table).getAllByRole('row').slice(1);
    expect(rows.map((r) => within(r).getByRole('rowheader').textContent)).toEqual(
      (['not2.n.cqz', 'not2.n.itu', 'not2.n.dxcc', 'not2.n.grid', 'not2.n.px', 'not2.n.call', 'not2.n.worked'] as const).map((k) => it_(k)),
    );
  });

  it('shows the callsign of the station in every preview, K1ABC while it is not known', async () => {
    useStation.setState({ status: null });
    const { unmount } = render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    expect([...document.querySelectorAll('.jt-sample')].every((e) => e.textContent === 'K1ABC')).toBe(true);
    unmount();
    useStation.setState({ status: { de_call: 'IU3ABC' } as StationStatus });
    render(<NativeNotifications />);
    await screen.findByLabelText(it_('not2.cqz'));
    const samples = [...document.querySelectorAll('.jt-sample')];
    expect(samples).toHaveLength(17);
    expect(samples.every((e) => e.textContent === 'IU3ABC')).toBe(true);
    useStation.setState({ status: null });
  });
});

describe('General tab (as in JTDX)', () => {
  it('has only the general sections: the transmission options are in Sequence, the decoding start in Filters, nothing unavailable', async () => {
    render(<NativeGeneral />);
    expect(await screen.findByLabelText(it_('gen2.call'))).toHaveValue('IU3ABC');
    for (const legend of ['gen2.station', 'gen2.logFilter', 'gen2.screen'] as const) expect(screen.getByText(it_(legend))).toBeInTheDocument();
    for (const label of ['gen2.decode52', 'gen2.cwId', 'gen2.watchdog', 'gen2.decStart', 'gen2.bandHopOn'] as const) expect(screen.queryByLabelText(it_(label))).toBeNull();
  });

  it('the transmission options (once in General) are real and sent with Apply', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc());
    render(<NativeTxOptions />);
    expect(await screen.findByLabelText(it_('gen2.watchdog'))).toHaveValue(6);
    fireEvent.change(screen.getByLabelText(it_('gen2.watchdog')), { target: { value: '9' } });
    fireEvent.click(screen.getByLabelText(it_('gen2.qsy')));
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ TxWatchdogTimer: '9', TxQSYAllowed: 'false' }));
  });

  it('the IARU region and the type 2 message generation are real choices, saved with their JTDX names', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc());
    render(<NativeGeneral />);
    const region = await screen.findByLabelText(it_('gen2.region'));
    const type2 = screen.getByLabelText(it_('gen2.type2'));
    expect(region).toBeEnabled();
    expect(type2).toBeEnabled();
    expect(region).toHaveValue('ALL');
    expect(type2).toHaveValue('type_2_msg_3_full');
    expect([...(region as HTMLSelectElement).options].map((o) => o.value)).toEqual(['ALL', 'R1', 'R2', 'R3']);
    expect([...(type2 as HTMLSelectElement).options].map((o) => o.value)).toEqual(['type_2_msg_1_full', 'type_2_msg_3_full', 'type_2_msg_5_only']);
    // in FT8 e FT4 la seconda non cambia niente: la pagina lo dice sotto la voce
    expect(screen.getByText(it_('ens.n.jt_only'))).toBeInTheDocument();
    fireEvent.change(region, { target: { value: 'R1' } });
    fireEvent.change(type2, { target: { value: 'type_2_msg_5_only' } });
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ Region: 'R1', Type2MsgGen: 'type_2_msg_5_only' }));
  });

  it('the grid filter needs the callsign filter; the options are sent with Apply', async () => {
    vi.mocked(api.putEngineSettings).mockResolvedValue(doc());
    render(<NativeGeneral />);
    const useGrid = await screen.findByLabelText(it_('gen2.useGrid'));
    expect(useGrid).toBeDisabled();
    fireEvent.click(screen.getByLabelText(it_('gen2.useCall')));
    expect(useGrid).toBeEnabled();
    fireEvent.click(screen.getByRole('button', { name: it_('ens.apply') }));
    await waitFor(() => expect(api.putEngineSettings).toHaveBeenCalledWith({ callsignLogFiltering: 'true' }));
  });

  it('the screen options are real and change the display preferences at once', async () => {
    render(<NativeGeneral />);
    fireEvent.click(await screen.findByLabelText(it_('gen2.blank')));
    fireEvent.click(screen.getByLabelText(it_('gen2.azimuth')));
    fireEvent.click(screen.getByLabelText(it_('gen2.showTx')));
    fireEvent.click(screen.getByLabelText(it_('gen2.gapThin')));
    expect(usePrefs.getState().prefs).toMatchObject({ insertBlank: false, showAzimuth: true, showTx: false, gapStyle: 'thin' });
  });
});
