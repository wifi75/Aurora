import { beforeEach, describe, expect, it, vi } from 'vitest';
import { MAX_LAYOUTS, MAX_NAME, applySnapshot, inkFor, isSnapshotKey, nameError, parseLayouts, takeSnapshot, type NamedLayout } from './namedLayouts';

function memory(initial: Record<string, string> = {}) {
  const m = new Map(Object.entries(initial));
  return {
    map: m,
    get length() {
      return m.size;
    },
    key: (i: number) => [...m.keys()][i] ?? null,
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
  };
}

const layout = (id: string, name: string, over: Partial<NamedLayout> = {}): NamedLayout => ({ id, name, color: null, data: { 'aurora-board': '{}' }, ...over });

describe('disposizioni con nome: quali voci contano', () => {
  it('prende le disposizioni di finestre, SSTV e contest e non il resto', () => {
    for (const k of ['aurora-board', 'aurora-bottom', 'aurora.digi.winw', 'aurora.band.cols', 'aurora.sat.layout', 'aurora.sstv.layout', 'aurora.contest.layout.arrl10.ssb']) expect(isSnapshotKey(k), k).toBe(true);
    for (const k of ['aurora-theme', 'aurora.layouts', 'aurora.layouts.show', 'aurora-lang', 'altro']) expect(isSnapshotKey(k), k).toBe(false);
  });
});

describe('fotografia e ripristino', () => {
  it('fotografa solo le voci di disposizione', () => {
    const s = memory({ 'aurora-board': 'A', 'aurora-theme': 'dark', 'aurora.sat.layout': 'S', 'aurora.layouts': '[]' });
    expect(takeSnapshot(s)).toEqual({ 'aurora-board': 'A', 'aurora.sat.layout': 'S' });
  });
  it('rimette la fotografia e toglie le disposizioni che non c\'erano (tornano quelle di partenza)', () => {
    const s = memory({ 'aurora-board': 'NUOVA', 'aurora.sat.layout': 'S', 'aurora-theme': 'dark' });
    applySnapshot(s, { 'aurora-board': 'VECCHIA' });
    expect(s.map.get('aurora-board')).toBe('VECCHIA');
    expect(s.map.has('aurora.sat.layout')).toBe(false);
    expect(s.map.get('aurora-theme')).toBe('dark');
  });
  it('non scrive voci che non sono di disposizione, nemmeno se stanno nella fotografia', () => {
    const s = memory();
    applySnapshot(s, { 'aurora-board': 'X', 'aurora-theme': 'light' });
    expect(s.map.has('aurora-theme')).toBe(false);
  });
});

describe('lettura delle disposizioni salvate', () => {
  it('vuoto o rotto: nessuna disposizione', () => {
    expect(parseLayouts(null)).toEqual([]);
    expect(parseLayouts('boh')).toEqual([]);
    expect(parseLayouts('{"a":1}')).toEqual([]);
  });
  it('tiene quelle buone e scarta le malformate', () => {
    const raw = JSON.stringify([
      layout('1', 'FT8', { color: '#AA00FF' }),
      { id: '2', name: '   ', color: null, data: {} },
      { id: '3', name: 'SSTV', color: 'rosso', data: { 'aurora.sstv.layout': '{}' } },
      { id: '1', name: 'Doppia', color: null, data: {} },
      'x',
    ]);
    const out = parseLayouts(raw);
    expect(out.map((l) => l.name)).toEqual(['FT8', 'SSTV']);
    expect(out[0]?.color).toBe('#aa00ff');
    expect(out[1]?.color).toBeNull();
  });
  it('ignora le chiavi che non sono di disposizione (un file portato dal server non puo\' scrivere altro)', () => {
    const out = parseLayouts(JSON.stringify([layout('1', 'FT8', { data: { 'aurora-board': 'ok', 'aurora-theme': 'x', 'altro': 'y' } })]));
    expect(out[0]?.data).toEqual({ 'aurora-board': 'ok' });
  });
  it('taglia il nome lungo e non supera il massimo', () => {
    const many = Array.from({ length: MAX_LAYOUTS + 5 }, (_, i) => layout(String(i), `D${i}`));
    expect(parseLayouts(JSON.stringify(many))).toHaveLength(MAX_LAYOUTS);
    expect(parseLayouts(JSON.stringify([layout('1', 'x'.repeat(60))]))[0]?.name).toHaveLength(MAX_NAME);
  });
});

describe('nome della disposizione', () => {
  const items = [layout('1', 'FT8'), layout('2', 'SSTV')];
  it('controlla vuoto, lungo e doppio', () => {
    expect(nameError(items, '   ')).toBe('empty');
    expect(nameError(items, 'x'.repeat(MAX_NAME + 1))).toBe('long');
    expect(nameError(items, 'ft8')).toBe('dup');
    expect(nameError(items, 'CW')).toBeNull();
  });
  it('rinominare se stessa non e\' un doppione', () => {
    expect(nameError(items, 'FT8', '1')).toBeNull();
    expect(nameError(items, 'sstv', '1')).toBe('dup');
  });
  it('non si aggiunge oltre il massimo', () => {
    const full = Array.from({ length: MAX_LAYOUTS }, (_, i) => layout(String(i), `D${i}`));
    expect(nameError(full, 'Nuova')).toBe('full');
    expect(nameError(full, 'D1', '1')).toBeNull();
  });
});

describe('colore del testo', () => {
  it('nero sui colori chiari, bianco sugli scuri', () => {
    expect(inkFor('#ffffff')).toBe('#101418');
    expect(inkFor('#f5deb3')).toBe('#101418');
    expect(inkFor('#000000')).toBe('#ffffff');
    expect(inkFor('#1d4ed8')).toBe('#ffffff');
  });
});

describe('archivio delle disposizioni (aggiungi, modifica, elimina, carica)', () => {
  beforeEach(() => {
    window.localStorage.clear();
    vi.resetModules();
  });
  it('aggiunge con la fotografia di adesso, modifica nome e colore, aggiorna ed elimina', async () => {
    window.localStorage.setItem('aurora-board', 'UNO');
    const m = await import('./namedLayouts');
    const st = m.useNamedLayouts;
    expect(st.getState().add('FT8', '#112233')).toBeNull();
    expect(st.getState().add('ft8', null)).toBe('dup');
    const id = st.getState().items[0]!.id;
    expect(st.getState().items[0]).toMatchObject({ name: 'FT8', color: '#112233', data: { 'aurora-board': 'UNO' } });
    // salvato nelle preferenze e riletto da zero
    expect(m.parseLayouts(window.localStorage.getItem(m.LAYOUTS_KEY))).toHaveLength(1);

    expect(st.getState().edit(id, { name: 'FT8 base', color: null })).toBeNull();
    expect(st.getState().items[0]).toMatchObject({ name: 'FT8 base', color: null });

    window.localStorage.setItem('aurora-board', 'DUE');
    st.getState().refresh(id);
    expect(st.getState().items[0]?.data['aurora-board']).toBe('DUE');

    st.getState().remove(id);
    expect(st.getState().items).toEqual([]);
    expect(m.parseLayouts(window.localStorage.getItem(m.LAYOUTS_KEY))).toEqual([]);
  });
  it('mostra i pulsanti solo se acceso, e di base e\' spento', async () => {
    const m = await import('./namedLayouts');
    expect(m.useNamedLayouts.getState().show).toBe(false);
    m.useNamedLayouts.getState().setShow(true);
    expect(window.localStorage.getItem(m.LAYOUTS_SHOW_KEY)).toBe('1');
  });
  it('carica una disposizione: rimette le voci, le altre tornano di partenza, poi ricarica la pagina', async () => {
    const m = await import('./namedLayouts');
    window.localStorage.setItem('aurora-board', 'A');
    m.useNamedLayouts.getState().add('A', null);
    const id = m.useNamedLayouts.getState().items[0]!.id;
    window.localStorage.setItem('aurora-board', 'B');
    window.localStorage.setItem('aurora.sat.layout', 'S');
    const reload = vi.fn();
    expect(await m.activateLayout(id, reload)).toBe(true);
    expect(window.localStorage.getItem('aurora-board')).toBe('A');
    expect(window.localStorage.getItem('aurora.sat.layout')).toBeNull();
    expect(window.localStorage.getItem(m.LAYOUTS_KEY)).not.toBeNull();
    expect(reload).toHaveBeenCalledTimes(1);
    expect(await m.activateLayout('inesistente', reload)).toBe(false);
    expect(reload).toHaveBeenCalledTimes(1);
  });
});
