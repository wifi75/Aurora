import { act, fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { LiveColorInput } from './LiveColorInput';

beforeEach(() => {
  document.documentElement.removeAttribute('style');
  vi.useFakeTimers();
  // il disegno dello schermo finto: il callback parte con il tempo finto
  vi.stubGlobal('requestAnimationFrame', (cb: FrameRequestCallback) => window.setTimeout(() => cb(0), 16));
  vi.stubGlobal('cancelAnimationFrame', (id: number) => window.clearTimeout(id));
});

describe('LiveColorInput', () => {
  it('while dragging it changes only the CSS variables, once per frame, and does not commit', () => {
    const onCommit = vi.fn();
    render(<LiveColorInput colorKey="new_dxcc" label="Nuovo DXCC" value="#aa00aa" onCommit={onCommit} />);
    const input = screen.getByLabelText('Nuovo DXCC') as HTMLInputElement;
    fireEvent.input(input, { target: { value: '#112233' } });
    fireEvent.input(input, { target: { value: '#445566' } });
    expect(document.documentElement.style.getPropertyValue('--tag-new-dxcc')).toBe('');
    act(() => void vi.advanceTimersByTime(20));
    expect(document.documentElement.style.getPropertyValue('--tag-new-dxcc')).toBe('#445566');
    expect(document.documentElement.style.getPropertyValue('--tag-new-dxcc-ink')).toBe('#ffffff');
    expect(onCommit).not.toHaveBeenCalled();
  });

  it('commits once, with the final color, when the picker is closed (change event)', () => {
    const onCommit = vi.fn();
    render(<LiveColorInput colorKey="cq" label="CQ" value="#ffffff" onCommit={onCommit}>{(live) => <span data-testid="s" style={{ background: live }} />}</LiveColorInput>);
    const input = screen.getByLabelText('CQ') as HTMLInputElement;
    fireEvent.input(input, { target: { value: '#ffee00' } });
    expect(screen.getByTestId('s').style.background).toBe('rgb(255, 238, 0)');
    act(() => void input.dispatchEvent(new Event('change')));
    expect(onCommit).toHaveBeenCalledTimes(1);
    expect(onCommit).toHaveBeenCalledWith('#ffee00');
    expect(document.documentElement.style.getPropertyValue('--tag-cq')).toBe('#ffee00');
  });

  it('follows a color changed from outside (restore of the defaults)', () => {
    const { rerender } = render(<LiveColorInput colorKey="cq" label="CQ" value="#ffffff" onCommit={() => {}} />);
    rerender(<LiveColorInput colorKey="cq" label="CQ" value="#123456" onCommit={() => {}} />);
    expect((screen.getByLabelText('CQ') as HTMLInputElement).value).toBe('#123456');
  });
});
