import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../api/client', () => ({ getSatMoonCalendar: vi.fn(), postHalt: vi.fn(), postControl: vi.fn() }));
import { getSatMoonCalendar, postControl, postHalt } from '../../api/client';
import { useEscapeStop } from '../../lib/escapeStop';
import { elevationBand, MoonCalendarDialog, monthGrid, monthTitle, shiftMonth, weekdayNames } from './MoonCalendarDialog';

function days(year: number, month: number) {
  const n = new Date(Date.UTC(year, month, 0)).getUTCDate();
  return Array.from({ length: n }, (_, i) => ({ day: i + 1, rise_unix: Date.UTC(year, month - 1, i + 1, 6, 5) / 1000, set_unix: null, max_el_deg: i === 0 ? 45 : i === 1 ? 20 : 3 }));
}

function EscWatcher() {
  useEscapeStop();
  return null;
}

function show(onClose = vi.fn()) {
  render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <EscWatcher />
      <MoonCalendarDialog onClose={onClose} />
    </QueryClientProvider>,
  );
  return onClose;
}

describe('monthGrid', () => {
  it('puts the first day under the right weekday and has the right number of days', () => {
    // febbraio 2024: bisestile, comincia di giovedi'
    const feb24 = monthGrid(2024, 2);
    expect(feb24.indexOf(1)).toBe(3);
    expect(feb24.filter((d) => d !== null)).toHaveLength(29);
    // febbraio 2026: comincia di domenica, 28 giorni
    const feb26 = monthGrid(2026, 2);
    expect(feb26.indexOf(1)).toBe(6);
    expect(feb26.filter((d) => d !== null)).toHaveLength(28);
    // 2100 non e' bisestile
    expect(monthGrid(2100, 2).filter((d) => d !== null)).toHaveLength(28);
    // dicembre 2026: comincia di martedi', 31 giorni
    const dec26 = monthGrid(2026, 12);
    expect(dec26.indexOf(1)).toBe(1);
    expect(dec26.filter((d) => d !== null)).toHaveLength(31);
    // giugno 2026 comincia di lunedi': nessuna casella vuota davanti
    expect(monthGrid(2026, 6)[0]).toBe(1);
    for (const g of [feb24, feb26, dec26]) expect(g.length % 7).toBe(0);
  });

  it('shifts months across the year and names days and months in the language', () => {
    expect(shiftMonth(2026, 12, 1)).toEqual([2027, 1]);
    expect(shiftMonth(2026, 1, -1)).toEqual([2025, 12]);
    expect(weekdayNames('en')[0]).toBe('Mon');
    expect(weekdayNames('en')[6]).toBe('Sun');
    expect(monthTitle('it', 2026, 12)).toBe('Dicembre 2026');
    expect(elevationBand(30)).toBe('high');
    expect(elevationBand(10)).toBe('mid');
    expect(elevationBand(-5)).toBe('low');
  });
});

describe('MoonCalendarDialog', () => {
  beforeEach(() => {
    vi.useFakeTimers({ toFake: ['Date'] });
    vi.setSystemTime(new Date(Date.UTC(2026, 11, 1, 12, 0)));
    vi.mocked(getSatMoonCalendar).mockReset().mockImplementation(async (y: number, m: number) => days(y, m));
    vi.mocked(postHalt).mockReset();
    vi.mocked(postControl).mockReset();
  });
  afterEach(() => vi.useRealTimers());

  it('draws the month with rise, set, elevation and today highlighted', async () => {
    show();
    expect(screen.getByRole('dialog')).toBeInTheDocument();
    expect(screen.getByText('Dicembre 2026')).toBeInTheDocument();
    await waitFor(() => expect(screen.getAllByText('↑ 06:05')).toHaveLength(31));
    expect(getSatMoonCalendar).toHaveBeenCalledWith(2026, 12);
    const today = screen.getByRole('gridcell', { current: 'date' });
    expect(today).toHaveTextContent('1');
    expect(today).toHaveClass('mcal-day--high');
    expect(screen.getAllByRole('gridcell')[1]).toHaveClass('mcal-day--mid');
    expect(screen.getAllByRole('gridcell')[2]).toHaveClass('mcal-day--low');
    expect(screen.getAllByText('↓ —')).toHaveLength(31);
  });

  it('moves between months and back to today', async () => {
    show();
    fireEvent.click(screen.getByRole('button', { name: 'Mese successivo' }));
    expect(screen.getByText('Gennaio 2027')).toBeInTheDocument();
    await waitFor(() => expect(getSatMoonCalendar).toHaveBeenCalledWith(2027, 1));
    expect(screen.queryByRole('gridcell', { current: 'date' })).not.toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Mese precedente' }));
    fireEvent.click(screen.getByRole('button', { name: 'Mese precedente' }));
    expect(screen.getByText('Novembre 2026')).toBeInTheDocument();
    fireEvent.click(screen.getByRole('button', { name: 'Oggi' }));
    expect(screen.getByText('Dicembre 2026')).toBeInTheDocument();
    expect(screen.getByRole('button', { name: 'Oggi' })).toBeDisabled();
  });

  it('closes with the X and with Esc, without stopping the transmission', () => {
    const onClose = show();
    expect(screen.getByRole('button', { name: 'Chiudi' })).toHaveFocus();
    fireEvent.click(screen.getByRole('button', { name: 'Chiudi' }));
    expect(onClose).toHaveBeenCalledTimes(1);
    fireEvent.keyDown(screen.getByRole('button', { name: 'Chiudi' }), { key: 'Escape' });
    expect(onClose).toHaveBeenCalledTimes(2);
    expect(postHalt).not.toHaveBeenCalled();
  });
});
