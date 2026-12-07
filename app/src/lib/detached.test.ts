import { afterEach, describe, expect, it, vi } from 'vitest';
import { attach, detach, detachedItems, groupFromUrl, readGroups } from './detached';

describe('finestre a parte: QSL Manager', () => {
  afterEach(() => {
    localStorage.clear();
    window.history.replaceState(null, '', '/');
    vi.restoreAllMocks();
  });

  it('la finestra nuova ricostruisce il QSL Manager dall indirizzo', () => {
    window.history.replaceState(null, '', '/?items=qsl#/finestra/f1');
    expect(groupFromUrl('f1')?.items).toEqual(['qsl']);
  });

  it('staccato non si vede nella finestra principale, riattaccato torna', () => {
    vi.spyOn(window, 'open').mockReturnValue(null);
    detach('qsl');
    expect(detachedItems(readGroups())).toContain('qsl');
    expect(String(vi.mocked(window.open).mock.calls[0]?.[0])).toContain('items=qsl');
    attach('qsl');
    expect(detachedItems(readGroups())).not.toContain('qsl');
  });
});
