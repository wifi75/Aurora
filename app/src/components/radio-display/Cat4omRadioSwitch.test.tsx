import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../../api/client', async () => {
  const real = await vi.importActual<typeof import('../../api/client')>('../../api/client');
  return { ...real, getCat: vi.fn(), putCat: vi.fn(), searchCat4om: vi.fn() };
});
import { getCat, putCat, searchCat4om, type Cat4omFoundRadio } from '../../api/client';
import { useStation } from '../../state/station';
import { Cat4omRadioSwitch } from './Cat4omRadioSwitch';

const radio = (id: string, name: string, extra: Partial<Cat4omFoundRadio> = {}): Cat4omFoundRadio => ({
  id,
  name,
  model: name,
  status: 'connected',
  claimed_by: null,
  audio_rx: null,
  audio_tx: null,
  ...extra,
});
const found = (radios: Cat4omFoundRadio[]) => ({
  management: '127.0.0.1:17300',
  management_error: '',
  groups: [{ id: 'g1', name: 'g1', control: '127.0.0.1:5009', running: true, manual: false, audio: null, radios, error: '' }],
});
function snapshot(backend: string, radioId = 'hf') {
  return { config: { backend, cat4om_group: 'g1', cat4om_radio: radioId }, status: { backend, rig: { ptt: false } } } as never;
}
function show() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <Cat4omRadioSwitch style="fluorescent" />
    </QueryClientProvider>,
  );
}

describe('Cat4omRadioSwitch', () => {
  beforeEach(() => {
    vi.mocked(getCat).mockReset();
    vi.mocked(putCat).mockReset().mockResolvedValue({} as never);
    vi.mocked(searchCat4om).mockReset();
    useStation.setState({ status: undefined } as never);
  });

  it('is hidden with a single radio', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('cat4om'));
    vi.mocked(searchCat4om).mockResolvedValue(found([radio('hf', 'TS-990')]));
    const { container } = show();
    await waitFor(() => expect(searchCat4om).toHaveBeenCalled());
    expect(container.querySelector('.rd-radiosw')).toBeNull();
  });

  it('is hidden without CAT4OM', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib'));
    const { container } = show();
    await waitFor(() => expect(getCat).toHaveBeenCalled());
    expect(container.querySelector('.rd-radiosw')).toBeNull();
    expect(searchCat4om).not.toHaveBeenCalled();
  });

  it('shows two radios and a choice sets cat4om_radio', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('cat4om'));
    vi.mocked(searchCat4om).mockResolvedValue(found([radio('hf', 'TS-990'), radio('vhf', 'TS-2000')]));
    show();
    fireEvent.click(await screen.findByRole('button', { name: /CAT4OM/ }));
    fireEvent.click(await screen.findByText('TS-2000'));
    await waitFor(() => expect(putCat).toHaveBeenCalledWith(expect.objectContaining({ cat4om_radio: 'vhf' })));
  });

  it('opens the menu under the button even with the interface zoomed', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('cat4om'));
    vi.mocked(searchCat4om).mockResolvedValue(found([radio('hf', 'TS-990'), radio('vhf', 'TS-2000')]));
    document.documentElement.style.setProperty('--ui-zoom', '0.5');
    try {
      const { container } = show();
      const button = await screen.findByRole('button', { name: /CAT4OM/ });
      const root = container.querySelector('.rd-radiosw') as HTMLElement;
      vi.spyOn(root, 'getBoundingClientRect').mockReturnValue({ left: 1000, bottom: 100, top: 70, right: 1090, width: 90, height: 30, x: 1000, y: 70, toJSON: () => ({}) });
      fireEvent.click(button);
      const menu = await waitFor(() => {
        const el = container.querySelector('.rd-radiosw-menu') as HTMLElement | null;
        if (!el) throw new Error('menu non aperto');
        return el;
      });
      // 1000 px nella pagina zoomata a 0,5 sono 2000 px nello spazio dell'elemento `fixed`
      expect(menu.style.left).toBe('2000px');
      expect(menu.style.top).toBe('208px');
    } finally {
      document.documentElement.style.removeProperty('--ui-zoom');
    }
  });

  it('is disabled while transmitting', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('cat4om'));
    vi.mocked(searchCat4om).mockResolvedValue(found([radio('hf', 'TS-990'), radio('vhf', 'TS-2000')]));
    useStation.setState({ status: { transmitting: true } } as never);
    show();
    const button = await screen.findByRole('button', { name: /CAT4OM/ });
    expect((button as HTMLButtonElement).disabled).toBe(true);
    fireEvent.click(button);
    expect(screen.queryByText('TS-2000')).toBeNull();
    expect(putCat).not.toHaveBeenCalled();
  });
});
