import { describe, expect, it } from 'vitest';
import type { FrequencyEntry } from '../api/client';
import { bandPlanRows } from './bandplan';
import { lastDial, rememberSstvDial, targetDial } from './modeRetune';

const row = (band: string, mode: string, hz: number, region: FrequencyEntry['region'] = 'ALL', preferred = true): FrequencyEntry => ({ band, mode, hz, region, preferred });
const MSK: FrequencyEntry[] = [row('6m', 'MSK144', 50_260_000, 'R2'), row('6m', 'MSK144', 50_260_000, 'R3'), row('6m', 'MSK144', 50_380_000, 'R1'), row('2m', 'MSK144', 144_150_000)];
const FT8: FrequencyEntry[] = [row('20m', 'FT8', 14_074_000), row('15m', 'FT8', 21_074_000), row('6m', 'FT8', 50_313_000), row('2m', 'FT8', 144_174_000)];

describe('targetDial con il piano SSTV', () => {
  const SSTV = bandPlanRows('SSTV');
  it('da FT8 si va alla frequenza SSTV della stessa banda', () => {
    expect(targetDial(SSTV, 'R1', 14_074_000)).toBe(14_230_000);
    expect(targetDial(SSTV, 'R1', 7_074_000)).toBe(7_165_000);
    expect(targetDial(SSTV, 'R1', 21_074_000)).toBe(21_340_000);
    expect(targetDial(SSTV, 'R1', 28_074_000)).toBe(28_680_000);
    expect(targetDial(SSTV, 'R1', 3_573_000)).toBe(3_735_000);
  });
  it('gia sulla frequenza SSTV o in una banda senza SSTV la radio resta', () => {
    expect(targetDial(SSTV, 'R1', 14_230_000)).toBeNull();
    expect(targetDial(SSTV, 'R1', 10_136_000)).toBeNull();
    expect(targetDial(SSTV, 'R1', 18_100_000)).toBeNull();
  });
});

describe('targetDial', () => {
  it('MSK144 dai 15 m va ai 6 m, sulla frequenza della Regione scelta', () => {
    expect(targetDial(MSK, 'R1', 21_074_000)).toBe(50_380_000);
    expect(targetDial(MSK, 'R2', 21_074_000)).toBe(50_260_000);
    expect(targetDial(MSK, 'R3', 21_074_000)).toBe(50_260_000);
    // con «tutte» la prima per frequenza
    expect(targetDial(MSK, 'ALL', 21_074_000)).toBe(50_260_000);
  });

  it('se la banda di adesso ha il modo si resta sulla banda', () => {
    // da MSK144 (6 m) a FT8: la banda e la stessa
    expect(targetDial(FT8, 'R1', 50_380_000)).toBe(50_313_000);
    // FT8 -> FT4 sui 20 m
    expect(targetDial([row('20m', 'FT4', 14_080_000)], 'ALL', 14_074_000)).toBe(14_080_000);
  });

  it('gia su una frequenza del modo non si muove', () => {
    expect(targetDial(MSK, 'R1', 50_380_000)).toBeNull();
    expect(targetDial(FT8, 'ALL', 14_074_000)).toBeNull();
  });

  it('FST4 dai 20 m non salta a 136 kHz: la radio resta ferma', () => {
    const fst4 = [row('2200m', 'FST4', 136_000), row('630m', 'FST4', 474_200), row('160m', 'FST4', 1_839_000)];
    expect(targetDial(fst4, 'ALL', 14_028_030)).toBeNull();
    // sulla banda che ha la riga si va li'
    expect(targetDial(fst4, 'ALL', 1_840_000)).toBe(1_839_000);
  });

  it('senza righe o senza frequenza della radio non si muove', () => {
    expect(targetDial([], 'ALL', 14_074_000)).toBeNull();
    expect(targetDial(MSK, 'ALL', 0)).toBeNull();
  });

  it('con una regione senza righe del modo si usano tutte', () => {
    expect(targetDial([row('6m', 'MSK144', 50_380_000, 'R1')], 'R2', 21_074_000)).toBe(50_380_000);
  });
});

describe('ultima frequenza SSTV (#242)', () => {
  it('si ricorda solo una frequenza del piano SSTV', () => {
    localStorage.clear();
    rememberSstvDial(14_074_000);
    expect(lastDial('sstv')).toBe(0);
    rememberSstvDial(14_230_000);
    expect(lastDial('sstv')).toBe(14_230_000);
    rememberSstvDial(0);
    expect(lastDial('sstv')).toBe(14_230_000);
  });
});
