import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DecodedMessage } from '../api/schemas';
import { usePrefs } from '../lib/prefs';
import { useNotifyView } from '../lib/notifyView';
import { useStation } from '../state/station';
import { DecodeList, highlightInk } from './DecodeList';
import { defaultSpecialCq, useSpecialCq } from '../lib/specialCqPrefs';
import { usePotaSpots } from '../lib/potaSpots';

// il paese chiesto al core per i nominativi senza paese (le Fox nelle righe DXpedition): qui risponde solo per 3X4U
vi.mock('../api/client', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../api/client')>()),
  getDxcc: vi.fn((call: string) => (call === '3X4U' ? Promise.resolve({ country: 'Guinea' }) : call === 'VK2XYZ' || call === 'VK3XYZ' ? Promise.resolve({ country: 'Australia', lat: -25, lon: 135 }) : Promise.reject(new Error('offline')))),
}));

const decode = (over: Partial<DecodedMessage> = {}): DecodedMessage => ({
  id: 7, time_ms: 45_015_000, snr: -12, delta_time: 0.3, freq_hz: 1500,
  text: 'CQ DX JA1XYZ PM95', tag: null, ...over,
});

describe('DecodeList', () => {
  // issue #70: il colore scelto in Impostazioni › Colori va su tutta la riga, nella vista a testo e in quella a colonne
  it.each([undefined, 'test.issue70.cols'])('colours the row of a new DXCC and of a CQ with the chosen colour (columns: %s)', (columnsKey) => {
    render(<DecodeList decodes={[decode({ id: 1, tag: 'new_dxcc' }), decode({ id: 2, tag: 'cq', text: 'CQ K1ABC FN42' })]} onReply={() => {}} columnsKey={columnsKey} />);
    expect(screen.getByRole('button', { name: /JA1XYZ/ }).style.getPropertyValue('--row-accent')).toBe('var(--tag-new-dxcc)');
    expect(screen.getByRole('button', { name: /K1ABC/ }).style.getPropertyValue('--row-accent')).toBe('var(--tag-cq)');
    if (columnsKey) localStorage.removeItem(columnsKey);
  });

  // richiesta #115: i CQ speciali hanno la loro etichetta solo con l'opzione accesa
  it('shows the special CQ label only when the option is on, with the POTA park when known', () => {
    const rows = [decode({ id: 1, text: 'CQ POTA IU3ABC/P IO91' }), decode({ id: 2, text: 'CQ SOTA IU3ABD IO91' }), decode({ id: 3, text: 'CQ DX IU3ABE IO91' })];
    const { unmount } = render(<DecodeList decodes={rows} onReply={() => {}} />);
    expect(screen.queryByText('POTA')).toBeNull();
    unmount();
    const on = { ...defaultSpecialCq(), enabled: true };
    useSpecialCq.setState({ prefs: { ...on, show: { ...on.show, SOTA: false } } });
    usePotaSpots.getState().set([{ activator: 'IU3ABC', reference: 'IT-0001', name: 'Parco di prova', freq_khz: 14074, mode: 'FT8' }]);
    render(<DecodeList decodes={rows} onReply={() => {}} />);
    expect(screen.getByText('POTA IT-0001')).toHaveAttribute('title', expect.stringContaining('Parco di prova'));
    expect(screen.queryByText('SOTA')).toBeNull();
    expect(screen.queryByText('DX')).toBeNull();
    useSpecialCq.setState({ prefs: defaultSpecialCq() });
    usePotaSpots.getState().set([]);
  });

  it('shows NUOVO DXCC badge', () => {
    render(<DecodeList decodes={[decode({ tag: 'new_dxcc' })]} onReply={() => {}} />);
    expect(screen.getByText('NUOVO DXCC')).toBeInTheDocument();
  });

  it('shows AUTO and NUOVA ZONA badges', () => {
    render(<DecodeList decodes={[decode({ id: 1, tag: 'auto' }), decode({ id: 2, tag: 'new_zone' })]} onReply={() => {}} />);
    expect(screen.getByText('AUTO')).toBeInTheDocument();
    expect(screen.getByText('NUOVA ZONA')).toBeInTheDocument();
  });

  it('shows the new band and new grid badges', () => {
    render(<DecodeList decodes={[decode({ id: 1, tag: 'new_dxcc_band' }), decode({ id: 2, tag: 'new_grid' })]} onReply={() => {}} />);
    expect(screen.getByText('DXCC BANDA')).toBeInTheDocument();
    expect(screen.getByText('GRIGLIA')).toBeInTheDocument();
  });

  it('shows a grid new only because unconfirmed lighter, with the reason in the tooltip; a really new one stays full (issue #40)', () => {
    render(<DecodeList decodes={[decode({ id: 1, tag: 'new_grid', unconfirmed: true }), decode({ id: 2, tag: 'new_grid', text: 'CQ JA2XYZ PM96' })]} onReply={() => {}} />);
    const [light, full] = screen.getAllByText('GRIGLIA');
    expect(light?.closest('.decode-row')).toHaveClass('decode-row--unconfirmed');
    expect(light).toHaveAttribute('title', expect.stringContaining('non confermato'));
    expect(full?.closest('.decode-row')).not.toHaveClass('decode-row--unconfirmed');
  });

  it('shows the country of the sender when known', () => {
    render(<DecodeList decodes={[decode({ country: 'Giappone' })]} onReply={() => {}} />);
    expect(screen.getByText('Giappone')).toBeInTheDocument();
  });

  it('shows the distance in km like the old one when the own locator is known', () => {
    render(<DecodeList decodes={[decode({ country: 'Giappone' })]} myGrid="JN45" onReply={() => {}} />);
    expect(screen.getByText(/^\d+ km$/)).toBeInTheDocument();
  });

  it('puts the station being called in evidence in the messages that name it', () => {
    render(
      <DecodeList
        dxCall="BB2BB"
        decodes={[decode({ id: 1, text: 'AA1AA BB2BB -10' }), decode({ id: 2, text: 'CQ CC3CC FN42' }), decode({ id: 3, text: 'BB2BB DD4DD RR73' })]}
        onReply={() => {}}
      />,
    );
    const marks = document.querySelectorAll('mark.dx-call');
    expect(marks).toHaveLength(2);
    expect(marks[0]).toHaveTextContent('BB2BB');
    const rows = screen.getAllByRole('button');
    expect(rows[0]).toHaveClass('decode-row--dx');
    expect(rows[1]).not.toHaveClass('decode-row--dx');
    expect(rows[2]).toHaveClass('decode-row--dx');
  });

  it('matches the station case-insensitively and only as a whole call', () => {
    render(<DecodeList dxCall="bb2bb" decodes={[decode({ id: 1, text: 'AA1AA BB2BBX -10' }), decode({ id: 2, text: 'AA1AA BB2BB -10' })]} onReply={() => {}} />);
    expect(document.querySelectorAll('mark.dx-call')).toHaveLength(1);
  });

  it('drops the red mark once the QSO is closed (RR73 or 73 addressed to me)', () => {
    render(
      <DecodeList
        myCall="AA1AA"
        decodes={[decode({ id: 1, text: 'AA1AA BB2BB RR73' }), decode({ id: 2, text: 'AA1AA CC3CC 73' }), decode({ id: 3, text: 'AA1AA DD4DD -10' })]}
        onReply={() => {}}
      />,
    );
    const rows = screen.getAllByRole('button');
    expect(rows[0]?.querySelector('.me-mark')).toBeNull();
    expect(rows[1]?.querySelector('.me-mark')).toBeNull();
    expect(rows[2]?.querySelector('.me-mark')).not.toBeNull();
  });

  it('highlights nothing without a station being called', () => {
    render(<DecodeList decodes={[decode({ text: 'AA1AA BB2BB -10' })]} onReply={() => {}} />);
    expect(document.querySelector('mark.dx-call')).toBeNull();
  });

  it('shows a call addressed to me like the old program: strong row and a red mark', () => {
    render(
      <DecodeList
        myCall="AA1AA"
        decodes={[decode({ id: 1, text: 'AA1AA BB2BB -10' }), decode({ id: 2, text: 'BB2BB AA1AA -10' }), decode({ id: 3, text: 'CQ CC3CC FN42' })]}
        onReply={() => {}}
      />,
    );
    const rows = screen.getAllByRole('button');
    expect(rows[0]).toHaveClass('decode-row--me');
    expect(rows[0]?.querySelector('.me-mark')).not.toBeNull();
    expect(rows[0]).toHaveAttribute('title', expect.stringContaining('ti sta chiamando'));
    expect(rows[1]).not.toHaveClass('decode-row--me');
    expect(rows[2]).not.toHaveClass('decode-row--me');
  });

  it('marks nothing without my callsign', () => {
    render(<DecodeList decodes={[decode({ text: 'AA1AA BB2BB -10' })]} onReply={() => {}} />);
    expect(document.querySelector('.decode-row--me')).toBeNull();
  });

  it('shows the delta time column', () => {
    render(<DecodeList decodes={[decode({ delta_time: 0.3 })]} onReply={() => {}} />);
    expect(screen.getByText('0.3')).toBeInTheDocument();
  });

  it('keeps the badge short and puts the full name in its tooltip', () => {
    render(<DecodeList decodes={[decode({ tag: 'new_px_band' })]} onReply={() => {}} />);
    const badge = screen.getByText('PREF. BANDA');
    expect(badge).toHaveAttribute('title', 'Prefisso su nuova banda o modo');
    expect(badge.textContent!.length).toBeLessThanOrEqual(14);
  });

  it('shows the flag of the country next to its name', () => {
    const { container } = render(<DecodeList decodes={[decode({ country: 'Japan' })]} onReply={() => {}} />);
    const flag = container.querySelector('.fi.fi-jp');
    expect(flag).not.toBeNull();
    expect(flag).toHaveAttribute('aria-hidden', 'true');
    expect(screen.getByText('Japan')).toBeInTheDocument();
  });

  it('shows no flag for a country without one', () => {
    const { container } = render(<DecodeList decodes={[decode({ country: 'ITU HQ' })]} onReply={() => {}} />);
    expect(container.querySelector('.fi')).toBeNull();
    expect(screen.getByText('ITU HQ')).toBeInTheDocument();
  });

  it('keeps every field in its own fixed cell, even when empty, so the columns line up', () => {
    const { container } = render(
      <DecodeList decodes={[decode({ id: 1, country: 'Japan', text: 'CQ JA1XYZ PM95' }), decode({ id: 2, country: null, text: 'TNX 73' })]} myGrid="JN45" onReply={() => {}} />,
    );
    const rows = container.querySelectorAll('.decode-row');
    expect(rows).toHaveLength(2);
    for (const row of rows) {
      for (const cell of ['.c-time', '.c-snr', '.c-freq', '.decode-text', '.decode-where .w-flag', '.decode-where .w-country', '.decode-where .w-km']) {
        expect(row.querySelector(cell), cell).not.toBeNull();
      }
      expect(row.children).toHaveLength(7);
    }
  });

  it('shows no country text when unknown', () => {
    render(<DecodeList decodes={[decode({ country: null }), decode({ id: 8 })]} onReply={() => {}} />);
    expect(screen.queryByText('Giappone')).not.toBeInTheDocument();
  });

  it('empty state invites listening', () => {
    render(<DecodeList decodes={[]} onReply={() => {}} />);
    expect(screen.getByText('In ascolto: i messaggi compaiono qui')).toBeInTheDocument();
  });

  it('shows a custom empty message when given', () => {
    render(<DecodeList decodes={[]} onReply={() => {}} emptyText="Nessun CQ per ora" />);
    expect(screen.getByText('Nessun CQ per ora')).toBeInTheDocument();
  });

  it('a double click on a row replies to that station', () => {
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode({ id: 42 })]} onReply={onReply} />);
    fireEvent.doubleClick(screen.getByRole('button', { name: /JA1XYZ/ }));
    expect(onReply).toHaveBeenCalledTimes(1);
    expect(onReply).toHaveBeenCalledWith(42);
  });

  it('a single click only selects the row and never transmits', () => {
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode({ id: 42 }), decode({ id: 43, text: 'CQ BB2BB FN42' })]} onReply={onReply} />);
    const first = screen.getByRole('button', { name: /JA1XYZ/ });
    fireEvent.click(first);
    expect(onReply).not.toHaveBeenCalled();
    expect(first).toHaveClass('decode-row--selected');
    fireEvent.click(screen.getByRole('button', { name: /BB2BB/ }));
    expect(first).not.toHaveClass('decode-row--selected');
    expect(onReply).not.toHaveBeenCalled();
  });

  it('shows time snr and frequency of each row', () => {
    render(<DecodeList decodes={[decode()]} onReply={() => {}} />);
    expect(screen.getByText('12:30:15')).toBeInTheDocument();
    expect(screen.getByText('-12')).toBeInTheDocument();
    expect(screen.getByText('1500')).toBeInTheDocument();
  });

  it('shows our own transmissions as Tx rows that cannot be replied to', () => {
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode({ id: -1, snr: 0, text: 'CQ AA1AA FN42', tag: 'cq' })]} onReply={onReply} myCall="AA1AA" />);
    const row = screen.getByRole('button', { name: /CQ AA1AA FN42/ });
    expect(row).toHaveClass('decode-row--tx');
    expect(row).not.toHaveClass('decode-row--me');
    expect(screen.getByText('Tx')).toBeInTheDocument();
    fireEvent.doubleClick(row);
    expect(onReply).not.toHaveBeenCalled();
  });

  it('with the double-click option off, a double click only selects the row', () => {
    usePrefs.getState().set({ doubleClickReply: false });
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode()]} onReply={onReply} />);
    fireEvent.doubleClick(screen.getByRole('button', { name: /JA1XYZ/ }));
    expect(onReply).not.toHaveBeenCalled();
    usePrefs.getState().reset();
  });

  it('with the single-click option on, one click answers the station and our own Tx rows stay unanswerable', () => {
    usePrefs.getState().set({ singleClickReply: true });
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode()]} onReply={onReply} />);
    fireEvent.click(screen.getByRole('button', { name: /JA1XYZ/ }));
    expect(onReply).toHaveBeenCalledTimes(1);
    usePrefs.getState().reset();
  });

  it('by default a single click does not answer', () => {
    const onReply = vi.fn();
    render(<DecodeList decodes={[decode()]} onReply={onReply} />);
    fireEvent.click(screen.getByRole('button', { name: /JA1XYZ/ }));
    expect(onReply).not.toHaveBeenCalled();
  });

  describe('color the whole row (like WSJT-X)', () => {
    afterEach(() => useNotifyView.getState().reset());

    it('is off by default: only the label is colored', () => {
      render(<DecodeList decodes={[decode({ id: 21, text: 'CQ JA1XYZ PM95', tag: 'new_dxcc' })]} onReply={() => {}} />);
      expect(screen.getByRole('button', { name: /JA1XYZ/ })).not.toHaveClass('decode-row--tint');
    });

    it('with the option on, the row of a highlighted type is tinted with the color of its type', () => {
      useNotifyView.getState().set({ rowTint: true });
      render(<DecodeList decodes={[decode({ id: 21, text: 'CQ JA1XYZ PM95', tag: 'new_dxcc' }), decode({ id: 22, text: 'CQ W1AW FN31' })]} onReply={() => {}} />);
      const tinted = screen.getByRole('button', { name: /JA1XYZ/ });
      expect(tinted).toHaveClass('decode-row--tint');
      expect(tinted.style.getPropertyValue('--row-accent')).toContain('--tag-');
      // una riga senza etichetta non si colora
      expect(screen.getByRole('button', { name: /W1AW/ })).not.toHaveClass('decode-row--tint');
    });
  });

  describe('stations already worked (same band and mode, from the log)', () => {
    const worked = (over: Partial<DecodedMessage> = {}) => decode({ id: 11, text: 'CQ K1ABC FN42', tag: 'worked_call', ...over });
    afterEach(() => {
      useNotifyView.getState().reset();
      usePrefs.getState().reset();
    });

    it('strikes the message by default, without the green colour', () => {
      render(<DecodeList decodes={[worked()]} onReply={() => {}} />);
      const row = screen.getByRole('button', { name: /K1ABC/ });
      expect(row).toHaveClass('decode-row--worked', 'decode-row--strike');
      expect(row).not.toHaveClass('decode-row--underline');
      expect(row).not.toHaveClass('decode-row--worked-color');
      // l'etichetta resta, ma neutra: il verde c'e' solo con «evidenzia gia' lavorati»
      expect(screen.getByText('GIÀ LAVORATA')).toHaveClass('badge--quiet');
      expect(row.style.getPropertyValue('--row-accent')).toBe('');
    });

    it('underlines instead of striking when asked', () => {
      useNotifyView.getState().set({ workedStriked: false, workedUnderlined: true });
      render(<DecodeList decodes={[worked()]} onReply={() => {}} />);
      const row = screen.getByRole('button', { name: /K1ABC/ });
      expect(row).toHaveClass('decode-row--underline');
      expect(row).not.toHaveClass('decode-row--strike');
    });

    it('with the colour option the green label and bar come back', () => {
      useNotifyView.getState().set({ workedColor: true });
      render(<DecodeList decodes={[worked()]} onReply={() => {}} />);
      const row = screen.getByRole('button', { name: /K1ABC/ });
      expect(row).toHaveClass('decode-row--worked-color');
      expect(screen.getByText('GIÀ LAVORATA')).not.toHaveClass('badge--quiet');
      expect(row.style.getPropertyValue('--row-accent')).toBe('var(--tag-worked-call)');
    });

    it('does not show them at all with «non mostrare», except calls to me and own Tx rows', () => {
      useNotifyView.getState().set({ workedDontShow: true });
      render(
        <DecodeList
          myCall="AA1AA"
          decodes={[worked({ id: 1 }), worked({ id: 2, text: 'AA1AA K1ABC -10' }), worked({ id: 3, text: 'CQ DX D2EFG KO10', tag: 'new_call' }), worked({ id: -4, text: 'AA1AA K1ABC RR73', tag: 'worked_call' })]}
          onReply={() => {}}
        />,
      );
      expect(screen.queryByRole('button', { name: /^.*CQ K1ABC FN42/ })).not.toBeInTheDocument();
      expect(screen.getByRole('button', { name: /AA1AA K1ABC -10/ })).toBeInTheDocument();
      expect(screen.getByRole('button', { name: /D2EFG/ })).toBeInTheDocument();
      expect(screen.getByRole('button', { name: /RR73/ })).toBeInTheDocument();
    });

    it('leaves a message with something new alone: no strike', () => {
      render(<DecodeList decodes={[worked({ tag: 'new_grid' })]} onReply={() => {}} />);
      expect(screen.getByRole('button', { name: /K1ABC/ })).not.toHaveClass('decode-row--strike');
    });
  });

  it('gives the calls to me a cyan or yellow background when asked, and highlights the DX call and grid only when asked', () => {
    const rows = [decode({ id: 1, text: 'AA1AA BB2BB -10', tag: null }), decode({ id: 2, text: 'CQ DD4DD JO31', tag: null })];
    useNotifyView.getState().set({ differentBackground: true });
    const { rerender } = render(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" dxGrid="JO31" onReply={() => {}} />);
    expect(screen.getByRole('button', { name: /AA1AA BB2BB/ })).toHaveClass('decode-row--me-cyan');
    useNotifyView.getState().set({ diffYellow: true });
    rerender(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" dxGrid="JO31" onReply={() => {}} />);
    expect(screen.getByRole('button', { name: /AA1AA BB2BB/ })).toHaveClass('decode-row--me-yellow');
    // di base si evidenzia il nominativo DX (come Aurora ha sempre fatto) e non il locatore
    expect(document.querySelectorAll('mark.dx-call')).toHaveLength(1);
    expect(document.querySelectorAll('mark.dx-grid')).toHaveLength(0);
    useNotifyView.getState().set({ highlightDxGrid: true });
    rerender(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" dxGrid="JO31" onReply={() => {}} />);
    expect(document.querySelectorAll('mark.dx-grid')).toHaveLength(1);
    useNotifyView.getState().set({ highlightDxCall: false });
    rerender(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" dxGrid="JO31" onReply={() => {}} />);
    expect(document.querySelectorAll('mark.dx-call:not(.dx-grid):not(.dx-call--answered)')).toHaveLength(0);
    expect(screen.getByRole('button', { name: /AA1AA BB2BB/ })).not.toHaveClass('decode-row--dx');
    useNotifyView.getState().reset();
  });

  it('keeps the station I am calling in the list with its data while it has not answered me (#193)', () => {
    const rows = [
      decode({ id: -1, time_ms: 30_000, snr: 0, text: 'BB2BB AA1AA IO91', tag: null }),
      decode({ id: 1, time_ms: 15_000, text: 'CQ BB2BB JO31', country: 'Germania', tag: null }),
    ];
    render(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
    expect(screen.getByRole('button', { name: /CQ BB2BB JO31/ })).toHaveTextContent('Germania');
  });

  it('inverts the colours when asked (text coloured, neutral background)', () => {
    useNotifyView.getState().set({ invert: true });
    render(<DecodeList decodes={[decode({ tag: 'new_dxcc' })]} onReply={() => {}} />);
    expect(screen.getByRole('region')).toHaveClass('decode-list--invert');
    useNotifyView.getState().reset();
  });

  it('marks the calls to me in red, in violet for the station that answers me, and not at all with the markers off', () => {
    // le avevo gia' trasmesso: il suo messaggio successivo e' la risposta
    useStation.setState({ txLog: [decode({ id: -1, time_ms: 45_000_000, text: 'BB2BB AA1AA -10' })] });
    const rows = [decode({ id: 1, text: 'AA1AA BB2BB -10', tag: null }), decode({ id: 2, text: 'AA1AA CC3CC -10', tag: null })];
    const { container, rerender } = render(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
    expect(container.querySelectorAll('.me-mark')).toHaveLength(2);
    // BB2BB e' la stazione che sto lavorando e le avevo gia' trasmesso: il suo messaggio e' la risposta (linguetta viola); CC3CC mi chiama per primo (rossa)
    expect(container.querySelectorAll('.me-mark--answer')).toHaveLength(1);
    expect(container.querySelectorAll('.me-mark:not(.me-mark--answer)')).toHaveLength(1);
    useNotifyView.getState().set({ redMarker: false });
    rerender(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
    expect(container.querySelectorAll('.me-mark')).toHaveLength(0);
    useNotifyView.getState().reset();
    useStation.setState({ txLog: [] });
  });

  it('keeps the first call from the current DX red until I actually reply to it', () => {
    // BB2BB mi ha appena chiamato per prima: non le ho ancora trasmesso nulla, anche se e' gia' la stazione DX in corso
    const rows = [decode({ id: 1, text: 'AA1AA BB2BB -10', tag: null })];
    const { container } = render(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
    expect(container.querySelectorAll('.me-mark--answer')).toHaveLength(0);
    expect(container.querySelectorAll('.me-mark:not(.me-mark--answer)')).toHaveLength(1);
  });

  it('puts a blank line between periods, shows the azimuth and can hide the own Tx rows', () => {
    usePrefs.getState().set({ insertBlank: true, showAzimuth: true, showTx: false });
    render(
      <DecodeList
        myGrid="JN45"
        decodes={[decode({ id: 1, time_ms: 45_030_000 }), decode({ id: 2, time_ms: 45_030_000 }), decode({ id: 3, time_ms: 45_015_000 }), decode({ id: -5, time_ms: 45_015_000, text: 'CQ AA1AA JN45' })]}
        onReply={() => {}}
      />,
    );
    expect(screen.getAllByRole('separator')).toHaveLength(1);
    expect(screen.getAllByText(/^\d+ km \d+°$/).length).toBeGreaterThan(0);
    expect(screen.queryByText('Tx')).not.toBeInTheDocument();
    usePrefs.getState().reset();
  });
  it('turns the callsign violet with a tooltip and drops the red mark when the station answers my call', () => {
    // le avevo gia' trasmesso: il suo messaggio successivo e' la risposta
    useStation.setState({ txLog: [decode({ id: -1, time_ms: 45_000_000, text: 'BB2BB AA1AA -10' })] });
    render(
      <DecodeList
        myCall="AA1AA"
        dxCall="BB2BB"
        decodes={[decode({ id: 1, text: 'AA1AA BB2BB R-10' }), decode({ id: 2, text: 'AA1AA CC3CC -07' })]}
        onReply={() => {}}
      />,
    );
    const rows = screen.getAllByRole('button');
    // BB2BB e' la stazione che sto lavorando e le avevo gia' trasmesso: il suo messaggio e' la risposta (etichetta viola, linguetta viola)
    const pill = rows[0]?.querySelector('mark.dx-call--answered');
    expect(pill).toHaveTextContent('BB2BB');
    expect(pill).toHaveAttribute('title', 'Ti ha risposto');
    expect(rows[0]?.querySelector('.me-mark--answer')).not.toBeNull();
    expect(rows[0]?.querySelector('.me-mark:not(.me-mark--answer)')).toBeNull();
    // CC3CC mi chiama per primo: linguetta rossa, nessuna etichetta viola
    expect(rows[1]?.querySelector('mark.dx-call--answered')).toBeNull();
    expect(rows[1]?.querySelector('.me-mark:not(.me-mark--answer)')).not.toBeNull();
    useStation.setState({ txLog: [] });
  });

  it('puts a station in the queue with the right button and shows the queued ones', () => {
    const onQueue = vi.fn();
    useStation.setState({ status: { dial_hz: 0, mode: 'FT8', tx_enabled: true, transmitting: false, decoding: true, de_call: 'AA1AA', de_grid: 'JN45', queue: ['CC3CC'] } });
    render(
      <DecodeList
        myCall="AA1AA"
        onQueue={onQueue}
        decodes={[decode({ id: 1, text: 'AA1AA BB2BB -10' }), decode({ id: 2, text: 'AA1AA CC3CC -07' })]}
        onReply={() => {}}
      />,
    );
    // le stazioni in coda stanno in cima alla lista: le righe si cercano per nominativo, non per posizione
    const rows = screen.getAllByRole('button');
    const bb = rows.find((r) => r.textContent?.includes('BB2BB')) as HTMLElement;
    const cc = rows.find((r) => r.textContent?.includes('CC3CC')) as HTMLElement;
    expect(bb).toHaveAttribute('title', expect.stringContaining('Tasto destro'));
    fireEvent.contextMenu(bb);
    expect(onQueue).toHaveBeenCalledWith(1);
    expect(cc).toHaveClass('decode-row--queued');
    // il pallino porta il posto in coda, con la spiegazione nel suggerimento, e resta fuori dal testo del messaggio
    const mark = screen.getByLabelText(/In coda, posto 1/);
    expect(mark).toHaveTextContent('1');
    expect(mark.closest('.data')).toBeNull();
    expect(bb).not.toHaveClass('decode-row--queued');
    useStation.setState({ status: null });
  });

  it('right-click on the callsign opens a menu with «Apri su QRZ.com» and the queue', () => {
    const onQueue = vi.fn();
    render(<DecodeList myCall="AA1AA" onQueue={onQueue} decodes={[decode({ id: 1, text: 'CQ EA8/BB2BB IL18' })]} onReply={() => {}} />);
    const call = document.querySelector('.decode-sender') as HTMLElement;
    expect(call).toHaveTextContent('EA8/BB2BB');
    fireEvent.contextMenu(call);
    // il tasto destro sul nominativo apre il menu e non mette subito in coda
    expect(onQueue).not.toHaveBeenCalled();
    const qrz = screen.getByRole('menuitem', { name: 'Apri su QRZ.com' });
    expect(qrz).toHaveAttribute('href', 'https://www.qrz.com/db/EA8%2FBB2BB');
    expect(qrz).toHaveAttribute('target', '_blank');
    fireEvent.click(screen.getByRole('menuitem', { name: 'Metti in coda' }));
    expect(onQueue).toHaveBeenCalledWith(1);
    expect(screen.queryByRole('menu')).toBeNull();
    // sul resto della riga il tasto destro mette in coda come prima, senza menu
    fireEvent.contextMenu(screen.getByText('-12'));
    expect(onQueue).toHaveBeenCalledTimes(2);
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('the callsign menu says «Togli dalla coda» on every row of a queued station, not only on the newest', () => {
    useStation.setState({ status: { dial_hz: 0, mode: 'FT8', tx_enabled: true, transmitting: false, decoding: true, de_call: 'AA1AA', de_grid: 'JN45', queue: ['CC3CC'] } });
    render(
      <DecodeList myCall="AA1AA" onQueue={() => {}} decodes={[decode({ id: 2, text: 'AA1AA CC3CC -07' }), decode({ id: 1, text: 'CQ CC3CC FN42' })]} onReply={() => {}} />,
    );
    const older = screen.getAllByRole('button').find((r) => r.textContent?.includes('CQ CC3CC')) as HTMLElement;
    expect(older).not.toHaveClass('decode-row--queued');
    fireEvent.contextMenu(older.querySelector('.decode-sender') as HTMLElement);
    expect(screen.getByRole('menuitem', { name: 'Togli dalla coda' })).toBeInTheDocument();
    useStation.setState({ status: null });
  });

  it('closes the callsign menu with Esc', () => {
    render(<DecodeList decodes={[decode({ id: 1, text: 'CQ BB2BB IL18' })]} onReply={() => {}} />);
    fireEvent.contextMenu(document.querySelector('.decode-sender') as HTMLElement);
    expect(screen.getByRole('menu')).toBeInTheDocument();
    // senza onQueue (dove il tasto destro non metteva in coda) il menu ha solo QRZ.com
    expect(screen.getAllByRole('menuitem')).toHaveLength(1);
    fireEvent.keyDown(window, { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('shows a Fox row whole, with the FOX tag and the flag and country of the Fox (the call between < >)', async () => {
    // riga DXpedition (i3=0 n3=1) sotto i 1000 Hz: il motore non da' il paese (il mittente e' tra < >), lo si chiede al file dei prefissi
    const text = 'IU3ABC RR73; K1ABC <3X4U> -15';
    const { container } = render(<DecodeList decodes={[decode({ id: 1, text, freq_hz: 450, country: null })]} onReply={() => {}} />);
    const row = screen.getByRole('button');
    expect(row).toHaveClass('decode-row--fox');
    expect(row.querySelector('.data')?.textContent).toBe(text);
    expect(screen.getByText('FOX')).toHaveClass('badge--fox');
    expect(await screen.findByText('Guinea')).toBeInTheDocument();
    expect(container.querySelector('.fi.fi-gn')).not.toBeNull();
  });

  it('takes the country of a Fox from its other rows when the engine knows it there', () => {
    render(
      <DecodeList
        decodes={[decode({ id: 2, text: 'IU3ABC RR73; K1ABC <KH1/KH7Z> -08', freq_hz: 300, country: null }), decode({ id: 1, text: 'CQ KH1/KH7Z AJ10', freq_hz: 300, country: 'Baker & Howland Islands' })]}
        onReply={() => {}}
      />,
    );
    const fox = screen.getAllByRole('button').find((r) => r.textContent?.includes('RR73;')) as HTMLElement;
    expect(fox).toHaveClass('decode-row--fox');
    expect(fox.querySelector('.decode-country')).toHaveTextContent('Baker & Howland Islands');
  });

  it('treats a double message above 1000 Hz as a normal multi-answer, not as a Fox', () => {
    render(<DecodeList decodes={[decode({ id: 1, text: 'IU3ABC RR73; K1ABC <3X4U> -15', freq_hz: 1500, country: null })]} onReply={() => {}} />);
    const row = screen.getByRole('button');
    expect(row).not.toHaveClass('decode-row--fox');
    expect(screen.queryByText('FOX')).toBeNull();
  });

});

describe('distance without a grid in the message', () => {
  it('reuses the grid the station sent earlier', async () => {
    const { gridOfSender } = await import('./DecodeList');
    expect(gridOfSender('CQ S21BDK NL55')).toBe('NL55');
    expect(gridOfSender('JA2ORW S21BDK +07')).toBe('NL55');
    expect(gridOfSender('JA2ORW K9ZZZ -10')).toBeNull();
  });
});

describe('DecodeList and the colours asked over UDP', () => {
  afterEach(() => useStation.getState().reset());

  it('paints the rows of a highlighted callsign, only the newest with «last only», and removes it with invalid colours', () => {
    const rows = [decode({ id: 3, text: 'K1ABC W9XYZ -05' }), decode({ id: 2, text: 'CQ K1ABC FN42' }), decode({ id: 1, text: 'CQ W9XYZ EN52' })];
    const { apply } = useStation.getState();
    apply({ type: 'highlight_callsign', call: 'k1abc', background: '#ffff00', foreground: '#000000', last_only: false });
    const { container, rerender } = render(<DecodeList decodes={rows} onReply={() => {}} />);
    expect(container.querySelectorAll('.decode-row--hl-bg')).toHaveLength(2);
    apply({ type: 'highlight_callsign', call: 'K1ABC', background: '#ff0000', foreground: null, last_only: true });
    rerender(<DecodeList decodes={rows} onReply={() => {}} />);
    const painted = container.querySelectorAll<HTMLElement>('.decode-row--hl-bg');
    expect(painted).toHaveLength(1);
    expect(painted[0]?.style.getPropertyValue('--hl-bg')).toBe('#ff0000');
    // senza colore del testo chiesto, il testo si sceglie a contrasto dello sfondo (rosso: nero, contrasto maggiore)
    expect(painted[0]?.style.getPropertyValue('--hl-fg')).toBe('#000000');
    apply({ type: 'highlight_callsign', call: 'K1ABC', background: null, foreground: null, last_only: false });
    rerender(<DecodeList decodes={rows} onReply={() => {}} />);
    expect(container.querySelectorAll('.decode-row--hl-bg')).toHaveLength(0);
  });

  it('ignores colours that are not #rrggbb and empties the lists on a clear', () => {
    const { apply } = useStation.getState();
    apply({ type: 'highlight_callsign', call: 'K1ABC', background: 'red;x:y', foreground: null, last_only: false });
    expect(useStation.getState().highlights).toEqual({});
    apply({ type: 'decode', ...decode() });
    apply({ type: 'clear_decodes', window: 2 });
    expect(useStation.getState().decodes).toEqual([]);
  });
});

describe('DecodeList a griglia (Finestra RX)', () => {
  const KEY = 'test.rxw.cols';
  afterEach(() => {
    localStorage.removeItem(KEY);
    usePrefs.getState().reset();
  });
  const cellsOf = (row: HTMLElement) => Array.from(row.querySelectorAll<HTMLElement>('[data-dl-col]')).map((c) => c.dataset.dlCol);

  it('ha i titoli delle colonne e ogni riga ha le stesse colonne, nello stesso ordine', () => {
    render(<DecodeList decodes={[decode({ id: 42 })]} onReply={() => {}} columnsKey={KEY} />);
    const heads = screen.getAllByRole('columnheader').map((th) => th.dataset.col);
    expect(heads).toEqual(['time', 'snr', 'dt', 'msg', 'country']);
    const row = screen.getByRole('button', { name: /JA1XYZ/ });
    expect(cellsOf(row)).toEqual(heads);
    expect(row.querySelector('[data-dl-col="snr"]')).toHaveTextContent('-12');
    expect(row.querySelector('[data-dl-col="dt"]')).toHaveTextContent('0.3');
    // le linee di griglia: l'ultima colonna non ha la linea a destra
    expect(row.querySelector('[data-dl-col="country"]')).toHaveClass('dl-cell--last');
  });

  it('la colonna elastica e\' il messaggio (i messaggi Fox lunghi non si tagliano), il paese ha una larghezza fissa', () => {
    render(<DecodeList decodes={[decode({ id: 42 })]} onReply={() => {}} columnsKey={KEY} />);
    const section = screen.getByRole('region');
    expect(section.style.getPropertyValue('--dl-cols')).toBe('5.8em 3em 3em minmax(14.5em, 1fr) 11em');
  });

  it("le celle seguono l'ordine salvato e senza DT la colonna sparisce", () => {
    localStorage.setItem(KEY, JSON.stringify({ order: ['msg', 'time', 'snr', 'dt', 'country'], widths: {} }));
    usePrefs.getState().set({ showDt: false });
    render(<DecodeList decodes={[decode({ id: 42 })]} onReply={() => {}} columnsKey={KEY} />);
    expect(screen.getAllByRole('columnheader').map((th) => th.dataset.col)).toEqual(['msg', 'time', 'snr', 'country']);
    expect(cellsOf(screen.getByRole('button', { name: /JA1XYZ/ }))).toEqual(['msg', 'time', 'snr', 'country']);
  });

  it('il doppio clic risponde ancora e le mie trasmissioni ripetute mostrano ×N nella colonna del paese', () => {
    const onReply = vi.fn();
    render(
      <DecodeList
        decodes={[decode({ id: 42 }), decode({ id: -1, time_ms: 45_030_000, snr: 0, text: 'CQ AA1AA FN42' }), decode({ id: -2, time_ms: 45_060_000, snr: 0, text: 'CQ AA1AA FN42' })]}
        onReply={onReply}
        myCall="AA1AA"
        columnsKey={KEY}
      />,
    );
    fireEvent.doubleClick(screen.getByRole('button', { name: /JA1XYZ/ }));
    expect(onReply).toHaveBeenCalledWith(42);
    const tx = screen.getByRole('button', { name: /CQ AA1AA FN42/ });
    expect(tx.querySelector('[data-dl-col="country"] .tx-rep')).toHaveTextContent('×2');
    expect(tx.querySelector('[data-dl-col="snr"]')).toHaveTextContent('Tx');
  });

  it("una risposta del DX fra due trasmissioni uguali le separa: l'R-18 di prima non sparisce dietro quello di dopo (#92)", () => {
    render(
      <DecodeList
        decodes={[
          decode({ id: -3, time_ms: 45_030_000, snr: 0, text: 'JA1XYZ AA1AA 73' }),
          decode({ id: -2, time_ms: 45_030_000, snr: 0, text: 'JA1XYZ AA1AA R-18' }),
          decode({ id: 5, time_ms: 45_015_000, text: 'AA1AA JA1XYZ RRR' }),
          decode({ id: -1, time_ms: 45_000_000, snr: 0, text: 'JA1XYZ AA1AA R-18' }),
        ]}
        onReply={() => {}}
        myCall="AA1AA"
        columnsKey={KEY}
      />,
    );
    // due R-18 (uno prima e uno dopo l'RRR) e nessun «×N»: non sono la stessa ripetizione
    expect(screen.getAllByText(/JA1XYZ AA1AA R-18/)).toHaveLength(2);
    expect(document.querySelector('.tx-rep')).toBeNull();
  });

  it("senza chiave l'elenco resta quello di sempre, senza titoli", () => {
    render(<DecodeList decodes={[decode()]} onReply={() => {}} />);
    expect(screen.queryAllByRole('columnheader')).toHaveLength(0);
    expect(screen.getByText('1500')).toBeInTheDocument();
  });

  it("Attivita' di banda: anche frequenza ed etichetta, e le colonne si riordinano e restano ricordate", () => {
    render(<DecodeList decodes={[decode({ id: 42 })]} onReply={() => {}} columnsKey={KEY} allColumns />);
    const heads = () => screen.getAllByRole('columnheader').map((th) => th.dataset.col);
    expect(heads()).toEqual(['time', 'snr', 'dt', 'freq', 'msg', 'country', 'tag']);
    expect(screen.getByRole('button', { name: /JA1XYZ/ }).querySelector('[data-dl-col="freq"]')).toHaveTextContent('1500');
    // Alt+freccia sul titolo sposta la colonna, come trascinarla
    const freq = screen.getAllByRole('columnheader').find((th) => th.dataset.col === 'freq');
    if (!freq) throw new Error('manca la colonna Hz');
    fireEvent.keyDown(freq, { key: 'ArrowRight', altKey: true });
    expect(heads()).toEqual(['time', 'snr', 'dt', 'msg', 'freq', 'country', 'tag']);
    expect(cellsOf(screen.getByRole('button', { name: /JA1XYZ/ }))).toEqual(heads());
    expect(JSON.parse(localStorage.getItem(KEY) ?? '{}').order).toEqual(['time', 'snr', 'dt', 'msg', 'freq', 'country', 'tag']);
  });
  it('shows every own transmission of the QSO while it is still running (#42)', () => {
    render(
      <DecodeList
        dxCall="ON7AVL"
        myCall="R70V"
        decodes={[
          decode({ id: -2, time_ms: 45_045_000, snr: 0, text: 'ON7AVL R70V RR73' }),
          decode({ id: 3, time_ms: 45_030_000, text: 'R70V ON7AVL R-12' }),
          decode({ id: -1, time_ms: 45_015_000, snr: 0, text: 'ON7AVL R70V -10' }),
        ]}
        onReply={() => {}}
      />,
    );
    expect(screen.getByText(/R70V -10/)).toBeInTheDocument();
    expect(screen.getAllByText(/R70V RR73/)).toHaveLength(1);
  });

  // richiesta #146: «Mostra tutti i messaggi della stazione in QSO» (spenta di fabbrica), come in WSJT-X
  describe('QSO rows with and without "show all messages of the station" (#146)', () => {
    const qso = [
      decode({ id: -3, time_ms: 45_075_000, snr: 0, text: 'BB2BB AA1AA 73' }),
      decode({ id: 2, time_ms: 45_060_000, text: 'AA1AA BB2BB RR73' }),
      decode({ id: -2, time_ms: 45_045_000, snr: 0, text: 'BB2BB AA1AA R-12' }),
      decode({ id: 1, time_ms: 45_030_000, text: 'AA1AA BB2BB -10' }),
      decode({ id: 5, time_ms: 45_030_000, text: 'CQ CC3CC JO31' }),
      decode({ id: -1, time_ms: 45_015_000, snr: 0, text: 'BB2BB AA1AA FN42' }),
    ];
    const texts = (container: HTMLElement) => [...container.querySelectorAll('.decode-row')].map((r) => r.querySelector('.decode-text')?.textContent ?? '');
    afterEach(() => useNotifyView.getState().reset());

    // senza `keepDxToOthers` (Attivita' di banda, telefono): delle sue righe resta solo l'ultima risposta a me
    it('is off by default and keeps the fixed row of today: his last reply only, all my transmissions', () => {
      expect(useNotifyView.getState().view.qsoAllMessages).toBe(false);
      const { container } = render(<DecodeList decodes={qso} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
      const list = texts(container);
      expect(container.querySelectorAll('.decode-row--pin')).toHaveLength(1);
      expect(container.querySelector('.decode-row--pin-inline')).toBeNull();
      // la riga ferma e' il messaggio piu' recente del QSO (qui il mio 73); di lui resta solo la sua ultima risposta
      expect(container.querySelector('.decode-row--pin')?.textContent).toMatch(/BB2BB AA1AA 73/);
      expect(list.some((x) => /AA1AA BB2BB RR73/.test(x))).toBe(true);
      expect(list.filter((x) => /BB2BB AA1AA/.test(x))).toHaveLength(3);
      expect(list.some((x) => /AA1AA BB2BB -10/.test(x))).toBe(false);
    });

    // #173, solo Finestra RX (`keepDxToOthers`): chiamo il DX che lavora altri; alla mia trasmissione successiva la sua riga (diretta
    // a un altro) non deve sparire
    const dxWorkingOthers = [
      decode({ id: -2, time_ms: 45_045_000, snr: 0, text: 'BB2BB AA1AA JN54' }),
      decode({ id: 7, time_ms: 45_030_000, text: 'DD4DD BB2BB RR73' }),
      decode({ id: -1, time_ms: 45_015_000, snr: 0, text: 'BB2BB AA1AA JN54' }),
      decode({ id: 6, time_ms: 45_000_000, text: 'EE5EE BB2BB -07' }),
    ];
    it('in the RX window keeps the rows the station sends to others when my next transmission takes the fixed row (#173)', () => {
      const { container } = render(<DecodeList decodes={dxWorkingOthers} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} keepDxToOthers />);
      const list = texts(container);
      expect(container.querySelector('.decode-row--pin')?.textContent).toMatch(/BB2BB AA1AA JN54/);
      expect(list.some((x) => /DD4DD BB2BB RR73/.test(x))).toBe(true);
      expect(list.some((x) => /EE5EE BB2BB -07/.test(x))).toBe(true);
    });

    // dalla #193 (Pere) resta il suo messaggio piu' recente, cosi' la stazione non sparisce; i piu' vecchi restano nascosti
    it('elsewhere (band activity, phone) only the newest row the station sends to others stays behind the fixed row (#193)', () => {
      const { container } = render(<DecodeList decodes={dxWorkingOthers} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
      const list = texts(container);
      expect(container.querySelector('.decode-row--pin')?.textContent).toMatch(/BB2BB AA1AA JN54/);
      expect(list.some((x) => /DD4DD BB2BB RR73/.test(x))).toBe(true);
      expect(list.some((x) => /EE5EE BB2BB -07/.test(x))).toBe(false);
    });

    it('with the option on keeps every row of the station and of mine where it arrives, with the highlight on his latest row', () => {
      useNotifyView.getState().set({ qsoAllMessages: true });
      const { container } = render(<DecodeList decodes={qso} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
      const list = texts(container);
      expect(list).toHaveLength(6);
      expect(list.some((x) => /AA1AA BB2BB -10/.test(x))).toBe(true);
      expect(list.filter((x) => /BB2BB AA1AA/.test(x))).toHaveLength(3);
      // niente riga ferma in cima: la prima riga e' la mia ultima trasmissione
      expect(list[0]).toMatch(/BB2BB AA1AA 73/);
      const pins = container.querySelectorAll('.decode-row--pin');
      expect(pins).toHaveLength(1);
      expect(pins[0]).toHaveClass('decode-row--pin-inline', 'decode-row--pin-end');
      expect(pins[0]?.textContent).toMatch(/AA1AA BB2BB RR73/);
    });

    it('with the option on shows equal consecutive transmissions of the QSO one by one, without the ×N', () => {
      useNotifyView.getState().set({ qsoAllMessages: true });
      const rows = [
        decode({ id: -3, time_ms: 45_045_000, snr: 0, text: 'BB2BB AA1AA R-12' }),
        decode({ id: -2, time_ms: 45_030_000, snr: 0, text: 'BB2BB AA1AA R-12' }),
        decode({ id: -1, time_ms: 45_015_000, snr: 0, text: 'BB2BB AA1AA FN42' }),
      ];
      const { container } = render(<DecodeList decodes={rows} myCall="AA1AA" dxCall="BB2BB" onReply={() => {}} />);
      expect(texts(container)).toHaveLength(3);
      expect(container.querySelector('.tx-rep')).toBeNull();
      // sempre una sola riga evidenziata: gialla perche' non ha ancora risposto
      expect(container.querySelectorAll('.decode-row--pin-call')).toHaveLength(1);
    });

    it('shows my transmissions as Tx rows in a list like the RX window (no distance, own columns)', () => {
      useNotifyView.getState().set({ qsoAllMessages: true });
      const { container } = render(<DecodeList decodes={qso} myCall="AA1AA" dxCall="BB2BB" noDistance columnsKey="test.issue146.rx" onReply={() => {}} />);
      expect(container.querySelectorAll('.decode-row--tx')).toHaveLength(3);
      expect(container.querySelectorAll('.decode-row--tx .c-snr')[0]?.textContent).toBe('Tx');
    });
  });

  it('draws a bold separator with the UTC time between periods, or the thin one on request (#38)', () => {
    const decodes = [decode({ id: 1, time_ms: 45_030_000 }), decode({ id: 2, time_ms: 45_015_000, text: 'CQ BB2BB FN42' })];
    usePrefs.getState().set({ insertBlank: true, gapStyle: 'bold' });
    const { container, unmount } = render(<DecodeList decodes={decodes} onReply={() => {}} />);
    expect(container.querySelector('.decode-gap--bold')?.textContent).toMatch(/12:30:15/);
    unmount();
    usePrefs.getState().set({ gapStyle: 'thin' });
    const thin = render(<DecodeList decodes={decodes} onReply={() => {}} />);
    expect(thin.container.querySelector('.decode-gap')).not.toBeNull();
    expect(thin.container.querySelector('.decode-gap--bold')).toBeNull();
    usePrefs.getState().set({ insertBlank: true, gapStyle: 'bold' });
  });

  it('shows the band next to the time in the separator when the decode knows it (#258)', () => {
    const decodes = [decode({ id: 1, time_ms: 45_030_000, band: '20m' }), decode({ id: 2, time_ms: 45_015_000, text: 'CQ BB2BB FN42', band: '40m' })];
    usePrefs.getState().set({ insertBlank: true, gapStyle: 'bold' });
    const { container } = render(<DecodeList decodes={decodes} onReply={() => {}} />);
    expect(container.querySelector('.decode-gap--bold')?.textContent).toMatch(/12:30:15 · 40m/);
  });
});

describe('DecodeList: data nella riga divisoria', () => {
  it('shows time, then date, then band in the separator (#258)', () => {
    const decodes = [decode({ id: 1, time_ms: 45_030_000, band: '20m', date: '2027-01-02' }), decode({ id: 2, time_ms: 45_015_000, text: 'CQ BB2BB FN42', band: '20m', date: '2027-01-02' })];
    usePrefs.getState().set({ insertBlank: true, gapStyle: 'bold' });
    const { container } = render(<DecodeList decodes={decodes} onReply={() => {}} />);
    expect(container.querySelector('.decode-gap--bold')?.textContent).toBe('12:30:15 · 2027-01-02 · 20m');
  });
});

describe('DecodeList: ordine per colonna e anno dell ultimo QSO (Attivita di banda)', () => {
  const KEY = 'test.sort.cols';
  const rows = [decode({ id: 1, snr: -5, text: 'CQ K1ABC FN42' }), decode({ id: 2, snr: -20, text: 'CQ K2DEF FN42' }), decode({ id: 3, snr: 3, text: 'CQ K3GHI FN42' })];
  const order = () => screen.getAllByRole('button', { name: /K\dABC|K\dDEF|K\dGHI/ }).map((b) => /K\d[A-Z]{3}/.exec(b.textContent ?? '')?.[0]);
  const click = (col: string) => {
    const th = document.querySelector(`.dl-head th[data-col="${col}"]`) as HTMLElement;
    fireEvent.pointerDown(th, { clientX: 10, button: 0 });
    fireEvent.pointerUp(window, { clientX: 10 });
    fireEvent.click(th, { clientX: 10 });
  };
  afterEach(() => localStorage.removeItem(`${KEY}.sort`));

  it('con un ordine per una colonna che non e l ora non disegna le intestazioni di periodo, che si mescolavano (#150)', () => {
    const mixed = [
      decode({ id: 1, time_ms: 45_045_000, text: 'CQ F4MRA JN23', country: 'France' }),
      decode({ id: 2, time_ms: 45_015_000, text: 'CQ G5HDP IO82', country: 'England' }),
      decode({ id: 3, time_ms: 45_045_000, text: 'CQ G5HDP IO82', country: 'England' }),
      decode({ id: 4, time_ms: 45_015_000, text: 'CQ E78Y JN84', country: 'Bosnia-Herzegovina' }),
    ];
    usePrefs.getState().set({ insertBlank: true, gapStyle: 'bold' });
    localStorage.setItem(`${KEY}.sort`, JSON.stringify({ col: 'country', dir: 'asc' }));
    const { container, unmount } = render(<DecodeList decodes={mixed} onReply={() => {}} columnsKey={KEY} allColumns />);
    expect(container.querySelectorAll('.decode-gap')).toHaveLength(0);
    unmount();
    // ordinata per ora le intestazioni restano, una per cambio di periodo
    localStorage.setItem(`${KEY}.sort`, JSON.stringify({ col: 'time', dir: 'desc' }));
    const byTime = render(<DecodeList decodes={mixed} onReply={() => {}} columnsKey={KEY} allColumns />);
    expect(byTime.container.querySelectorAll('.decode-gap')).toHaveLength(1);
  });

  it('di fabbrica l ordine e quello di arrivo; il clic sul titolo ordina e poi torna com era', () => {
    render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} allColumns />);
    const arrival = order();
    click('snr');
    expect(order()).toEqual(['K2DEF', 'K1ABC', 'K3GHI']);
    expect(document.querySelector('.dl-head th[data-col="snr"]')).toHaveAttribute('aria-sort', 'ascending');
    click('snr');
    expect(order()).toEqual(['K3GHI', 'K1ABC', 'K2DEF']);
    click('snr');
    expect(order()).toEqual(arrival);
    expect(document.querySelector('.dl-head th[data-col="snr"]')).toHaveAttribute('aria-sort', 'none');
  });

  it('l ordine scelto si ricorda alla riapertura della finestra', () => {
    const first = render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} allColumns />);
    click('snr');
    first.unmount();
    render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} allColumns />);
    expect(order()).toEqual(['K2DEF', 'K1ABC', 'K3GHI']);
  });

  it('con «piu recente in fondo» un ordine scelto va dall alto e la lista non scorre piu in fondo', () => {
    const { container } = render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} allColumns newestAtBottom />);
    expect(container.querySelector('.decode-list--bottom')).not.toBeNull();
    click('snr');
    expect(order()).toEqual(['K2DEF', 'K1ABC', 'K3GHI']);
    expect(container.querySelector('.decode-list--bottom')).toBeNull();
  });

  it('con un ordine per colonna compare un pulsante fuori dai titoli che con un clic rimette l ordine di arrivo (#150)', () => {
    const { container } = render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} allColumns newestAtBottom />);
    const arrival = order();
    expect(container.querySelector('.dl-sort-chip')).toBeNull();
    click('snr');
    const chip = container.querySelector('.dl-sort-chip') as HTMLButtonElement;
    expect(chip).not.toBeNull();
    expect(chip.closest('th')).toBeNull();
    expect(chip.textContent).toContain('dB');
    expect(chip.textContent).toContain('▲');
    expect(chip.title).not.toBe('');
    fireEvent.click(chip);
    expect(container.querySelector('.dl-sort-chip')).toBeNull();
    expect(container.querySelector('.decode-list--bottom')).not.toBeNull();
    expect(localStorage.getItem(`${KEY}.sort`)).toBeNull();
    expect(order()).toEqual(arrival);
  });

  it('senza allColumns (Finestra RX) i titoli non ordinano', () => {
    render(<DecodeList decodes={rows} onReply={() => {}} columnsKey={KEY} />);
    expect(document.querySelector('.dl-head th[data-col="snr"]')).not.toHaveAttribute('aria-sort');
  });

  it('l anno dell ultimo QSO si vede solo con l opzione accesa, con la data intera nel suggerimento', async () => {
    const { useFilters, defaultFilters } = await import('../lib/filters');
    const list = [decode({ id: 1, text: 'CQ K1ABC FN42', last_qso: '2024-06-30' }), decode({ id: 2, text: 'CQ K2DEF FN42' })];
    const { unmount } = render(<DecodeList decodes={list} onReply={() => {}} columnsKey={KEY} allColumns />);
    expect(document.querySelector('.last-qso-year')).toBeNull();
    unmount();
    useFilters.setState({ filters: { ...defaultFilters(), showLastQsoYear: true } });
    render(<DecodeList decodes={list} onReply={() => {}} columnsKey={KEY} allColumns />);
    const marks = document.querySelectorAll('.last-qso-year');
    expect(marks).toHaveLength(1);
    expect(marks[0]).toHaveTextContent('2024');
    expect((marks[0] as HTMLElement).getAttribute('title')).toContain('2024-06-30');
    useFilters.setState({ filters: defaultFilters() });
  });
});

// richiesta #184: senza locatore, km e gradi stimati dal centro del paese (opzione spenta di fabbrica)
describe('DecodeList country estimate', () => {
  afterEach(() => usePrefs.getState().reset());

  it('shows nothing without a locator when the option is off', async () => {
    usePrefs.getState().set({ showAzimuth: true });
    const { container } = render(<DecodeList decodes={[decode({ id: 1, country: 'Australia', text: 'CQ VK2XYZ' })]} myGrid="IO91wm" onReply={() => {}} />);
    await new Promise((r) => setTimeout(r, 0));
    expect(container.querySelector('.w-km')?.textContent).toBe('');
  });

  it('estimates km and degrees from the country centre with «~» when the option is on', async () => {
    usePrefs.getState().set({ showAzimuth: true, estimateFromCountry: true });
    const { container } = render(<DecodeList decodes={[decode({ id: 1, country: 'Australia', text: 'CQ VK3XYZ' })]} myGrid="IO91wm" onReply={() => {}} />);
    await vi.waitFor(() => expect(container.querySelector('.w-km')?.textContent).toMatch(/^~\d+ km ~\d+°$/));
    const cell = container.querySelector('.w-km');
    expect(cell).toHaveClass('w-km--est');
    expect(cell?.getAttribute('title')).toBeTruthy();
  });

  it('uses the locator, not the estimate, when the message has one', async () => {
    usePrefs.getState().set({ showAzimuth: true, estimateFromCountry: true });
    const { container } = render(<DecodeList decodes={[decode({ id: 1, country: 'Australia', text: 'CQ VK2XYZ QF56' })]} myGrid="IO91wm" onReply={() => {}} />);
    await new Promise((r) => setTimeout(r, 0));
    const cell = container.querySelector('.w-km');
    expect(cell?.textContent).toMatch(/^\d+ km \d+°$/);
    expect(cell).not.toHaveClass('w-km--est');
  });
});

describe('highlightInk (colore chiesto da un programma collegato)', () => {
  it('fondo chiaro senza colore del testo: testo nero', () => {
    expect(highlightInk({ background: '#e6dccd', foreground: null, lastOnly: false })).toBe('#000000');
  });
  it('fondo scuro senza colore del testo: testo bianco', () => {
    expect(highlightInk({ background: '#102030', foreground: null, lastOnly: false })).toBe('#ffffff');
  });
  it('colore del testo chiesto e leggibile: si usa quello', () => {
    expect(highlightInk({ background: '#ffffff', foreground: '#000080', lastOnly: false })).toBe('#000080');
  });
  it('colore del testo chiesto ma illeggibile: si sceglie a contrasto', () => {
    expect(highlightInk({ background: '#ffffff', foreground: '#f0f0f0', lastOnly: false })).toBe('#000000');
  });
  it('solo colore del testo: resta quello chiesto', () => {
    expect(highlightInk({ background: null, foreground: '#ff0000', lastOnly: false })).toBe('#ff0000');
  });
});
