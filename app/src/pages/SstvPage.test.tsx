import type React from 'react';
import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { act, fireEvent, render, screen, within } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { SstvSnapshot } from '../api/client';

vi.mock('../api/client', () => ({
  getSstv: vi.fn(),
  getSstvImages: vi.fn(() => Promise.resolve([])),
  getSstvImageBlob: vi.fn(),
  getSstvCurrentBlob: vi.fn(() => Promise.reject(new Error('none'))),
  sstvCurrentCleanUrl: vi.fn((order: number, smooth: number, v: number) => `/api/v1/sstv/rx/current/clean?order=${order}&smooth=${smooth}&v=${v}`),
  getCallsign: vi.fn(),
  postFrequency: vi.fn(() => Promise.resolve()),
  sstvRx: vi.fn(() => Promise.resolve()),
  sstvRxPage: vi.fn(() => Promise.resolve()),
  sstvCleanLive: vi.fn(() => Promise.resolve()),
  sstvForce: vi.fn(() => Promise.resolve()),
  sstvTune: vi.fn(() => Promise.resolve()),
  addLogQso: vi.fn(() => Promise.resolve()),
}));
// il compositore e le cronologie non servono qui: si guarda la disposizione della ricezione
vi.mock('../components/sstv/Composer', () => ({ Composer: ({ tuning }: { tuning?: React.ReactNode }) => <div data-testid="composer">{tuning}</div> }));
vi.mock('../components/sstv/History', () => ({ History: () => <div data-testid="history" /> }));
vi.mock('../components/FreqPicker', () => ({ FreqPicker: () => null }));
vi.mock('../lib/settingsWindow', () => ({ openSettingsWindow: vi.fn() }));
import { addLogQso, getCallsign, getSstv, sstvCleanLive, sstvForce, sstvRx, sstvTune, type CallsignInfo } from '../api/client';
import { emitSstv, markToneOnly } from '../lib/sstvBus';
import { openSettingsWindow } from '../lib/settingsWindow';
import { usePrefs } from '../lib/prefs';
import { spectrumListenerCount } from '../lib/spectrumFeed';
import { useStation } from '../state/station';
import { SstvPage } from './SstvPage';

const SNAP: SstvSnapshot = {
  rx: { listening: true, receiving: false, mode: null, width: 320, height: 256, rows: 0, sync: 0, offset_hz: 0, level_db: -40, last_image: null },
  tx: { state: 'idle', mode: null, progress: 0, elapsed_s: 0, total_s: 0, message: null },
  settings: { default_mode: 'm1', auto_save: true, save_tx: false, auto_receive: false, lock_mode: null, folder: '', tx_folder: '', rx_offset_hz: 0, tx_offset_hz: 0, slant_ppm: 0 },
  folder: 'C:\\Aurora\\history',
  can_transmit: true,
  modes: [{ id: 'm1', name: 'Martin 1', width: 320, height: 256, vis: 44, seconds: 114, color: 'rgb' }],
};

function page() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <SstvPage />
    </QueryClientProvider>,
  );
}

beforeEach(() => {
  localStorage.clear();
  usePrefs.getState().reset();
  vi.mocked(getSstv).mockReset().mockResolvedValue(SNAP);
  vi.mocked(openSettingsWindow).mockReset();
  vi.mocked(addLogQso).mockReset().mockResolvedValue(undefined as never);
  vi.mocked(getCallsign).mockReset().mockResolvedValue({ call: '', dxcc: null, person: null, lookup: 'off', subscriber: null, message: null });
  // jsdom non disegna: niente contesto 2D (e niente avvisi «not implemented»)
  vi.spyOn(HTMLCanvasElement.prototype, 'getContext').mockReturnValue(null);
});

describe('SstvPage, ricezione', () => {
  it('puts the tuning box under the picture, in its own movable frame, and the small log in the right column under the mode card', async () => {
    const { container, unmount } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const rx = container.querySelector('.sstv-rx');
    expect(rx).toHaveClass('sstv-rx--log');
    // il menu laterale (aside) e il contenuto sono fratelli: il menu e' prima, il visore dentro il contenuto
    const menu = container.querySelector('aside.sstv-menu');
    expect(menu).not.toBeNull();
    expect(menu?.parentElement).toBe(container.querySelector('.sstv-layout'));
    expect((menu as Element).compareDocumentPosition(rx as Element) & Node.DOCUMENT_POSITION_FOLLOWING).toBeTruthy();
    // il riquadro di sintonia sta nella colonna del visore, sotto lo schermo e sopra la riga di stato, in un riquadro spostabile suo
    const stage = rx?.querySelector(':scope > .sstv-stage');
    const tuning = within(rx as HTMLElement).getByTestId('sstv-tuning');
    expect(stage?.contains(tuning)).toBe(true);
    const imgBox = stage?.querySelector(':scope > .sstv-movable--img');
    const tuneBox = stage?.querySelector(':scope > .sstv-movable--tune');
    expect(imgBox?.querySelector('.sstv-screen')).not.toBeNull();
    expect(tuneBox?.contains(tuning)).toBe(true);
    expect(imgBox?.compareDocumentPosition(tuneBox as Element)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    const bar = stage?.querySelector(':scope > .sstv-statusbar');
    expect(tuneBox?.compareDocumentPosition(bar as Element)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    // entrambi i riquadri hanno la striscia per spostarli e il bordo per allargarli
    for (const box of [imgBox, tuneBox]) {
      expect(box?.querySelector('.sstv-grip')).not.toBeNull();
      expect(box?.querySelector('.sstv-rs')).not.toBeNull();
    }
    // niente piu' spettro verde ne' riquadro «Rx 1200»
    expect(screen.queryByTestId('sstv-spectrum')).toBeNull();
    expect(screen.queryByText('Rx 1200')).toBeNull();
    // niente cascata in ricezione (lo spettro con la cascata c'e' solo in trasmissione)
    expect(container.querySelector('.digi-wf')).toBeNull();
    // la colonna di destra: scheda del modo e subito sotto il log, dopo il visore
    const aside = rx?.querySelector(':scope > .sstv-rx-aside');
    expect(aside).not.toBeNull();
    expect(stage?.compareDocumentPosition(aside as Element)).toBe(Node.DOCUMENT_POSITION_FOLLOWING);
    const log = screen.getByRole('region', { name: 'Log QSO' });
    expect(log.parentElement).toBe(aside);
    expect(log.previousElementSibling).toHaveClass('sstv-side');
    expect(log.previousElementSibling?.parentElement).toBe(aside);
    for (const name of ['Nominativo', 'Inviato', 'Ricevuto', 'Nome', 'QTH', 'Locatore', 'Note']) expect(within(log).getByLabelText(name)).toBeInTheDocument();
    expect(within(log).getByRole('button', { name: 'Metti a log' })).toBeInTheDocument();
    expect(within(log).getByRole('button', { name: 'Pulisci' })).toBeInTheDocument();
    // lo spettro dell'audio non serve piu' a questa pagina: nessun ascoltatore
    expect(spectrumListenerCount()).toBe(0);
    unmount();
  });

  it('has the State box in the small log, in capitals, and logs it', async () => {
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const log = screen.getByRole('region', { name: 'Log QSO' });
    fireEvent.change(within(log).getByLabelText('Nominativo'), { target: { value: 'K1ABC' } });
    const state = within(log).getByLabelText('Stato (USA)');
    fireEvent.change(state, { target: { value: 'o-h' } });
    expect(state).toHaveValue('OH');
    // senza CAT (frequenza 0) la banda si sceglie a mano: senza banda non si salva
    fireEvent.click(within(log).getByRole('button', { name: 'Metti a log' }));
    expect(vi.mocked(addLogQso)).not.toHaveBeenCalled();
    fireEvent.change(within(log).getByLabelText('Banda'), { target: { value: '20m' } });
    fireEvent.click(within(log).getByRole('button', { name: 'Metti a log' }));
    await vi.waitFor(() => expect(vi.mocked(addLogQso)).toHaveBeenCalled());
    expect(vi.mocked(addLogQso).mock.calls.at(-1)?.[0]).toMatchObject({ call: 'K1ABC', state: 'OH', mode: 'SSTV', band: '20m', freq_hz: 0 });
  });

  it('logs the frequency of the moment the callsign arrived, not the one at save time', async () => {
    act(() => useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 14_230_000 } as never }));
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const log = screen.getByRole('region', { name: 'Log QSO' });
    fireEvent.change(within(log).getByLabelText('Nominativo'), { target: { value: 'K1ABC' } });
    act(() => useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 7_165_000 } as never }));
    fireEvent.click(within(log).getByRole('button', { name: 'Metti a log' }));
    await vi.waitFor(() => expect(vi.mocked(addLogQso)).toHaveBeenCalled());
    expect(vi.mocked(addLogQso).mock.calls.at(-1)?.[0]).toMatchObject({ band: '20m', freq_hz: 14_230_000 });
    act(() => useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 0 } as never }));
  });

  it('keeps only the operating controls in the side menu; the settings are behind the gear', async () => {
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const menu = screen.getByRole('complementary', { name: 'SSTV' });
    // Trasmetti | Ricevi sono due schede in cima al menu; si parte da Ricevi
    const tx = within(menu).getByRole('tab', { name: 'Trasmetti' });
    const rxTab = within(menu).getByRole('tab', { name: 'Ricevi' });
    expect(rxTab).toHaveAttribute('aria-selected', 'true');
    expect(tx).toHaveAttribute('aria-selected', 'false');
    // i gruppi del menu in Ricevi: Frequenza, Modo (con «Ricevi ora») e Vista; il gruppo dell'invio non c'e'
    for (const name of ['Frequenza', 'Modo', 'Vista']) expect(within(menu).getByRole('region', { name })).toBeInTheDocument();
    expect(within(menu).queryByRole('region', { name: 'Invio' })).toBeNull();
    const force = within(within(menu).getByRole('region', { name: 'Modo' })).getByRole('button', { name: 'Ricevi ora' });
    const view = within(menu).getByRole('region', { name: 'Vista' });
    for (const name of ['Originale', 'Pulita', 'Dimensione reale', 'Ripristina disposizione']) expect(within(view).getByRole('button', { name })).toBeInTheDocument();
    // «Scarta immagine» sta nella scheda della ricezione, spento finche' non arriva un'immagine
    expect(screen.getByRole('button', { name: 'Scarta immagine' })).toBeDisabled();
    // l'ascolto e' sempre acceso: niente interruttore, e nessuna impostazione sulla pagina
    expect(screen.queryByRole('button', { name: 'Ferma ascolto' })).toBeNull();
    expect(screen.queryByLabelText('Ingrandimento morbido')).toBeNull();
    expect(screen.queryByText('Impostazioni SSTV', { selector: 'summary' })).toBeNull();
    expect(screen.queryByText('Cartella delle immagini')).toBeNull();
    // «Ricevi ora» forza il modo scelto
    fireEvent.click(force);
    await vi.waitFor(() => expect(sstvForce).toHaveBeenCalledWith('m1'));
    // la rotella e' l'ultimo pulsante del menu e apre le impostazioni sulle schede SSTV
    fireEvent.click(within(menu).getByRole('button', { name: 'Impostazioni SSTV' }));
    expect(openSettingsWindow).toHaveBeenCalledWith('sstv');
    // passando a Trasmetti il menu cambia gruppo (Invio al posto di Vista) e la ricezione si nasconde senza smontarsi
    fireEvent.click(tx);
    expect(tx).toHaveAttribute('aria-selected', 'true');
    expect(within(menu).getByRole('region', { name: 'Invio' })).toBeInTheDocument();
    expect(within(menu).queryByRole('region', { name: 'Vista' })).toBeNull();
    expect(screen.getByTestId('composer')).toBeVisible();
    // Trasmetti ha la stessa disposizione di Ricevi (#189): al compositore arriva la stessa striscia di sintonia
    expect(within(screen.getByTestId('composer')).getByTestId('sstv-tuning')).toBeInTheDocument();
    expect(screen.queryByRole('button', { name: 'Scarta immagine' })).toBeNull();
    fireEvent.click(within(menu).getByRole('tab', { name: 'Ricevi' }));
    expect(within(menu).getByRole('region', { name: 'Vista' })).toBeInTheDocument();
  });

  it('lets the operator discard the picture being received', async () => {
    vi.mocked(sstvRx).mockClear();
    vi.mocked(getSstv).mockResolvedValue({ ...SNAP, rx: { ...SNAP.rx, receiving: true, rows: 40 } });
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const discard = await screen.findByRole('button', { name: 'Scarta immagine' });
    await vi.waitFor(() => expect(discard).toBeEnabled());
    fireEvent.click(discard);
    await vi.waitFor(() => expect(vi.mocked(sstvRx)).toHaveBeenCalledWith('cancel'));
  });

  it('shows the AFC estimate in the tuning readout of the reception card', async () => {
    vi.mocked(getSstv).mockResolvedValue({ ...SNAP, rx: { ...SNAP.rx, rows: 40, offset_hz: 35 } });
    const { container } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    // la scheda della ricezione dice di quanto il segnale e' fuori sintonia, col segno (il vecchio avviso «Sposta il VFO» non c'e' piu')
    const readouts = container.querySelector('.sstv-readouts') as HTMLElement;
    const row = within(readouts).getByText('Sintonia').closest('div') as HTMLElement;
    await vi.waitFor(() => expect(row).toHaveTextContent('+35 Hz'));
    // il riquadro di sintonia resta in automatico (AFC) finche' non si corregge a mano
    expect(within(container.querySelector('.sstv-rx') as HTMLElement).getByTestId('sstv-tuning')).toHaveTextContent('Auto (AFC)');
  });

  it('shows no tuning estimate while nothing is being received', async () => {
    const { container } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const row = within(container.querySelector('.sstv-readouts') as HTMLElement).getByText('Sintonia').closest('div') as HTMLElement;
    expect(row).toHaveTextContent('—');
    expect(row).not.toHaveTextContent('Hz');
  });

  it('resets the manual tuning when the radio goes to another frequency', async () => {
    vi.mocked(getSstv).mockResolvedValue({ ...SNAP, rx: { ...SNAP.rx, tune_hz: 50 } });
    vi.mocked(sstvTune).mockClear();
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const { useStation } = await import('../state/station');
    act(() => useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 14_230_000 } as never }));
    act(() => useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 14_233_000 } as never }));
    expect(sstvTune).toHaveBeenCalledWith(0);
  });

  it('dopo la trasmissione si torna alla ricezione, ma dopo il solo tono del ripetitore si resta in trasmissione (#235)', async () => {
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const txTab = screen.getByRole('tab', { name: 'Trasmetti' });
    const rxTab = screen.getByRole('tab', { name: 'Ricevi' });
    fireEvent.click(txTab);
    expect(txTab).toHaveAttribute('aria-selected', 'true');
    markToneOnly();
    act(() => emitSstv({ type: 'sstv', kind: 'tx', state: 'done' } as never));
    expect(txTab).toHaveAttribute('aria-selected', 'true');
    // una trasmissione vera (immagine) riporta alla ricezione
    act(() => emitSstv({ type: 'sstv', kind: 'tx', state: 'done' } as never));
    expect(rxTab).toHaveAttribute('aria-selected', 'true');
  });

  it('shows the FSK ID callsign next to the picture and puts it in the log', async () => {
    vi.mocked(getCallsign).mockResolvedValue({ call: 'IU3ABC', dxcc: null, person: null, lookup: 'off', subscriber: null, message: null });
    const { container } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    act(() => emitSstv({ type: 'sstv', kind: 'rx_fskid', call: 'IU3ABC', image_id: 'x' }));
    expect(container.querySelector('.sstv-fskid')).toHaveTextContent('IU3ABC');
    expect(container.querySelector('.sstv-fskid-text')).toHaveTextContent('IU3ABC');
    const log = screen.getByRole('region', { name: 'Log QSO' });
    expect(within(log).getByLabelText('Nominativo')).toHaveValue('IU3ABC');
    // un nominativo scritto a mano non lo copre l'FSK ID dell'immagine dopo
    fireEvent.change(within(log).getByLabelText('Nominativo'), { target: { value: 'IU3XYZ' } });
    act(() => emitSstv({ type: 'sstv', kind: 'rx_fskid', call: 'IU3DEF' }));
    expect(within(log).getByLabelText('Nominativo')).toHaveValue('IU3XYZ');
    // un'immagine nuova toglie il nominativo di quella di prima
    act(() => emitSstv({ type: 'sstv', kind: 'rx_start', mode: 'm1', width: 320, height: 256, message: 'sync' }));
    expect(container.querySelector('.sstv-fskid')).toBeNull();
    // il modo e come e' stato riconosciuto (qui dal ritmo delle righe, senza VIS) stanno nella riga di stato; l'FSK ID della scheda torna vuoto
    const status = screen.getByRole('status');
    expect(within(status).getByText('Martin 1')).toBeInTheDocument();
    expect(within(status).getByTitle('dal ritmo delle righe (senza VIS)')).toHaveTextContent('Martin 1');
    expect(container.querySelector('.sstv-fskid-text')).toHaveTextContent('—');
  });

  it('looks the callsign up and fills name, QTH and locator without touching what was typed', async () => {
    const info: CallsignInfo = {
      call: 'IU3ABC',
      dxcc: { country: 'Italy', continent: 'EU', prefix: 'I', cq_zone: 15, itu_zone: 28 },
      person: { fname: 'Mario', name: 'Rossi', city: 'Padova', country: 'Italy', grid: 'IO91wm', source: 'QRZ.com' },
      lookup: 'found',
      subscriber: true,
      message: null,
    };
    vi.mocked(getCallsign).mockReset().mockResolvedValue(info);
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    const log = screen.getByRole('region', { name: 'Log QSO' });
    fireEvent.change(within(log).getByLabelText('Nome'), { target: { value: 'Mario Rossi' } });
    fireEvent.change(within(log).getByLabelText('Nominativo'), { target: { value: 'iu3abc' } });
    await screen.findByText('Italy · Dati da QRZ.com', {}, { timeout: 2000 });
    expect(getCallsign).toHaveBeenCalledWith('IU3ABC');
    expect(within(log).getByLabelText('Nome')).toHaveValue('Mario Rossi');
    expect(within(log).getByLabelText('QTH')).toHaveValue('Padova');
    expect(within(log).getByLabelText('Locatore')).toHaveValue('IO91wm');
  });

  it('keeps listening while the page is open, unless the operator stops it', async () => {
    vi.mocked(sstvRx).mockClear();
    vi.mocked(getSstv).mockResolvedValue({ ...SNAP, rx: { ...SNAP.rx, listening: false } });
    page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    // l'accensione dell'apertura e quella che rimedia allo stato «spento»
    await vi.waitFor(() => expect(vi.mocked(sstvRx).mock.calls.filter((c) => c[0] === 'start').length).toBeGreaterThanOrEqual(2));
  });

  it('shows the picture being received cleaned from noise on request', async () => {
    vi.mocked(getSstv).mockResolvedValue({ ...SNAP, rx: { ...SNAP.rx, rows: 120, receiving: true } });
    const { container } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    expect(container.querySelector('.sstv-canvas--clean')).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Pulita' }));
    // la pulita non si scarica piu' a intervalli: la pagina la chiede al core, che spinge le righe pulite man mano
    expect(container.querySelector('canvas.sstv-canvas--clean')).not.toBeNull();
    await vi.waitFor(() => expect(vi.mocked(sstvCleanLive)).toHaveBeenCalledWith(expect.any(String), 3, 0.4, true));
    expect(screen.getByText('Ordine 3')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Originale' }));
    expect(container.querySelector('.sstv-canvas--clean')).toBeNull();
    await vi.waitFor(() => expect(vi.mocked(sstvCleanLive)).toHaveBeenCalledWith(expect.any(String), 3, 0.4, false));
  });

  it('shows the picture smoothed when the setting is on', async () => {
    const { container } = page();
    await screen.findByText(/^Martin 1\s+1:54$/);
    expect(container.querySelector('.sstv-canvas')).toHaveClass('sstv-canvas--crisp');
    act(() => usePrefs.getState().set({ sstvSmooth: true }));
    expect(container.querySelector('.sstv-canvas')).not.toHaveClass('sstv-canvas--crisp');
  });
});
