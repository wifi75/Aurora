import { describe, expect, it } from 'vitest';
import { emitDigi } from './digiBus';
import { clearNavtex, fromEvent, getNavtex, header, isMandatory, isVisible, startNavtex, subjectKey, toText, type NavtexMsg } from './navtex';

const msg = (station: string, subject: string, number: number): NavtexMsg => ({ time_ms: Date.UTC(2026, 11, 11, 10, 5), station, subject, number, text: 'GALE\nIU3ABC', complete: true });

describe('NAVTEX', () => {
  it('legge l’evento del motore', () => {
    const m = fromEvent({ kind: 'navtex', message: 'EA07', text: 'GALE', state: 'complete' }, 5);
    expect(m).toEqual({ time_ms: 5, station: 'E', subject: 'A', number: 7, text: 'GALE', complete: true });
    expect(fromEvent({ kind: 'navtex', message: 'E7', text: 'X', state: 'complete' }, 5)).toBeNull();
    expect(fromEvent({ kind: 'rx_text', message: 'EA07', text: 'X' }, 5)).toBeNull();
    expect(fromEvent({ kind: 'navtex', message: 'KE00', text: 'X', state: 'incomplete' }, 5)?.complete).toBe(false);
  });

  it('A, B, D e 00 non si nascondono; gli altri seguono il filtro', () => {
    const f = { hiddenStations: ['E'], hiddenSubjects: ['E', 'A'] };
    expect(isVisible(msg('E', 'A', 3), f)).toBe(true);
    expect(isVisible(msg('E', 'D', 3), f)).toBe(true);
    expect(isVisible(msg('K', 'E', 0), f)).toBe(true);
    expect(isVisible(msg('K', 'E', 4), f)).toBe(false);
    expect(isVisible(msg('E', 'C', 4), f)).toBe(false);
    expect(isVisible(msg('K', 'C', 4), f)).toBe(true);
    expect(isMandatory({ subject: 'B', number: 9 })).toBe(true);
    expect(isMandatory({ subject: 'L', number: 9 })).toBe(false);
  });

  it('nomi dei tipi, intestazione e testo salvato', () => {
    expect(subjectKey('A')).toBe('navtex.subj.A');
    expect(subjectKey('X')).toBe('navtex.subj.V');
    expect(subjectKey('I')).toBe('navtex.subj.other');
    expect(header(msg('S', 'B', 3))).toBe('SB03');
    expect(toText([msg('S', 'B', 3)])).toBe('2026-12-11 10:05 UTC  ZCZC SB03\r\nGALE\r\nIU3ABC\r\nNNNN\r\n');
  });

  it('raccoglie i messaggi dagli eventi', () => {
    clearNavtex();
    startNavtex();
    emitDigi({ type: 'digi', kind: 'navtex', mode: 'navtex', message: 'FE12', text: 'FORECAST', state: 'complete' });
    emitDigi({ type: 'digi', kind: 'rx_text', mode: 'navtex', text: 'ZCZC' });
    expect(getNavtex().map(header)).toEqual(['FE12']);
    clearNavtex();
    expect(getNavtex()).toEqual([]);
  });
});
