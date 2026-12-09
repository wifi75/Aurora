import { act, render } from '@testing-library/react';
import { afterEach, describe, expect, it, vi } from 'vitest';
import { usePrefs, defaultPrefs } from '../lib/prefs';
import * as model from './model';
import { LorenzoPage } from './LorenzoPage';

vi.mock('./LorenzoWindow', () => ({ LorenzoWindow: () => <div>finestra</div> }));

describe('LorenzoPage', () => {
  afterEach(() => vi.restoreAllMocks());

  it('si chiude da sola quando Lorenzo viene spento', () => {
    const close = vi.spyOn(model, 'closeLorenzoWindow').mockImplementation(() => {});
    usePrefs.setState({ prefs: { ...defaultPrefs(), lorenzo: true } });
    render(<LorenzoPage />);
    expect(close).not.toHaveBeenCalled();
    act(() => usePrefs.setState({ prefs: { ...defaultPrefs(), lorenzo: false } }));
    expect(close).toHaveBeenCalledTimes(1);
  });

  it('aperta a Lorenzo spento mostra solo l’avviso e non si chiude', () => {
    const close = vi.spyOn(model, 'closeLorenzoWindow').mockImplementation(() => {});
    usePrefs.setState({ prefs: { ...defaultPrefs(), lorenzo: false } });
    render(<LorenzoPage />);
    expect(close).not.toHaveBeenCalled();
  });
});
