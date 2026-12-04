import { afterEach, describe, expect, it, vi } from 'vitest';
import { isLinuxDesktop, openSettingsWindow } from './settingsWindow';

function userAgent(ua: string): void {
  vi.spyOn(window.navigator, 'userAgent', 'get').mockReturnValue(ua);
}

describe('openSettingsWindow', () => {
  afterEach(() => {
    vi.restoreAllMocks();
    location.hash = '';
  });

  it('riconosce Linux su computer e non Android', () => {
    userAgent('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15');
    expect(isLinuxDesktop()).toBe(true);
    userAgent('Mozilla/5.0 (Linux; Android 14) AppleWebKit/537.36');
    expect(isLinuxDesktop()).toBe(false);
    userAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36');
    expect(isLinuxDesktop()).toBe(false);
  });

  it('su Linux apre il riquadro dentro la finestra principale, sulla scheda chiesta', () => {
    userAgent('Mozilla/5.0 (X11; Linux x86_64) AppleWebKit/605.1.15');
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    openSettingsWindow('sstv');
    expect(location.hash).toBe('#/impostazioni/sstv');
    expect(open).not.toHaveBeenCalled();
    openSettingsWindow();
    expect(location.hash).toBe('#/impostazioni');
  });

  it('su Windows apre la finestra a parte', () => {
    userAgent('Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36');
    const open = vi.spyOn(window, 'open').mockReturnValue(null);
    openSettingsWindow('sstv');
    expect(open).toHaveBeenCalledTimes(1);
    expect(String(open.mock.calls[0]?.[0])).toContain('?tab=sstv#/finestra/impostazioni');
  });
});
