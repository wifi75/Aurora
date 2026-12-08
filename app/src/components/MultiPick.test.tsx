import { fireEvent, render, screen } from '@testing-library/react';
import { describe, expect, it } from 'vitest';
import { MultiPick } from './MultiPick';

const options = [
  { value: 'a', label: 'Alfa' },
  { value: 'b', label: 'Bravo' },
];

describe('MultiPick', () => {
  it('apre il menu su document.body (fuori dal pannello) e lo chiude con Esc o con un clic fuori', () => {
    const { container } = render(
      <div style={{ overflow: 'hidden' }}>
        <MultiPick label="Banda" allLabel="Tutte" options={options} selected={[]} onChange={() => {}} />
      </div>,
    );
    fireEvent.click(screen.getByRole('button', { name: 'Banda' }));
    const menu = screen.getByRole('group', { name: 'Banda' });
    expect(container.contains(menu)).toBe(false);
    expect(menu.parentElement).toBe(document.body);
    fireEvent.keyDown(document, { key: 'Escape' });
    expect(screen.queryByRole('group', { name: 'Banda' })).toBeNull();
    fireEvent.click(screen.getByRole('button', { name: 'Banda' }));
    fireEvent.pointerDown(document.body);
    expect(screen.queryByRole('group', { name: 'Banda' })).toBeNull();
  });
});
