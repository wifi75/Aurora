import { beforeEach, describe, expect, it, vi } from 'vitest';

vi.mock('../api/client', () => ({ putBandFilters: vi.fn(async () => undefined) }));

import type { DecodedMessage } from '../api/schemas';
import { applyActivityFilters, applyFilters, defaultFilters, hasActiveFilters, listFilters, useFilterPause, useFilters } from './filters';
import { PRESET_COUNT, presetEngineChanges, readPresets, unconfirmedFromEngine, usePresets } from './filterPresets';

const msg = (text: string, extra: Partial<DecodedMessage> = {}): DecodedMessage => ({ text, snr: -10, ...extra }) as DecodedMessage;
const ctx = { band: null, isToMe: () => false, distance: () => null };
const list = (filters: ReturnType<typeof defaultFilters>) => applyActivityFilters(applyFilters(rows, filters, null), filters, ctx).map((d) => d.text);
const rows = [msg('CQ IU3ABC JN45'), msg('IU3ABC JA1XYZ -05', { tag: undefined }), msg('CQ JA1XYZ PM95')];

describe('filtri in pausa di Attivita di banda', () => {
  beforeEach(() => {
    localStorage.clear();
    useFilters.setState({ filters: defaultFilters() });
    useFilterPause.setState({ paused: false });
    usePresets.setState({ slots: Array.from({ length: PRESET_COUNT }, () => null) });
  });

  it('con i filtri attivi la lista e ristretta, in pausa mostra tutto e i filtri restano', () => {
    useFilters.getState().set({ only: 'cq', hideCalls: ['JA*'] });
    const f = useFilters.getState().filters;
    expect(hasActiveFilters(f)).toBe(true);
    expect(list(f)).toEqual(['CQ IU3ABC JN45']);
    useFilterPause.getState().setPaused(true);
    const paused = listFilters(useFilters.getState().filters, useFilterPause.getState().paused);
    expect(list(paused)).toEqual(rows.map((r) => r.text));
    // i filtri veri (usati da Automazioni e notifiche) non sono toccati
    expect(useFilters.getState().filters.only).toBe('cq');
    expect(useFilters.getState().filters.hideCalls).toEqual(['JA*']);
    expect(useFilters.getState().filters.bypass).toBe(false);
    // riattivando tornano a valere
    useFilterPause.getState().setPaused(false);
    const back = listFilters(useFilters.getState().filters, useFilterPause.getState().paused);
    expect(list(back)).toEqual(['CQ IU3ABC JN45']);
  });

  it('senza filtri attivi il pulsante non serve', () => {
    expect(hasActiveFilters(defaultFilters())).toBe(false);
    expect(hasActiveFilters({ ...defaultFilters(), highlightCalls: ['JA*'] })).toBe(false);
  });

  it('un cambio dei filtri termina la pausa', () => {
    useFilters.getState().set({ minSnr: -20 });
    useFilterPause.getState().setPaused(true);
    useFilters.getState().set({ hasGrid: true });
    expect(useFilterPause.getState().paused).toBe(false);
  });

  it('la pausa non si salva e all avvio i filtri sono attivi', async () => {
    useFilters.getState().set({ only: 'cq' });
    useFilterPause.getState().setPaused(true);
    expect(Object.keys(localStorage).some((k) => /paus/i.test(k))).toBe(false);
    expect(Object.values(localStorage).some((v) => /"paused"/.test(String(v)))).toBe(false);
    vi.resetModules();
    const fresh = await import('./filters');
    expect(fresh.useFilterPause.getState().paused).toBe(false);
    expect(fresh.useFilters.getState().filters.only).toBe('cq');
  });
});

describe('preset dei filtri', () => {
  beforeEach(() => {
    localStorage.clear();
    useFilters.setState({ filters: defaultFilters() });
    useFilterPause.setState({ paused: false });
    usePresets.setState({ slots: Array.from({ length: PRESET_COUNT }, () => null) });
  });

  it('un posto vuoto non si applica', () => {
    expect(usePresets.getState().apply(0)).toBeNull();
  });

  it('salva i filtri attuali, si riapplica e sopravvive al riavvio', () => {
    useFilters.getState().set({ only: 'cq', hideContinents: ['EU'], minSnr: -15 });
    usePresets.getState().save(1);
    useFilters.getState().reset();
    expect(hasActiveFilters(useFilters.getState().filters)).toBe(false);
    expect(usePresets.getState().apply(1)).not.toBeNull();
    const f = useFilters.getState().filters;
    expect(f.only).toBe('cq');
    expect(f.hideContinents).toEqual(['EU']);
    expect(f.minSnr).toBe(-15);
    // il primo posto resta vuoto; i preset si rileggono dall'archivio
    expect(usePresets.getState().apply(0)).toBeNull();
    const again = readPresets(localStorage);
    expect(again[0]).toBeNull();
    expect(again[1]?.hideContinents).toEqual(['EU']);
  });

  it('applicare un preset non cambia il bypass e termina la pausa', () => {
    useFilters.getState().set({ only: 'cq' });
    usePresets.getState().save(0);
    useFilters.getState().set({ bypass: true });
    useFilterPause.getState().setPaused(true);
    usePresets.getState().apply(0);
    expect(useFilters.getState().filters.bypass).toBe(true);
    expect(useFilterPause.getState().paused).toBe(false);
  });

  it('«non confermato = nuovo» (#183): spento di fabbrica, salvato nel preset con lo stato del motore', () => {
    expect(defaultFilters().unconfirmedDxcc).toBe(false);
    expect(defaultFilters().unconfirmedGrid).toBe(false);
    // non restringe la lista: da solo non accende il pulsante dei filtri
    expect(hasActiveFilters({ ...defaultFilters(), unconfirmedDxcc: true, unconfirmedGrid: true })).toBe(false);
    usePresets.getState().save(0, unconfirmedFromEngine({ newDXCCUnconfirmed: 'true', newGridUnconfirmed: 'false' }));
    const again = readPresets(localStorage);
    expect(again[0]?.unconfirmedDxcc).toBe(true);
    expect(again[0]?.unconfirmedGrid).toBe(false);
    expect(presetEngineChanges(again[0]!)).toEqual({ newDXCCUnconfirmed: 'true', newGridUnconfirmed: 'false' });
  });

  it('un preset vecchio senza le due voci resta valido e le ha spente', () => {
    localStorage.setItem('aurora-filter-presets', JSON.stringify([{ only: 'cq', hideContinents: ['EU'] }, null]));
    const old = readPresets(localStorage);
    expect(old[0]?.only).toBe('cq');
    expect(old[0]?.unconfirmedDxcc).toBe(false);
    expect(old[0]?.unconfirmedGrid).toBe(false);
    expect(presetEngineChanges(old[0]!)).toEqual({ newDXCCUnconfirmed: 'false', newGridUnconfirmed: 'false' });
    // senza lo stato del motore il salvataggio non inventa niente
    usePresets.getState().save(1);
    expect(usePresets.getState().slots[1]?.unconfirmedDxcc).toBe(false);
  });
});
