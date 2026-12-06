import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', async () => {
  const real = await vi.importActual<typeof import('../api/client')>('../api/client');
  return { ...real, getCat: vi.fn(), catProfile: vi.fn(), connectCat: vi.fn(), disconnectCat: vi.fn() };
});
import { catProfile, connectCat, getCat } from '../api/client';
import { useStation } from '../state/station';
import { CatSwitch } from './CatSwitch';

function snapshot(backend: string, names: string[], active: string | null = null, ptt = false) {
  return {
    config: { backend },
    status: { backend, state: 'connected', rig: { ptt } },
    profiles: names.map((name) => ({ name, config: { backend } })),
    active_profile: active,
  } as never;
}
function show() {
  return render(
    <QueryClientProvider client={new QueryClient({ defaultOptions: { queries: { retry: false } } })}>
      <CatSwitch />
    </QueryClientProvider>,
  );
}

describe('CatSwitch', () => {
  beforeEach(() => {
    vi.mocked(getCat).mockReset();
    vi.mocked(catProfile).mockReset();
    vi.mocked(connectCat).mockReset();
    useStation.setState({ status: undefined } as never);
  });

  it('without saved profiles stays a plain button, no menu', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib', []));
    const { container } = show();
    await screen.findByText('CAT');
    expect(container.querySelector('.cat-menu-btn')).toBeNull();
    expect(container.querySelector('.cat-split')).toBeNull();
    expect(container.querySelectorAll('button')).toHaveLength(1);
  });

  it('with CAT4OM keeps the RADIO menu of the display only', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('cat4om', ['A', 'B']));
    const { container } = show();
    await screen.findByText('CAT');
    expect(container.querySelector('.cat-menu-btn')).toBeNull();
  });

  it('with profiles shows the three lines and lists them, the one in use marked', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705', 'TS-590'], 'IC-705'));
    const { container } = show();
    const menuBtn = await waitFor(() => {
      const el = container.querySelector('.cat-menu-btn') as HTMLButtonElement | null;
      if (!el) throw new Error('lineette assenti');
      return el;
    });
    expect(menuBtn.querySelector('svg')).not.toBeNull();
    fireEvent.click(menuBtn);
    const items = screen.getAllByRole('menuitemradio');
    expect(items.map((i) => i.textContent)).toEqual(['FT-2000', '✓IC-705', 'TS-590']);
    expect(items[1]!.getAttribute('aria-checked')).toBe('true');
    expect(document.activeElement).toBe(items[1]);
    fireEvent.keyDown(items[1]!, { key: 'Escape' });
    expect(screen.queryByRole('menu')).toBeNull();
  });

  it('choosing a profile loads it and reconnects the radio', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705'], 'FT-2000'));
    vi.mocked(catProfile).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705'], 'IC-705'));
    vi.mocked(connectCat).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705'], 'IC-705'));
    const { container } = show();
    await waitFor(() => expect(container.querySelector('.cat-menu-btn')).not.toBeNull());
    fireEvent.click(container.querySelector('.cat-menu-btn') as HTMLElement);
    fireEvent.click(screen.getByText('IC-705'));
    await waitFor(() => expect(connectCat).toHaveBeenCalledTimes(1));
    expect(catProfile).toHaveBeenCalledWith('load', 'IC-705');
    expect(vi.mocked(catProfile).mock.invocationCallOrder[0]!).toBeLessThan(vi.mocked(connectCat).mock.invocationCallOrder[0]!);
  });

  it('a failed switch shows a warning', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705'], 'FT-2000'));
    vi.mocked(catProfile).mockRejectedValue(new Error('boom'));
    const { container } = show();
    await waitFor(() => expect(container.querySelector('.cat-menu-btn')).not.toBeNull());
    fireEvent.click(container.querySelector('.cat-menu-btn') as HTMLElement);
    fireEvent.click(screen.getByText('IC-705'));
    expect(await screen.findByRole('alert')).toHaveTextContent('IC-705');
    expect(connectCat).not.toHaveBeenCalled();
  });

  it('is disabled while transmitting', async () => {
    vi.mocked(getCat).mockResolvedValue(snapshot('hamlib', ['FT-2000', 'IC-705'], 'FT-2000'));
    useStation.setState({ status: { transmitting: true } } as never);
    const { container } = show();
    const menuBtn = await waitFor(() => {
      const el = container.querySelector('.cat-menu-btn') as HTMLButtonElement | null;
      if (!el) throw new Error('lineette assenti');
      return el;
    });
    expect(menuBtn.disabled).toBe(true);
    fireEvent.click(menuBtn);
    expect(screen.queryByRole('menu')).toBeNull();
    expect(catProfile).not.toHaveBeenCalled();
  });
});
