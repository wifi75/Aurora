import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { Qso } from '../DigiLog';
import { EntryCard, type EntryCardProps } from './EntryCard';
import type { ContestEntryState } from './useContestEntry';

const entry = { contest: null, call: '', typed: '', known: false, c: undefined, pending: new Set<string>(), showExtra: false, extraNow: '', suggestions: [], prevRows: [], callMults: [], logQ: {} } as unknown as ContestEntryState;
const qso: Qso = { call: 'IU3ABC', name: '', qth: '', wwloc: 'JN80', notes: 'prova', state: 'BR', qslSent: 'Y' };

function setup(over: Partial<EntryCardProps> = {}) {
  const onRegister = vi.fn();
  const onClear = vi.fn();
  const view = render(
    <QueryClientProvider client={new QueryClient()}>
      <EntryCard entry={entry} qso={qso} rsts="59" rstr="59" nrsAuto="001" qsoNr={1} contestName={null} windowNotice={false} onEditWindow={() => undefined} onQso={() => undefined} onRst={() => undefined} onRegister={onRegister} onClear={onClear} band="20m" freqHz={14_075_000} modeName="SSB" {...over} />
    </QueryClientProvider>,
  );
  return { onRegister, onClear, view };
}

afterEach(() => window.localStorage.clear());

describe('EntryCard: Invio, pulsanti Salva e Pulisci, doppio Esc', () => {
  it('Invio in un campo extra e il pulsante Salva registrano con la stessa chiamata', () => {
    window.localStorage.setItem('aurora.digi.entryfields', JSON.stringify(['grid', 'comment']));
    const { onRegister } = setup();
    fireEvent.keyDown(screen.getByDisplayValue('prova'), { key: 'Enter' });
    expect(onRegister).toHaveBeenCalledTimes(1);
    fireEvent.click(screen.getAllByRole('button').find((b) => b.className.includes('ssbc-savebtn')) as HTMLElement);
    expect(onRegister).toHaveBeenCalledTimes(2);
    // gli stessi argomenti (nessuno): i dati sono quelli dello stato della pagina, uguali per i due percorsi
    expect(onRegister.mock.calls[0]).toEqual(onRegister.mock.calls[1]);
  });
  it('il pulsante Pulisci svuota', () => {
    const { onClear } = setup();
    fireEvent.click(screen.getAllByRole('button').find((b) => b.className.includes('ssbc-clearbtn')) as HTMLElement);
    expect(onClear).toHaveBeenCalledTimes(1);
  });
  it('un Esc non svuota, due di fila entro mezzo secondo si', () => {
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-08T10:00:00Z'));
    const { onClear } = setup();
    const call = screen.getByDisplayValue('IU3ABC');
    fireEvent.keyDown(call, { key: 'Escape' });
    expect(onClear).not.toHaveBeenCalled();
    vi.advanceTimersByTime(300);
    fireEvent.keyDown(call, { key: 'Escape' });
    expect(onClear).toHaveBeenCalledTimes(1);
    // il terzo Esc riparte da capo
    fireEvent.keyDown(call, { key: 'Escape' });
    expect(onClear).toHaveBeenCalledTimes(1);
    vi.advanceTimersByTime(800);
    fireEvent.keyDown(call, { key: 'Escape' });
    expect(onClear).toHaveBeenCalledTimes(1);
    vi.useRealTimers();
  });
});
