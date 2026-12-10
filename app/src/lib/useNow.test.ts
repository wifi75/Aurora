import { act, renderHook } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { useNow } from './useNow';

function setHidden(hidden: boolean) {
  Object.defineProperty(document, 'visibilityState', { configurable: true, get: () => (hidden ? 'hidden' : 'visible') });
}

describe('useNow', () => {
  afterEach(() => {
    vi.useRealTimers();
    setHidden(false);
  });

  it('si ferma con la finestra nascosta e riprende subito al ritorno', () => {
    vi.useFakeTimers();
    vi.setSystemTime(1_000_000);
    const { result } = renderHook(() => useNow(1000));
    const start = result.current;
    act(() => vi.advanceTimersByTime(1000));
    expect(result.current).toBe(start + 1000);
    setHidden(true);
    act(() => vi.advanceTimersByTime(5000));
    expect(result.current).toBe(start + 1000);
    setHidden(false);
    act(() => {
      document.dispatchEvent(new Event('visibilitychange'));
    });
    expect(result.current).toBe(start + 6000);
  });

  it('allo smontaggio toglie timer e ascoltatore', () => {
    vi.useFakeTimers();
    const clear = vi.spyOn(window, 'clearInterval');
    const remove = vi.spyOn(document, 'removeEventListener');
    const { unmount } = renderHook(() => useNow(1000));
    unmount();
    expect(clear).toHaveBeenCalled();
    expect(remove).toHaveBeenCalledWith('visibilitychange', expect.any(Function));
    expect(vi.getTimerCount()).toBe(0);
  });
});
