import { fireEvent, render, screen } from '@testing-library/react';
import { beforeEach, describe, expect, it, vi } from 'vitest';
import { useCqModifier } from '../lib/cqModifier';
import { CqModifierField } from './CqModifierField';

const setup = () => {
  const onApply = vi.fn();
  const onError = vi.fn();
  render(<CqModifierField myCall="IU3ABC" myGrid="IO91wm" disabled={false} onApply={onApply} onError={onError} />);
  return { onApply, onError };
};

beforeEach(() => {
  useCqModifier.setState({ last: '', presets: ['POTA', 'DX', 'SOTA'], labels: ['', '', ''] });
});

describe('tre tastini del CQ', () => {
  it('un clic usa il modificatore, un secondo clic torna al CQ normale', () => {
    const { onApply } = setup();
    fireEvent.click(screen.getByRole('button', { name: /POTA/ }));
    expect(onApply).toHaveBeenLastCalledWith('CQ POTA IU3ABC IO91');
    expect(screen.getAllByRole('button')[0]).toHaveAttribute('data-on', 'true');
    fireEvent.click(screen.getAllByRole('button')[0]!);
    expect(onApply).toHaveBeenLastCalledWith('');
  });

  it('non ha piu il campo di testo accanto ai tastini', () => {
    setup();
    expect(screen.queryByRole('textbox')).toBeNull();
    expect(screen.getAllByRole('button')).toHaveLength(3);
  });

  it('modifica etichetta e testo di un tastino', () => {
    const { onApply } = setup();
    fireEvent.contextMenu(screen.getAllByRole('button')[1]!);
    const [label, text] = screen.getAllByRole('textbox');
    fireEvent.change(label!, { target: { value: 'Parco' } });
    fireEvent.change(text!, { target: { value: 'wwff' } });
    fireEvent.click(screen.getByRole('button', { name: /Salva|Save/i }));
    expect(useCqModifier.getState().presets[1]).toBe('WWFF');
    expect(useCqModifier.getState().labels[1]).toBe('Parco');
    expect(screen.getByRole('button', { name: /WWFF/ })).toHaveTextContent('Parco');
    fireEvent.click(screen.getByRole('button', { name: /WWFF/ }));
    expect(onApply).toHaveBeenLastCalledWith('CQ WWFF IU3ABC IO91');
  });

  it('un testo non ammesso non cambia il tastino e avvisa', () => {
    const { onError } = setup();
    fireEvent.contextMenu(screen.getAllByRole('button')[0]!);
    const [, text] = screen.getAllByRole('textbox');
    fireEvent.change(text!, { target: { value: 'TROPPO' } });
    fireEvent.click(screen.getByRole('button', { name: /Salva|Save/i }));
    expect(useCqModifier.getState().presets[0]).toBe('POTA');
    expect(onError).toHaveBeenCalled();
  });
});
