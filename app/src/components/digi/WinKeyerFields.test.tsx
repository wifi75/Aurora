import { render, screen, fireEvent, waitFor } from '@testing-library/react';
import { describe, expect, it, vi } from 'vitest';

vi.mock('../../api/client', async (importOriginal) => ({
  ...(await importOriginal<typeof import('../../api/client')>()),
  getCatPorts: () => Promise.resolve([{ port: 'COM5', name: 'Silicon Labs CP210x', virtual: false }]),
}));
import type { DigiSettings } from '../../api/client';
import { WinKeyerFields } from './WinKeyerFields';

const base = { cw_output: 'audio' } as unknown as DigiSettings;

describe('uscita CW «Linea DTR/RTS» (#250)', () => {
  it('si sceglie dall\'elenco delle uscite e salva', () => {
    const onSave = vi.fn();
    render(<WinKeyerFields settings={base} onSave={onSave} />);
    fireEvent.change(screen.getAllByRole('combobox')[0]!, { target: { value: 'line' } });
    expect(onSave).toHaveBeenCalledWith({ cw_output: 'line' });
  });

  it('con la linea scelta mostra porta e linea e li salva', async () => {
    const onSave = vi.fn();
    const s = { cw_output: 'line', cw_line: { port: '', line: 'dtr' } } as unknown as DigiSettings;
    render(<WinKeyerFields settings={s} onSave={onSave} />);
    const boxes = screen.getAllByRole('combobox');
    expect(boxes.length).toBe(3);
    await waitFor(() => expect(screen.getByRole('option', { name: /COM5/ })).toBeTruthy());
    fireEvent.change(boxes[1]!, { target: { value: 'COM5' } });
    expect(onSave).toHaveBeenCalledWith({ cw_line: { port: 'COM5', line: 'dtr' } });
    fireEvent.change(boxes[2]!, { target: { value: 'rts' } });
    expect(onSave).toHaveBeenCalledWith({ cw_line: { port: '', line: 'rts' } });
  });

  it('senza la linea scelta non mostra la porta del tasto', () => {
    render(<WinKeyerFields settings={base} onSave={vi.fn()} />);
    expect(screen.getAllByRole('combobox').length).toBe(1);
  });
});
