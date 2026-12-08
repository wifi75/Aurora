import { afterEach, describe, expect, it, vi } from 'vitest';
import { auroraSilenced, BEAT_TTL_MS, LORENZO_BEAT_KEY, LORENZO_COVERED, lorenzoAlive, readMuteState, startLorenzoBeat } from './mute';
import { SOUND_EVENTS } from '../lib/soundAssign';
import { defaultLorenzoPrefs, kindSound, readLorenzoPrefs } from './model';

function memory(init: Record<string, string> = {}) {
  const m = new Map(Object.entries(init));
  return {
    getItem: (k: string) => m.get(k) ?? null,
    setItem: (k: string, v: string) => void m.set(k, v),
    removeItem: (k: string) => void m.delete(k),
    map: m,
  };
}

const NOW = 1_800_000_000_000;
const on = { lorenzoOn: true, muteAurora: true, beat: NOW - 1000, now: NOW };

describe('Lorenzo zittisce i suoni di Aurora solo quando e\' davvero aperto', () => {
  it('1. Lorenzo spento: Aurora suona', () => {
    expect(auroraSilenced('new_dxcc', { ...on, lorenzoOn: false })).toBe(false);
  });
  it('2. opzione accesa ma finestra mai aperta: Aurora suona', () => {
    expect(auroraSilenced('new_dxcc', { ...on, beat: null })).toBe(false);
  });
  it('3. finestra aperta: tacciono solo gli eventi coperti da Lorenzo', () => {
    for (const e of SOUND_EVENTS) expect(auroraSilenced(e, on)).toBe(LORENZO_COVERED.has(e));
    for (const e of ['cq', 'my_call', 'tx_msg', 'qso_logged', 'special_cq', 'alert_my_call', 'first_message', 'worked_call'] as const) expect(auroraSilenced(e, on)).toBe(false);
    expect(auroraSilenced(null, on)).toBe(false);
  });
  it('4. finestra chiusa normalmente: il battito si toglie e Aurora suona subito', () => {
    vi.useFakeTimers();
    vi.setSystemTime(NOW);
    const st = memory({ 'aurora-prefs': JSON.stringify({ lorenzo: true }) });
    const stop = startLorenzoBeat(st);
    expect(auroraSilenced('new_dxcc', readMuteState(st, NOW))).toBe(true);
    stop();
    expect(st.map.has(LORENZO_BEAT_KEY)).toBe(false);
    expect(auroraSilenced('new_dxcc', readMuteState(st, NOW))).toBe(false);
  });
  it('5. chiusura brusca: il battito scade e Aurora torna a suonare', () => {
    expect(lorenzoAlive(NOW - BEAT_TTL_MS + 1, NOW)).toBe(true);
    expect(lorenzoAlive(NOW - BEAT_TTL_MS, NOW)).toBe(false);
    expect(auroraSilenced('new_dxcc', { ...on, beat: NOW - 60_000 })).toBe(false);
    // un battito «nel futuro» (orologio cambiato) non zittisce per sempre
    expect(auroraSilenced('new_dxcc', { ...on, beat: NOW + 3_600_000 })).toBe(false);
  });
  it('6. interruttore spento: Aurora suona sempre', () => {
    expect(auroraSilenced('new_dxcc', { ...on, muteAurora: false })).toBe(false);
  });
  it('7. altro browser o telefono: senza battito nel suo archivio non tace', () => {
    const phone = memory({ 'aurora-prefs': JSON.stringify({ lorenzo: true }), 'aurora-lorenzo': JSON.stringify({ muteAurora: true }) });
    expect(auroraSilenced('new_dxcc', readMuteState(phone, NOW))).toBe(false);
    expect(LORENZO_BEAT_KEY.startsWith('aurora')).toBe(false);
  });
  it('readMuteState: interruttore acceso di fabbrica, spento se salvato spento', () => {
    const a = memory({ 'aurora-prefs': JSON.stringify({ lorenzo: true }), [LORENZO_BEAT_KEY]: String(NOW) });
    expect(readMuteState(a, NOW)).toEqual({ lorenzoOn: true, muteAurora: true, beat: NOW, now: NOW });
    const b = memory({ 'aurora-prefs': JSON.stringify({ lorenzo: true }), 'aurora-lorenzo': JSON.stringify({ muteAurora: false }), [LORENZO_BEAT_KEY]: String(NOW) });
    expect(readMuteState(b, NOW).muteAurora).toBe(false);
    expect(readMuteState(memory({ 'aurora-prefs': '{rotto', [LORENZO_BEAT_KEY]: 'x' }), NOW)).toEqual({ lorenzoOn: false, muteAurora: true, beat: null, now: NOW });
    expect(readMuteState(null, NOW).lorenzoOn).toBe(false);
  });
  afterEach(() => {
    vi.useRealTimers();
  });
});

describe('suono per tipo di avviso', () => {
  it('vuoto = suono generale; scelto = il suo', () => {
    const p = defaultLorenzoPrefs();
    expect(kindSound(p, 'dxcc')).toBe(p.soundId);
    p.rules.dxcc.soundId = 'msg-pop';
    expect(kindSound(p, 'dxcc')).toBe('msg-pop');
    expect(kindSound(p, 'grid')).toBe(p.soundId);
  });
  it('retrocompatibile: preferenze vecchie senza soundId per tipo, id con trattino accettati, id strani scartati', () => {
    const st = memory({ 'aurora-lorenzo': JSON.stringify({ soundId: 'msg-uhoh', rules: { dxcc: { sound: true }, grid: { soundId: 'msg-plop' }, zone: { soundId: '<x>' } } }) });
    const p = readLorenzoPrefs(st);
    expect(p.soundId).toBe('msg-uhoh');
    expect(p.rules.dxcc.sound).toBe(true);
    expect(p.rules.dxcc.soundId).toBe('');
    expect(p.rules.grid.soundId).toBe('msg-plop');
    expect(p.rules.zone.soundId).toBe('');
    expect(p.muteAurora).toBe(true);
  });
});
