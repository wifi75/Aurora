import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';
import { UpList } from './UpList';

describe('UpList (tendina verso l\'alto, #257)', () => {
  const opts = [85, 170, 450, 850];
  const setup = () => {
    const onChange = vi.fn();
    render(<UpList label="Shift" value={170} options={opts} format={(v) => `${v} Hz`} onChange={onChange} />);
    return onChange;
  };

  it('opens with a click and picks the last value (850 Hz)', () => {
    const onChange = setup();
    fireEvent.click(screen.getByRole('button', { name: 'Shift' }));
    fireEvent.mouseDown(screen.getByRole('option', { name: '850 Hz' }));
    expect(onChange).toHaveBeenCalledWith(850);
    expect(screen.queryByRole('listbox')).toBeNull();
  });

  it('works with the keyboard: End then Enter', () => {
    const onChange = setup();
    const btn = screen.getByRole('button', { name: 'Shift' });
    fireEvent.keyDown(btn, { key: 'ArrowDown' });
    fireEvent.keyDown(btn, { key: 'End' });
    fireEvent.keyDown(btn, { key: 'Enter' });
    expect(onChange).toHaveBeenCalledWith(850);
  });

  it('closes with Esc and does not call onChange for the same value', () => {
    const onChange = setup();
    const btn = screen.getByRole('button', { name: 'Shift' });
    fireEvent.click(btn);
    fireEvent.keyDown(btn, { key: 'Escape' });
    expect(screen.queryByRole('listbox')).toBeNull();
    fireEvent.click(btn);
    fireEvent.mouseDown(screen.getByRole('option', { name: '170 Hz' }));
    expect(onChange).not.toHaveBeenCalled();
  });
});
