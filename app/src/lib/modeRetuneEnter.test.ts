import { QueryClient, QueryObserver } from '@tanstack/react-query';
import { afterEach, describe, expect, it, vi } from 'vitest';
import type { DigiSnapshot } from '../api/client';
import { useStation } from '../state/station';

const api = vi.hoisted(() => ({ mode: 'cw', postFrequency: vi.fn(async (_hz: number) => undefined) }));
const wait = (ms: number) => new Promise((r) => setTimeout(r, ms));

vi.mock('../api/client', async (orig) => ({
  ...(await orig<typeof import('../api/client')>()),
  // il core risponde con calma, come con la radio e il decodificatore accesi
  getDigi: async () => {
    await wait(60);
    return { settings: { mode: api.mode } } as unknown as DigiSnapshot;
  },
  getEngineSettings: async () => ({ values: { Region: 'R1' } }),
  postFrequency: api.postFrequency,
}));

const { getDigi } = await import('../api/client');
const { retuneEnteringText, retuneForText } = await import('./modeRetune');
const { rememberDial } = await import('./modeRetune');

describe('retuneEnteringText', () => {
  afterEach(() => api.postFrequency.mockClear());

  it('da 14,074 in CW va a 14,025 anche se la pagina che si apre rinfresca la cache [digi] durante la lettura', async () => {
    useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 14_074_000, transmitting: false } as never });
    const client = new QueryClient();
    // la pagina dei modi testuali e' gia' stata aperta: la cache ha dati vecchi e la pagina, appena montata, la osserva
    client.setQueryData(['digi'], { settings: { mode: 'psk31' } });
    await wait(10);
    let plan = '';
    const run = retuneEnteringText(client, (p) => {
      plan = p;
    });
    const off = new QueryObserver(client, { queryKey: ['digi'], queryFn: getDigi }).subscribe(() => undefined);
    // eventi di ricezione della pagina appena aperta: due rinfreschi durante la stessa lettura
    void client.invalidateQueries({ queryKey: ['digi'] });
    await wait(15);
    void client.invalidateQueries({ queryKey: ['digi'] });
    await expect(run).resolves.toBe(14_025_000);
    off();
    expect(plan).toBe('CW');
    expect(api.postFrequency).toHaveBeenCalledWith(14_025_000);
  });

  it('in SSB la radio resta dove e\'', async () => {
    api.mode = 'ssb';
    await expect(retuneEnteringText(new QueryClient())).resolves.toBeNull();
    expect(api.postFrequency).not.toHaveBeenCalled();
    api.mode = 'cw';
  });
});

describe('frequenza della radio ancora sconosciuta (#242)', () => {
  afterEach(() => api.postFrequency.mockClear());

  it('con la frequenza a 0 la radio non si muove, anche se l\'ultima FT8 era sugli 80 m', async () => {
    rememberDial('ft8', 3_573_000);
    useStation.setState({ status: { ...(useStation.getState().status ?? {}), dial_hz: 0, transmitting: false } as never });
    await expect(retuneForText(new QueryClient(), 'SSTV')).resolves.toBeNull();
    expect(api.postFrequency).not.toHaveBeenCalled();
  });
});
