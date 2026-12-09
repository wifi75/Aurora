import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import type { ReactNode } from 'react';
import { act, fireEvent, render, screen, waitFor, within } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { RadioDisplayHeader } from './RadioDisplayHeader';
import { RadioDisplay } from './RadioDisplay';
import { DEMO_MODEL, RADIO_DISPLAY_STYLES, useRadioDisplay, type DisplayModel } from '../../lib/radioDisplay';
import { useStation } from '../../state/station';
import { RadioDisplayPicker } from '../../settings/RadioDisplayPicker';
import { useLang } from '../../i18n';
import { getCat } from '../../api/client';

vi.mock('../../api/client', async (orig) => ({ ...(await orig<typeof import('../../api/client')>()), getCat: vi.fn() }));

// il display esteso chiede lo stato della radio: serve il client delle richieste
const wrapper = ({ children }: { children: ReactNode }) => <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>{children}</QueryClientProvider>;

const NO_METERS: DisplayModel = { ...DEMO_MODEL, meters: null };
const UNKNOWN: DisplayModel = { ...DEMO_MODEL, dialHz: 0, meters: null };

beforeEach(() => {
  // jsdom parte con 1024 px: sotto la soglia dello schermo stretto, dove la testata mostra la riga compatta invece del display
  Object.defineProperty(window, 'innerWidth', { configurable: true, writable: true, value: 1600 });
  localStorage.clear();
  useRadioDisplay.setState({ pref: { style: 'fluorescent', hidden: false, layout: 'single', wheel: false } });
  useStation.getState().reset();
});

afterEach(() => vi.useRealTimers());

describe('RadioDisplay', () => {
  it.each(RADIO_DISPLAY_STYLES)('draws the %s style at both sizes with a text alternative', (style) => {
    for (const size of ['mini', 'full'] as const) {
      const { container, unmount } = render(<RadioDisplay model={DEMO_MODEL} style={style} size={size} />);
      // i display disegnati sono un svg, quelli nuovi (estesi e quasi quadrati) un riquadro: tutti hanno il ruolo immagine e il testo alternativo
      const shown = container.querySelector('[role="img"]');
      expect(shown).not.toBeNull();
      expect(shown?.getAttribute('aria-label')).toContain('21.074.00');
      expect(shown?.getAttribute('aria-label')).toContain('S7');
      if (shown?.tagName.toLowerCase() === 'svg') expect(shown.getAttribute('viewBox')).toBeTruthy();
      unmount();
    }
  });

  it.each(RADIO_DISPLAY_STYLES)('marks the estimated S-meter in the %s style, in the drawing and in the text alternative', (style) => {
    const model = { ...DEMO_MODEL, meters: { s_points: 6, s_over_db: 0, estimated: true } };
    const { container } = render(<RadioDisplay model={model} style={style} size="full" />);
    expect(screen.getByRole('img').getAttribute('aria-label')).toContain("S-meter stimato dall'audio S6");
    // il pannello FT-2000 non scrive la lettura numerica: davanti alla barra c'e' solo la tilde
    expect(container.textContent).toContain(style === 'ft2000' || style === 'ft2000p' ? '~' : '~S6');
  });

  it('shows no estimate mark with the real meters of the radio', () => {
    const { container } = render(<RadioDisplay model={DEMO_MODEL} style="analog" size="full" />);
    expect(container.textContent).not.toContain('~S');
    expect(screen.getByRole('img').getAttribute('aria-label')).not.toContain('stimato');
  });

  it('says the meters are not available instead of inventing them', () => {
    render(<RadioDisplay model={NO_METERS} style="analog" />);
    expect(screen.getByRole('img').getAttribute('aria-label')).toContain('strumenti non disponibili');
    expect(screen.getByRole('img').getAttribute('aria-label')).not.toContain('S-meter');
  });

  it.each(RADIO_DISPLAY_STYLES)('shows dashes and the no-radio message in the %s style', (style) => {
    for (const size of ['mini', 'full'] as const) {
      const { container, unmount } = render(<RadioDisplay model={UNKNOWN} style={style} size={size} />);
      expect(screen.getByRole('img')).toHaveAttribute('aria-label', 'Radio non risponde');
      // i pannelli FT-2000 e IC-7610 non scrivono piu' la frase sopra gli strumenti: a radio spenta c'e' la scritta grande al centro (CSS)
      // il disegno piccolo non ripete la frase (la scritta grande a radio spenta e' CSS, a misura del display)
      if (style !== 'ft2000' && style !== 'ft2000p' && style !== 'ic7610' && size === 'full') expect(container.textContent).toContain('Radio non risponde');
      unmount();
    }
  });

  it('follows the language for the alternative text', () => {
    useLang.setState({ lang: 'en' });
    render(<RadioDisplay model={DEMO_MODEL} style="led" />);
    expect(screen.getByRole('img').getAttribute('aria-label')).toContain('Frequency 21.074.00 MHz');
  });

  it('writes the second VFO small under the main frequency in the compact display, only when it is known', () => {
    const { container, rerender } = render(<RadioDisplay model={DEMO_MODEL} style="fluorescent" size="mini" vfoB="14.084.30 USB" />);
    expect([...container.querySelectorAll('text')].some((n) => (n.textContent ?? '').includes('VFOB 14.084.30 USB'))).toBe(true);
    rerender(<RadioDisplay model={DEMO_MODEL} style="fluorescent" size="mini" />);
    expect([...container.querySelectorAll('text')].some((n) => (n.textContent ?? '').startsWith('VFOB'))).toBe(false);
  });

  it('lights TX instead of RX while transmitting', () => {
    const { container } = render(<RadioDisplay model={{ ...DEMO_MODEL, transmitting: true }} style="fluorescent" size="mini" />);
    expect(screen.getByRole('img').getAttribute('aria-label')).toContain('trasmissione');
    const groups = [...container.querySelectorAll('g[opacity]')];
    const rx = groups.find((g) => g.querySelector('text')?.textContent === 'RX');
    const tx = groups.find((g) => g.querySelector('text')?.textContent === 'TX');
    expect(rx?.getAttribute('opacity')).toBe('0.22');
    expect(tx?.getAttribute('opacity')).toBe('1');
  });
});

describe('RadioDisplayPicker', () => {
  it('offers every style with a preview each and saves the choice', () => {
    render(<RadioDisplayPicker />, { wrapper });
    const radios = within(screen.getByRole('radiogroup', { name: 'Stile del display della radio' })).getAllByRole('radio');
    expect(radios).toHaveLength(RADIO_DISPLAY_STYLES.length);
    expect(screen.getAllByRole('img')).toHaveLength(RADIO_DISPLAY_STYLES.length);
    expect(screen.getByRole('radio', { name: 'Fluorescente Yaesu' })).toBeChecked();
    fireEvent.click(screen.getByRole('radio', { name: 'LCD ambra Kenwood' }));
    expect(useRadioDisplay.getState().pref.style).toBe('amber');
    expect(JSON.parse(localStorage.getItem('aurora-radio-display') ?? '{}')).toEqual({ style: 'amber', hidden: false, layout: 'single', wheel: false });
  });

  it('hides the display and remembers the style', () => {
    render(<RadioDisplayPicker />, { wrapper });
    fireEvent.click(screen.getByRole('radio', { name: 'LED rosso' }));
    fireEvent.click(screen.getByRole('checkbox', { name: 'Nascondi il display' }));
    expect(useRadioDisplay.getState().pref).toEqual({ style: 'led', hidden: true, layout: 'single', wheel: false });
    expect(JSON.parse(localStorage.getItem('aurora-radio-display') ?? '{}')).toEqual({ style: 'led', hidden: true, layout: 'single', wheel: false });
  });
});

describe('RadioDisplayHeader', () => {
  const status = { dial_hz: 21_074_000, mode: 'FT8', tx_enabled: false, transmitting: false, decoding: true, de_call: 'AA1AA', de_grid: 'FN42', meters: { s_points: 4 } };

  it('shows the compact display from the station status and nothing when hidden', () => {
    act(() => useStation.setState({ status }));
    const { container, rerender } = render(<RadioDisplayHeader />, { wrapper });
    expect(container.querySelector('svg')?.getAttribute('viewBox')).toBe('0 0 306 52');
    act(() => useRadioDisplay.getState().set({ hidden: true }));
    rerender(<RadioDisplayHeader />);
    expect(container).toBeEmptyDOMElement();
  });

  it('opens a larger copy when the mouse rests on it and closes it when the mouse leaves', () => {
    vi.useFakeTimers();
    act(() => useStation.setState({ status }));
    const { container } = render(<RadioDisplayHeader />, { wrapper });
    const root = container.querySelector('.rd-zoom-host') as HTMLElement;
    expect(screen.queryByRole('group', { name: 'Display della radio ingrandito' })).toBeNull();
    fireEvent.mouseEnter(root);
    act(() => void vi.advanceTimersByTime(300));
    expect(screen.getByRole('group', { name: 'Display della radio ingrandito' })).toBeInTheDocument();
    fireEvent.mouseLeave(root);
    act(() => void vi.advanceTimersByTime(400));
    expect(screen.queryByRole('group', { name: 'Display della radio ingrandito' })).toBeNull();
  });

  it('shows the single FT-2000 panel with clickable indicators in place of the two blocks', () => {
    act(() => useStation.setState({ status }));
    act(() => useRadioDisplay.getState().set({ style: 'ft2000' }));
    const { container } = render(<RadioDisplayHeader />, { wrapper });
    // un solo frontalino (le altre svg sono le icone della testata, come il menu per spostare il display)
    expect(container.querySelectorAll('svg[viewBox="0 0 504 66"]')).toHaveLength(1);
    expect(container.querySelector('.rx-extras')).toBeNull();
    expect(container.textContent).toContain('VFO-A');
  });

  it('draws the IC-7610 panel with the demo data of the radio', () => {
    const { container } = render(<RadioDisplay model={DEMO_MODEL} style="ic7610" />);
    expect(container.textContent).toContain('MAIN');
    expect(container.textContent).toContain('21.076.50');
    expect(container.textContent).not.toContain('BW');
  });

  // sotto il display restano solo il secondo VFO (se la radio lo da') e il tasto TUNE: niente riquadro PWR + SPLIT ne' fila di indicatori
  it.each(RADIO_DISPLAY_STYLES)('shows no PWR + SPLIT box and only the TUNE button in the %s style', async (style) => {
    const cat = { config: { backend: 'omnirig', model: 0 }, status: { state: 'connected', rig: { split: true, extras: { tuner: true, preamp_db: 10, agc: 2, power_set: 1 } } } };
    vi.mocked(getCat).mockResolvedValue(cat as never);
    act(() => useStation.setState({ status }));
    act(() => useRadioDisplay.getState().set({ style }));
    render(<RadioDisplayHeader />, { wrapper });
    await waitFor(() => expect(document.querySelector('.rd-face-row, .rd-duo, .rd-header')).not.toBeNull());
    expect(document.querySelector('.rd-pwrsplit')).toBeNull();
    expect(document.querySelector('.rd-split-btn')).toBeNull();
    const chips = Array.from(document.querySelectorAll('.rx-chip')).map((c) => c.textContent);
    expect(chips.every((c) => c === 'TUNE')).toBe(true);
  });
});
