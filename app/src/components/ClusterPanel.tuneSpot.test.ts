import { beforeEach, describe, expect, it, vi } from 'vitest';
import type { ClusterSpot } from '../api/client';

const calls: string[] = [];
const postFrequency = vi.fn(async (hz: number) => {
  calls.push(`freq ${hz}`);
  return { dial_hz: hz };
});
const postMode = vi.fn(async (mode: string) => {
  calls.push(`mode ${mode}`);
});
const postFrequencyWithRadioMode = vi.fn(async (hz: number, mode: string) => {
  calls.push(`freq+mode ${hz} ${mode}`);
  return { dial_hz: hz, radio_mode: mode } as Record<string, unknown>;
});
const toast = vi.fn();

vi.mock('../api/client', async (importOriginal) => ({ ...(await importOriginal<typeof import('../api/client')>()), postFrequency, postMode, postFrequencyWithRadioMode }));
vi.mock('../lib/toast', () => ({ toast }));

const { tuneSpot } = await import('./ClusterPanel');
const { writeSpotRadioMode } = await import('../lib/spotOptions');
const { useStation } = await import('../state/station');

function spot(mode: string, khz: number): ClusterSpot {
  return { id: `${mode}-${khz}`, dx_call: 'IU3ABC', freq_khz: khz, mode } as unknown as ClusterSpot;
}

function station(patch: Record<string, unknown>) {
  useStation.setState({ status: { dial_hz: 14_074_000, mode: 'FT8', transmitting: false, ...patch } } as never);
}

describe('tuneSpot e il modo della radio (#175)', () => {
  beforeEach(() => {
    calls.length = 0;
    vi.clearAllMocks();
    writeSpotRadioMode(false);
    station({});
    window.location.hash = '#/';
  });

  it('con l\'opzione spenta uno spot SSB cambia solo la frequenza', async () => {
    await tuneSpot(spot('SSB', 14_200));
    expect(calls).toEqual(['freq 14200000']);
  });

  it('con l\'opzione accesa uno spot SSB porta la radio in LSB sotto i 10 MHz e in USB sopra', async () => {
    writeSpotRadioMode(true);
    await tuneSpot(spot('SSB', 7_150));
    await tuneSpot(spot('SSB', 14_200));
    await tuneSpot(spot('SSB', 5_357));
    expect(calls).toEqual(['freq+mode 7150000 LSB', 'freq+mode 14200000 USB', 'freq+mode 5357000 USB']);
    expect(postFrequency).not.toHaveBeenCalled();
  });

  it('con l\'opzione accesa uno spot CW va in CW (senza «Apri la pagina del modo»)', async () => {
    writeSpotRadioMode(true);
    await tuneSpot(spot('CW', 7_020));
    expect(calls).toEqual(['freq+mode 7020000 CW']);
  });

  it('FT8 e FT4 restano come prima anche con l\'opzione accesa', async () => {
    writeSpotRadioMode(true);
    station({ mode: 'FT4' });
    await tuneSpot(spot('FT8', 14_074));
    expect(calls).toEqual(['mode FT8', 'freq 14074000']);
  });

  it('mai in trasmissione: solo la frequenza (che il core rifiuta da se\')', async () => {
    writeSpotRadioMode(true);
    station({ transmitting: true });
    await tuneSpot(spot('SSB', 14_200));
    expect(postFrequencyWithRadioMode).not.toHaveBeenCalled();
  });

  it('modo non supportato dal CAT: la radio resta sullo spot e un avviso lo dice', async () => {
    writeSpotRadioMode(true);
    postFrequencyWithRadioMode.mockResolvedValueOnce({ dial_hz: 14_200_000, radio_mode_error: 'unsupported' });
    await tuneSpot(spot('SSB', 14_200));
    expect(useStation.getState().status?.dial_hz).toBe(14_200_000);
    expect(toast).toHaveBeenCalledWith(expect.any(String), 'error');
  });

  it('senza CAT collegato nessun avviso', async () => {
    writeSpotRadioMode(true);
    postFrequencyWithRadioMode.mockResolvedValueOnce({ dial_hz: 14_200_000, radio_mode_error: 'not_connected' });
    await tuneSpot(spot('SSB', 14_200));
    expect(toast).not.toHaveBeenCalled();
  });
});
