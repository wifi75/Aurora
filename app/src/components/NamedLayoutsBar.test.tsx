import { act, fireEvent, render, screen } from '@testing-library/react';
import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { NamedLayoutsGroup } from '../settings/NamedLayouts';
import { LAYOUTS_KEY, parseLayouts, useNamedLayouts } from '../lib/namedLayouts';
import { NamedLayoutsBar, layoutButtonStyle } from './NamedLayoutsBar';

const reset = () => {
  window.localStorage.clear();
  useNamedLayouts.setState({ items: [], show: false });
};

describe('barra delle disposizioni con nome', () => {
  beforeEach(reset);
  afterEach(() => vi.restoreAllMocks());

  it('di base non si vede: e\' un\'opzione spenta', () => {
    useNamedLayouts.getState().add('FT8', null);
    const { container } = render(<NamedLayoutsBar />);
    expect(container.querySelector('.lay-bar')).toBeNull();
  });

  it('acceso mostra un pulsante per disposizione, col suo colore, e il «+»', () => {
    useNamedLayouts.getState().add('FT8', '#1d4ed8');
    useNamedLayouts.getState().add('SSTV', null);
    act(() => useNamedLayouts.getState().setShow(true));
    const { container } = render(<NamedLayoutsBar />);
    const names = [...container.querySelectorAll('.lay-btn:not(.lay-btn--add)')].map((b) => b.textContent);
    expect(names).toEqual(['FT8', 'SSTV']);
    const ft8 = container.querySelector('.lay-btn') as HTMLElement;
    expect(ft8.style.background).toBe('rgb(29, 78, 216)');
    expect(ft8.style.color).toBe('rgb(255, 255, 255)');
    expect((container.querySelectorAll('.lay-btn')[1] as HTMLElement).getAttribute('style')).toBeNull();
    expect(container.querySelector('.lay-btn--add')).not.toBeNull();
  });

  it('il «+» chiede il nome e salva la disposizione di adesso', () => {
    window.localStorage.setItem('aurora-board', 'UNO');
    act(() => useNamedLayouts.getState().setShow(true));
    vi.spyOn(window, 'prompt').mockReturnValue('  CW  ');
    const { container } = render(<NamedLayoutsBar />);
    fireEvent.click(container.querySelector('.lay-btn--add') as HTMLElement);
    expect(useNamedLayouts.getState().items.map((l) => l.name)).toEqual(['CW']);
    expect(parseLayouts(window.localStorage.getItem(LAYOUTS_KEY))[0]?.data).toEqual({ 'aurora-board': 'UNO' });
    // annullando non salva niente
    vi.spyOn(window, 'prompt').mockReturnValue(null);
    fireEvent.click(container.querySelector('.lay-btn--add') as HTMLElement);
    expect(useNamedLayouts.getState().items).toHaveLength(1);
  });

  it('lo stile senza colore e\' quello di tutti i pulsanti', () => {
    expect(layoutButtonStyle(null)).toBeUndefined();
    expect(layoutButtonStyle('#ffffff')).toMatchObject({ background: '#ffffff', color: '#101418' });
  });
});

describe('gestione nelle Impostazioni', () => {
  beforeEach(reset);
  afterEach(() => vi.restoreAllMocks());

  it('l\'interruttore accende i pulsanti', () => {
    render(<NamedLayoutsGroup />);
    const box = screen.getAllByRole('checkbox')[0] as HTMLInputElement;
    expect(box.checked).toBe(false);
    fireEvent.click(box);
    expect(useNamedLayouts.getState().show).toBe(true);
  });

  it('aggiunge con nome e colore, poi modifica il nome, toglie il colore ed elimina', () => {
    render(<NamedLayoutsGroup />);
    fireEvent.change(screen.getByPlaceholderText('Nome (per esempio FT8)'), { target: { value: 'FT8' } });
    fireEvent.change(document.querySelector('.lay-new input[type="color"]') as HTMLElement, { target: { value: '#ff8800' } });
    fireEvent.click(screen.getByRole('button', { name: 'Salva' }));
    expect(useNamedLayouts.getState().items[0]).toMatchObject({ name: 'FT8', color: '#ff8800' });

    const name = document.querySelector('.lay-row-name') as HTMLInputElement;
    fireEvent.change(name, { target: { value: 'FT8 contest' } });
    fireEvent.blur(name);
    expect(useNamedLayouts.getState().items[0]?.name).toBe('FT8 contest');

    fireEvent.click(screen.getByRole('button', { name: 'Senza colore' }));
    expect(useNamedLayouts.getState().items[0]?.color).toBeNull();

    vi.spyOn(window, 'confirm').mockReturnValueOnce(false).mockReturnValueOnce(true);
    fireEvent.click(screen.getByRole('button', { name: 'Elimina' }));
    expect(useNamedLayouts.getState().items).toHaveLength(1);
    fireEvent.click(screen.getByRole('button', { name: 'Elimina' }));
    expect(useNamedLayouts.getState().items).toHaveLength(0);
  });

  it('un nome gia\' usato non si accetta e il campo torna com\'era', () => {
    useNamedLayouts.getState().add('FT8', null);
    useNamedLayouts.getState().add('SSTV', null);
    render(<NamedLayoutsGroup />);
    const second = document.querySelectorAll('.lay-row-name')[1] as HTMLInputElement;
    fireEvent.change(second, { target: { value: 'ft8' } });
    fireEvent.blur(second);
    expect(useNamedLayouts.getState().items.map((l) => l.name)).toEqual(['FT8', 'SSTV']);
    expect(second.value).toBe('SSTV');
  });

  it('«Aggiorna» rimette la fotografia di adesso', () => {
    window.localStorage.setItem('aurora-board', 'UNO');
    useNamedLayouts.getState().add('FT8', null);
    window.localStorage.setItem('aurora-board', 'DUE');
    render(<NamedLayoutsGroup />);
    fireEvent.click(screen.getByRole('button', { name: 'Aggiorna con la disposizione attuale' }));
    expect(useNamedLayouts.getState().items[0]?.data['aurora-board']).toBe('DUE');
  });
});
