import { describe, expect, it } from 'vitest';
import { pageForSpot, radioModeForSpot, writesSpotRadioMode, readOpenModePage, readSpotRadioMode, writeOpenModePage, writeSpotRadioMode } from './spotOptions';

describe('apri la pagina del modo', () => {
  it('di base e\' spento e si ricorda', () => {
    expect(readOpenModePage()).toBe(false);
    writeOpenModePage(true);
    expect(readOpenModePage()).toBe(true);
    writeOpenModePage(false);
    expect(readOpenModePage()).toBe(false);
  });

  it('porta alla pagina giusta per ogni modo', () => {
    expect(pageForSpot('cw', 'CW')).toBe('text');
    expect(pageForSpot('rtty', 'RTTY')).toBe('text');
    expect(pageForSpot(null, 'FT8')).toBe('main');
    expect(pageForSpot(null, 'ft4')).toBe('main');
    expect(pageForSpot(null, 'SSB')).toBe('none');
    expect(pageForSpot(null, null)).toBe('none');
  });
});

describe('modo della radio dallo spot (#175)', () => {
  it('di base e\' spenta e si ricorda', () => {
    expect(readSpotRadioMode()).toBe(false);
    writeSpotRadioMode(true);
    expect(readSpotRadioMode()).toBe(true);
    writeSpotRadioMode(false);
    expect(readSpotRadioMode()).toBe(false);
  });

  it('SSB in LSB sotto i 10 MHz, USB da 10 MHz in su e sui 60 m', () => {
    expect(radioModeForSpot('SSB', 3_750_000)).toBe('LSB');
    expect(radioModeForSpot('ssb', 7_150_000)).toBe('LSB');
    expect(radioModeForSpot('SSB', 5_357_000)).toBe('USB');
    expect(radioModeForSpot('SSB', 10_000_000)).toBe('USB');
    expect(radioModeForSpot('SSB', 14_200_000)).toBe('USB');
    expect(radioModeForSpot('SSB', 50_150_000)).toBe('USB');
  });

  it('CW, FM e AM come sono; i modi digitali e gli spot senza modo no', () => {
    expect(radioModeForSpot('CW', 7_020_000)).toBe('CW');
    expect(radioModeForSpot('FM', 29_600_000)).toBe('FM');
    expect(radioModeForSpot('AM', 7_150_000)).toBe('AM');
    expect(radioModeForSpot('FT8', 14_074_000)).toBeNull();
    expect(radioModeForSpot('RTTY', 14_080_000)).toBeNull();
    expect(radioModeForSpot(null, 14_200_000)).toBeNull();
  });

  it('si scrive con Hamlib, Cat4OM, OmniRig e TCI; non con FT-991(A) Link, HRD e senza CAT', () => {
    for (const b of ['hamlib', 'cat4om', 'omnirig', 'tci']) expect(writesSpotRadioMode(b)).toBe(true);
    for (const b of ['ft991link', 'hrd', 'none', undefined]) expect(writesSpotRadioMode(b)).toBe(false);
  });
});
