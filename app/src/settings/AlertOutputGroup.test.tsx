import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { AlertOutputGroup } from './AlertOutputGroup';
import { ALERT_OUTPUT_KEY } from '../lib/alertOutput';

const setSinkId = vi.fn().mockResolvedValue(undefined);

function devices(labelled: boolean) {
  const mk = (deviceId: string, label: string) => ({ kind: 'audiooutput', deviceId, label: labelled ? label : '', groupId: deviceId });
  return [mk('default', 'Default - Haut-parleurs (Realtek)'), mk('communications', 'Communications'), mk('id-realtek', 'Haut-parleurs (Realtek)'), mk('id-usb', 'Haut-parleurs (USB Audio CODEC)')];
}

describe('AlertOutputGroup', () => {
  beforeEach(() => {
    localStorage.clear();
    setSinkId.mockClear();
    // jsdom non ha WebAudio: un contesto finto che sa scegliere l'uscita
    class FakeContext {
      state = 'running';
      currentTime = 0;
      setSinkId = setSinkId;
    }
    Object.defineProperty(FakeContext.prototype, 'setSinkId', { configurable: true, writable: true, value: setSinkId });
    Object.defineProperty(window, 'AudioContext', { configurable: true, writable: true, value: FakeContext });
    Object.defineProperty(globalThis, 'AudioContext', { configurable: true, writable: true, value: FakeContext });
  });
  afterEach(() => {
    Reflect.deleteProperty(globalThis, 'AudioContext');
    Reflect.deleteProperty(window, 'AudioContext');
  });

  it('elenca le schede e, scelta una, la ricorda e la applica', async () => {
    Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: { enumerateDevices: () => Promise.resolve(devices(true)), addEventListener: vi.fn(), removeEventListener: vi.fn() } });
    const onChoice = vi.fn();
    render(<AlertOutputGroup choice={null} onChoice={onChoice} />);
    const select = (await screen.findByLabelText('Scheda per gli avvisi')) as HTMLSelectElement;
    await waitFor(() => expect(select.options.length).toBe(3)); // predefinita + 2 schede (senza «communications» e senza la voce «default»)
    fireEvent.change(select, { target: { value: 'id-realtek' } });
    await waitFor(() => expect(onChoice).toHaveBeenCalledWith({ id: 'id-realtek', label: 'Haut-parleurs (Realtek)' }));
    expect(JSON.parse(localStorage.getItem(ALERT_OUTPUT_KEY) ?? '{}').id).toBe('id-realtek');
    expect(setSinkId).toHaveBeenCalledWith('id-realtek');
  });

  it('senza permesso i nomi mancano: propone di mostrarli', async () => {
    Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: { enumerateDevices: () => Promise.resolve(devices(false)), addEventListener: vi.fn(), removeEventListener: vi.fn() } });
    render(<AlertOutputGroup choice={null} onChoice={vi.fn()} />);
    expect(await screen.findByRole('button', { name: 'Mostra i nomi delle schede' })).toBeTruthy();
  });

  it('una scheda scelta e poi scollegata resta visibile, con la nota che suona sulla predefinita', async () => {
    Object.defineProperty(navigator, 'mediaDevices', { configurable: true, value: { enumerateDevices: () => Promise.resolve(devices(true)), addEventListener: vi.fn(), removeEventListener: vi.fn() } });
    render(<AlertOutputGroup choice={{ id: 'sparita', label: 'Cuffie BT' }} onChoice={vi.fn()} />);
    expect(await screen.findByText('Cuffie BT (non trovata: suona sulla predefinita)')).toBeTruthy();
  });
});
