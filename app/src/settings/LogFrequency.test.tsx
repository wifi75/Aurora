import { QueryClient, QueryClientProvider } from '@tanstack/react-query';
import { fireEvent, render, screen, waitFor } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';

const getControls = vi.fn();
const postControl = vi.fn();
vi.mock('../api/client', async (importOriginal) => ({ ...(await importOriginal<typeof import('../api/client')>()), getControls: () => getControls(), postControl: (...a: unknown[]) => postControl(...a) }));
import { LogFrequencyGroup } from './LogFrequency';

function show() {
  return render(
    <QueryClientProvider client={new QueryClient()}>
      <LogFrequencyGroup />
    </QueryClientProvider>,
  );
}

describe('«Nel log scrivi solo la frequenza della radio»', () => {
  beforeEach(() => {
    getControls.mockReset();
    postControl.mockReset().mockResolvedValue(undefined);
  });

  it('e\' spento di fabbrica', async () => {
    getControls.mockResolvedValue({});
    show();
    const box = (await screen.findByRole('checkbox')) as HTMLInputElement;
    await waitFor(() => expect(box.disabled).toBe(false));
    expect(box.checked).toBe(false);
  });

  it('mostra lo stato del motore e lo cambia col clic', async () => {
    getControls.mockResolvedValue({ log_dial_only: true });
    show();
    const box = (await screen.findByRole('checkbox')) as HTMLInputElement;
    await waitFor(() => expect(box.checked).toBe(true));
    fireEvent.click(box);
    await waitFor(() => expect(postControl).toHaveBeenCalledWith('log_dial_only', false));
  });

  it('senza il motore non si puo\' cambiare', async () => {
    getControls.mockRejectedValue(new Error('no'));
    show();
    const box = (await screen.findByRole('checkbox')) as HTMLInputElement;
    await waitFor(() => expect(box.disabled).toBe(true));
  });
});
