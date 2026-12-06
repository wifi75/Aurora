import { describe, expect, it } from 'vitest';
import type { LogQso, QslStatus } from '../api/client';
import { changedServices, emptyStatus, isConfirmed, servicesOf, shownService, toggled } from './qslServices';

const BASE: LogQso = { id: 1, date: '2026-11-20', time: '10:00:00', call: 'IU3ABC', band: '20m', mode: 'FT8', freq_hz: 0, rst_sent: '', rst_rcvd: '', grid: 'IO91', country: 'Italy' };
const with_ = (list: Partial<QslStatus>[]): LogQso => ({ ...BASE, services: list.map((s) => ({ ...emptyStatus(s.service ?? 'qsl'), ...s })) });

describe('qslServices', () => {
  it('reads seven services, paper from qsl_sent/qsl_rcvd for an old core', () => {
    const list = servicesOf({ ...BASE, qsl_sent: 'Y', qsl_rcvd: 'N' });
    expect(list.map((s) => s.service)).toEqual(['qsl', 'eqsl', 'lotw', 'qrz', 'hamqth', 'hrdlog', 'clublog']);
    expect([list[0]?.sent, list[0]?.rcvd]).toEqual(['Y', 'N']);
  });

  it('shows the received confirmation first (LoTW, eQSL, QSL, QRZ.com), otherwise the sent one', () => {
    expect(shownService(with_([{ service: 'qsl', rcvd: 'Y' }, { service: 'lotw', rcvd: 'Y' }]))?.service).toBe('lotw');
    expect(shownService(with_([{ service: 'qsl', rcvd: 'Y' }, { service: 'clublog', sent: 'Y' }]))?.service).toBe('qsl');
    expect(shownService(with_([{ service: 'clublog', sent: 'Y' }, { service: 'qrz', sent: 'N' }]))?.service).toBe('clublog');
    expect(shownService(BASE)).toBeNull();
  });

  it('is confirmed by any received Yes among QSL, eQSL, LoTW, QRZ.com, and the core value wins', () => {
    expect(isConfirmed(with_([{ service: 'eqsl', rcvd: 'Y' }]))).toBe(true);
    expect(isConfirmed(with_([{ service: 'clublog', sent: 'Y' }]))).toBe(false);
    expect(isConfirmed({ ...BASE, confirmed: true })).toBe(true);
  });

  it('toggles Yes and No and lists only what changed', () => {
    expect([toggled('Y'), toggled('N'), toggled(''), toggled('R')]).toEqual(['N', 'Y', 'Y', 'Y']);
    const before = servicesOf(BASE);
    const after = before.map((s) => (s.service === 'lotw' ? { ...s, sent: 'Y' as const } : s));
    expect(changedServices(before, after).map((s) => s.service)).toEqual(['lotw']);
  });
});
