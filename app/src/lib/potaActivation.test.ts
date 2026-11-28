import { describe, expect, it } from 'vitest';
import { activationCounts, defaultPotaActivator, elapsedText, POTA_ACTIVATOR_KEY, readPotaActivator, validPark } from './potaActivation';

const store = (value: unknown) => ({ getItem: (k: string) => (k === POTA_ACTIVATOR_KEY ? JSON.stringify(value) : null) });

describe('attivatore POTA', () => {
  it('riconosce i riferimenti dei parchi', () => {
    for (const ok of ['IT-0001', 'it-0001', ' K-12345 ', '9A-042']) expect(validPark(ok)).toBe(true);
    for (const bad of ['', 'IT0001', 'IT-01', 'IT-123456', 'ITAL-0001', 'IT-00A1']) expect(validPark(bad)).toBe(false);
  });

  it('di fabbrica e\' spento e senza attivazione', () => {
    expect(defaultPotaActivator()).toEqual({ enabled: false, park: '', active: null });
    expect(readPotaActivator(null)).toEqual(defaultPotaActivator());
  });

  it("rilegge l'attivazione salvata e scarta quella rovinata", () => {
    expect(readPotaActivator(store({ enabled: true, park: 'IT-0001', active: { park: 'it-0001', startMs: 1000 } })).active).toEqual({ park: 'IT-0001', startMs: 1000 });
    expect(readPotaActivator(store({ enabled: true, active: { park: 'nessuno', startMs: 1000 } })).active).toBeNull();
    expect(readPotaActivator(store({ enabled: true, active: { park: 'IT-0001', startMs: 'ieri' } })).active).toBeNull();
  });

  it('conta i QSO validi una volta per stazione, banda, modo e giorno UTC', () => {
    const start = Date.parse('2026-11-28T23:00:00Z');
    const now = Date.parse('2026-11-29T01:00:00Z');
    const qsos = [
      { date: '2026-11-28', time: '22:59:00', call: 'JA1XYZ', band: '20m', mode: 'FT8' }, // prima dell'inizio
      { date: '2026-11-28', time: '23:10:00', call: 'DL2ABC', band: '20m', mode: 'FT8' },
      { date: '2026-11-28', time: '23:20:00', call: 'dl2abc', band: '20m', mode: 'FT8' }, // doppione
      { date: '2026-11-28', time: '23:30:00', call: 'DL2ABC', band: '40m', mode: 'FT8' }, // altra banda
      { date: '2026-11-28', time: '23:40:00', call: 'DL2ABC', band: '20m', mode: 'FT4' }, // altro modo
      { date: '2026-11-29', time: '00:10:00', call: 'DL2ABC', band: '20m', mode: 'FT8' }, // nuovo giorno UTC
    ];
    expect(activationCounts(qsos, start, now)).toEqual({ total: 5, valid: 4 });
  });

  it("scrive il tempo dall'inizio", () => {
    expect(elapsedText(0)).toBe('0:00:00');
    expect(elapsedText(3_725_000)).toBe('1:02:05');
  });
});
