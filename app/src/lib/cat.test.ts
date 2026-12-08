import { describe, expect, it } from 'vitest';
import type { CatCandidate, CatModel } from '../api/client';
import { CAT_MODES, DEFAULT_CAT, applyCandidate, catModesFor, catIssue, filterModels, isSerialPort, modelForCandidate, sameCat, visibleFields } from './cat';

const models: CatModel[] = [
  { id: 1, manufacturer: 'Hamlib', model: 'Dummy', status: 'Stable' },
  { id: 1029, manufacturer: 'Yaesu', model: 'FT-2000', status: 'Stable' },
  { id: 1040, manufacturer: 'Yaesu', model: 'FT-2000D', status: 'Stable' },
  { id: 1035, manufacturer: 'Yaesu', model: 'FT-991', status: 'Stable' },
  { id: 3073, manufacturer: 'Icom', model: 'IC-7300', status: 'Stable' },
];

const candidate: CatCandidate = {
  device_key: 'k',
  is_radio: true,
  protocol: 'newcat',
  rig_label: 'Yaesu FT-2000',
  rig_token: 'FT-2000',
  rig_model: null,
  alternatives: [],
  cat_port: 'COM5',
  other_ports: [],
  baud: 38400,
  civ_address: null,
  audio_input: null,
  audio_output: null,
  confidence: 90,
  evidence: 'nome',
};

describe('serial ports and validation', () => {
  it('tells a COM port from a network address', () => {
    expect(isSerialPort('COM3') && isSerialPort('com12') && isSerialPort('/dev/ttyUSB0')).toBe(true);
    expect(isSerialPort('localhost:4532') || isSerialPort('')).toBe(false);
  });

  it('accepts the base configuration and refuses what the core refuses', () => {
    expect(catIssue(DEFAULT_CAT)).toBeNull();
    expect(catIssue({ ...DEFAULT_CAT, port: 'COM3 & calc' })).toBe('bad_port');
    expect(catIssue({ ...DEFAULT_CAT, baud: 12345 })).toBe('bad_baud');
    expect(catIssue({ ...DEFAULT_CAT, poll_secs: 0 })).toBe('bad_poll');
    expect(catIssue({ ...DEFAULT_CAT, poll_secs: 100 })).toBe('bad_poll');
    expect(catIssue({ ...DEFAULT_CAT, data_bits: 9 })).toBe('bad_serial');
    expect(catIssue({ ...DEFAULT_CAT, ptt: 'rts' })).toBe('bad_ptt');
    expect(catIssue({ ...DEFAULT_CAT, ptt: 'rts', port: 'COM3' })).toBeNull();
    expect(catIssue({ ...DEFAULT_CAT, rig_name: 'x'.repeat(81) })).toBe('bad_rig_name');
  });
});

describe('the fields shown', () => {
  it('follow backend, port type and PTT method', () => {
    const f = visibleFields({ ...DEFAULT_CAT, port: 'COM3', ptt: 'dtr' }, undefined);
    expect([f.rig, f.baud, f.serial, f.pttPort, f.civ]).toEqual([true, true, true, true, false]);
    const net = visibleFields({ ...DEFAULT_CAT, port: '192.168.1.5:4532' }, undefined);
    expect([net.baud, net.serial]).toEqual([false, false]);
    const omni = visibleFields({ ...DEFAULT_CAT, backend: 'omnirig' }, undefined);
    expect([omni.rig, omni.port, omni.serial, omni.ptt, omni.poll, omni.split]).toEqual([false, false, false, false, false, true]);
    expect(visibleFields({ ...DEFAULT_CAT, port: 'COM3' }, models[4]).civ).toBe(true);
    // lo split vero e simulato c'e' anche con TCI e OmniRig; FT-991(A) Link solo simulato
    const tci = visibleFields({ ...DEFAULT_CAT, backend: 'tci' }, undefined);
    expect([tci.split, tci.splitRig, omni.splitRig]).toEqual([true, true, true]);
    const ft991 = visibleFields({ ...DEFAULT_CAT, backend: 'ft991link' }, undefined);
    expect([ft991.split, ft991.splitRig]).toEqual([true, false]);
  });

  it('show the Cat4OM fields only with Cat4OM, with real split and mode', () => {
    const c = visibleFields({ ...DEFAULT_CAT, backend: 'cat4om' }, undefined);
    expect([c.cat4om, c.rig, c.port, c.ptt, c.poll, c.tci, c.ft991]).toEqual([true, false, false, false, false, false, false]);
    expect([c.split, c.splitRig, c.catMode]).toEqual([true, true, true]);
    expect(visibleFields(DEFAULT_CAT, undefined).cat4om).toBe(false);
  });
});

describe('mode written to the radio (#129)', () => {
  it('keeps the factory choices and offers every new mode', () => {
    expect([DEFAULT_CAT.cat_mode, DEFAULT_CAT.cw_mode]).toEqual(['none', 'none']);
    expect(catModesFor('hamlib', 'none')).toEqual(['none', 'usb', 'data', 'lsb', 'data_lsb', 'cw', 'cw_r', 'rtty', 'rtty_r', 'fm', 'data_fm']);
    expect(CAT_MODES.slice(0, 3)).toEqual(['none', 'usb', 'data']);
  });

  it('hides what TCI cannot write, but never the saved choice', () => {
    expect(catModesFor('tci', 'data')).toEqual(['none', 'usb', 'data', 'lsb', 'data_lsb', 'cw', 'fm']);
    // #180: FM e FM dati; OmniRig non ha l'FM dati
    expect(catModesFor('ft991link', 'none').slice(-2)).toEqual(['fm', 'data_fm']);
    expect(catModesFor('omnirig', 'none')).not.toContain('data_fm');
    expect(catModesFor('omnirig', 'data_fm')).toContain('data_fm');
    expect(catModesFor('tci', 'cw_r')).toContain('cw_r');
  });
});

describe('Cat4OM settings', () => {
  it('have the documented defaults and the same checks as the core', () => {
    // come il core: gestione 17300 e scoperta automatica di gruppo e porta Control (il vecchio 17301 non c'e' piu')
    expect([DEFAULT_CAT.cat4om_management, DEFAULT_CAT.cat4om_group, DEFAULT_CAT.cat4om_address, DEFAULT_CAT.cat4om_key, DEFAULT_CAT.cat4om_radio]).toEqual([
      '127.0.0.1:17300',
      '',
      '',
      '',
      '',
    ]);
    const base = { ...DEFAULT_CAT, backend: 'cat4om' as const };
    expect(catIssue(base)).toBeNull();
    expect(catIssue({ ...base, cat4om_address: '192.168.1.20:17302', cat4om_key: 'chiave di prova', cat4om_radio: 'run' })).toBeNull();
    expect(catIssue({ ...base, cat4om_address: '127.0.0.1:17301 x' })).toBe('bad_cat4om_address');
    expect(catIssue({ ...base, cat4om_management: '127.0.0.1:17300 x' })).toBe('bad_cat4om_management');
    expect(catIssue({ ...base, cat4om_management: '' })).toBeNull();
    expect(catIssue({ ...base, cat4om_group: 'Main Station' })).toBeNull();
    expect(catIssue({ ...base, cat4om_group: 'a\tb' })).toBe('bad_cat4om_group');
    expect(catIssue({ ...base, cat4om_group: 'g'.repeat(65) })).toBe('bad_cat4om_group');
    expect(catIssue({ ...base, cat4om_key: 'a\nb' })).toBe('bad_cat4om_key');
    expect(catIssue({ ...base, cat4om_key: 'x'.repeat(129) })).toBe('bad_cat4om_key');
    expect(catIssue({ ...base, cat4om_radio: 'x'.repeat(65) })).toBe('bad_cat4om_radio');
  });
});

describe('Ham Radio Deluxe settings', () => {
  it('show only the HRD fields, with the defaults and the checks', () => {
    const c = visibleFields({ ...DEFAULT_CAT, backend: 'hrd' }, undefined);
    expect([c.hrd, c.rig, c.port, c.ptt, c.poll, c.tci, c.cat4om]).toEqual([true, false, false, false, false, false, false]);
    expect(visibleFields(DEFAULT_CAT, undefined).hrd).toBe(false);
    expect([DEFAULT_CAT.hrd_host, DEFAULT_CAT.hrd_port, DEFAULT_CAT.hrd_radio]).toEqual(['127.0.0.1', 7809, '']);
    const base = { ...DEFAULT_CAT, backend: 'hrd' as const };
    expect(catIssue(base)).toBeNull();
    expect(catIssue({ ...base, hrd_host: '192.168.1.20', hrd_radio: 'IC-7300' })).toBeNull();
    expect(catIssue({ ...base, hrd_host: '127.0.0.1 x' })).toBe('bad_hrd_host');
    expect(catIssue({ ...base, hrd_port: 0 })).toBe('bad_hrd_port');
    expect(catIssue({ ...base, hrd_port: 70000 })).toBe('bad_hrd_port');
    expect(catIssue({ ...base, hrd_radio: 'a	b' })).toBe('bad_hrd_radio');
    expect(catIssue({ ...base, hrd_radio: 'x'.repeat(65) })).toBe('bad_hrd_radio');
  });
});

describe('model search', () => {
  it('finds by words in any order, ignoring dashes and case', () => {
    expect(filterModels(models, 'yaesu 2000').map((m) => m.id)).toEqual([1029, 1040]);
    expect(filterModels(models, 'ft2000').map((m) => m.id)).toEqual([1029, 1040]);
    expect(filterModels(models, 'IC 7300').map((m) => m.id)).toEqual([3073]);
    expect(filterModels(models, '').length).toBe(5);
    expect(filterModels(models, 'zzz')).toEqual([]);
  });

  it('resolves a detected radio to the exact model first', () => {
    expect(modelForCandidate(models, candidate)?.id).toBe(1029);
    expect(modelForCandidate(models, { ...candidate, rig_token: 'FT-991' })?.id).toBe(1035);
    expect(modelForCandidate(models, { ...candidate, rig_model: 3073 })?.id).toBe(3073);
    expect(modelForCandidate(models, { ...candidate, rig_token: '' })).toBeUndefined();
  });

  it('brings a detected radio into the draft without touching the rest', () => {
    const base = { ...DEFAULT_CAT, split: 'rig' as const, poll_secs: 5 };
    const next = applyCandidate(base, candidate, models[1]);
    expect(next).toMatchObject({ model: 1029, rig_name: 'Yaesu FT-2000', port: 'COM5', baud: 38400, split: 'rig', poll_secs: 5 });
    expect(sameCat(base, next)).toBe(false);
    expect(sameCat(base, { ...base })).toBe(true);
  });
});

import { parseCivText } from './cat';
describe('parseCivText', () => {
  it('legge esadecimale e decimale', () => {
    expect(parseCivText('B2')).toBe(178);
    expect(parseCivText('b2h')).toBe(178);
    expect(parseCivText('0xB2')).toBe(178);
    expect(parseCivText('88')).toBe(88);
    expect(parseCivText('88h')).toBe(136);
    expect(parseCivText('')).toBe(0);
    expect(parseCivText('300')).toBeNull();
    expect(parseCivText('zz')).toBeNull();
  });
});
