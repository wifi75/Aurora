import { render, screen } from '@testing-library/react';
import userEvent from '@testing-library/user-event';
import { useState } from 'react';
import { describe, expect, it } from 'vitest';
import { ALL_QSL_COLUMNS, DEFAULT_QSL_COLUMNS, readQslColumns, saveQslColumns, withColumns, type QslColumn } from '../lib/logColumns';
import { QslColumnPicker } from './QslColumnPicker';

function memory(): Storage {
  const m = new Map<string, string>();
  return { getItem: (k) => m.get(k) ?? null, setItem: (k, v) => void m.set(k, v), removeItem: (k) => void m.delete(k), clear: () => m.clear(), key: () => null, length: 0 };
}

describe('logColumns', () => {
  it('starts with paper QSL and LoTW, remembers the choice and keeps the order', () => {
    const s = memory();
    expect(readQslColumns(s)).toEqual(DEFAULT_QSL_COLUMNS);
    saveQslColumns(s, ['eqsl.rcvd', 'qsl.sent', 'bogus' as QslColumn]);
    expect(readQslColumns(s)).toEqual(['qsl.sent', 'eqsl.rcvd']);
    s.setItem('aurora-log-qsl-columns', 'not json');
    expect(readQslColumns(s)).toEqual(DEFAULT_QSL_COLUMNS);
    expect(withColumns(['lotw.sent'], ['qsl.sent', 'qsl.rcvd'], true)).toEqual(['qsl.sent', 'qsl.rcvd', 'lotw.sent']);
    // i servizi solo di invio non hanno la ricevuta
    expect(ALL_QSL_COLUMNS).toContain('clublog.sent');
    expect(ALL_QSL_COLUMNS).not.toContain('clublog.rcvd');
  });
});

function Host() {
  const [cols, setCols] = useState<QslColumn[]>([...DEFAULT_QSL_COLUMNS]);
  return (
    <>
      <QslColumnPicker cols={cols} onChange={setCols} />
      <output data-testid="cols">{cols.join(',')}</output>
    </>
  );
}

describe('QslColumnPicker', () => {
  it('turns groups on and off and closes with Esc', async () => {
    render(<Host />);
    await userEvent.click(screen.getByTestId('qslcol-btn'));
    const upload = screen.getByRole('group', { name: /Invio/ });
    await userEvent.click(upload.querySelector('button') as HTMLButtonElement);
    expect(screen.getByTestId('cols')).toHaveTextContent('qsl.sent,qsl.rcvd,lotw.sent,lotw.rcvd,clublog.sent,hamqth.sent,hrdlog.sent');
    const lotw = screen.getByRole('group', { name: 'LoTW' });
    await userEvent.click(lotw.querySelectorAll('button')[1] as HTMLButtonElement);
    expect(screen.getByTestId('cols')).toHaveTextContent('qsl.sent,qsl.rcvd,clublog.sent,hamqth.sent,hrdlog.sent');
    await userEvent.keyboard('{Escape}');
    expect(screen.queryByRole('group', { name: 'LoTW' })).toBeNull();
    expect(screen.getByTestId('qslcol-btn')).toHaveFocus();
  });
});
