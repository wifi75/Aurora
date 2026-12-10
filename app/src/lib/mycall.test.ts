import { describe, expect, it } from 'vitest';
import { isCallToMe, isClosingMessage } from './mycall';

describe('isCallToMe', () => {
  it('is true when the first call of the message is mine', () => {
    expect(isCallToMe('AA1AA BB2BB -10', 'AA1AA')).toBe(true);
    expect(isCallToMe('AA1AA BB2BB KK00', 'AA1AA')).toBe(true);
    expect(isCallToMe('AA1AA BB2BB RR73', 'AA1AA')).toBe(true);
  });

  it('ignores case and surrounding spaces', () => {
    expect(isCallToMe('  aa1aa bb2bb -10 ', 'AA1AA')).toBe(true);
    expect(isCallToMe('AA1AA BB2BB -10', 'aa1aa')).toBe(true);
  });

  it('is false for my own transmissions, other stations and CQ calls', () => {
    expect(isCallToMe('BB2BB AA1AA -10', 'AA1AA')).toBe(false);
    expect(isCallToMe('CC3CC BB2BB -10', 'AA1AA')).toBe(false);
    expect(isCallToMe('CQ AA1AA FN42', 'AA1AA')).toBe(false);
  });

  it('is false without a known callsign, and never matches part of a call', () => {
    expect(isCallToMe('AA1AA BB2BB -10', '')).toBe(false);
    expect(isCallToMe('AA1AA BB2BB -10', undefined)).toBe(false);
    expect(isCallToMe('AA1AAX BB2BB -10', 'AA1AA')).toBe(false);
  });

  it('accepts a compound call addressed with its base call', () => {
    expect(isCallToMe('AA1AA/P BB2BB -10', 'AA1AA/P')).toBe(true);
  });

  it('recognizes non-standard calls in brackets, comparing base calls on both sides', () => {
    expect(isCallToMe('<EA8/IU3ABC> K1ABC -10', 'EA8/IU3ABC')).toBe(true);
    expect(isCallToMe('<EA8/IU3ABC> K1ABC -10', 'IU3ABC')).toBe(true);
    expect(isCallToMe('IU3ABC K1ABC -10', 'EA8/IU3ABC')).toBe(true);
    expect(isCallToMe('<IU3ABC> TX5/BB2BB RR73', 'IU3ABC')).toBe(true);
    expect(isCallToMe('<...> K1ABC -10', 'IU3ABC')).toBe(false);
    expect(isCallToMe('TX5/BB2BB <IU3ABC> -10', 'IU3ABC')).toBe(false);
    expect(isCallToMe('<EA8/IU3ABD> K1ABC -10', 'IU3ABC')).toBe(false);
  });
});

describe('isClosingMessage', () => {
  it('is true only for RR73 and 73 at the end', () => {
    expect(isClosingMessage('IU3ABC KC2NJ RR73')).toBe(true);
    expect(isClosingMessage('IU3ABC KC2NJ 73')).toBe(true);
    expect(isClosingMessage(' iu3abc kc2nj rr73 ')).toBe(true);
    expect(isClosingMessage('IU3ABC KC2NJ RRR')).toBe(false);
    expect(isClosingMessage('IU3ABC KC2NJ R-12')).toBe(false);
    expect(isClosingMessage('CQ KC2NJ FN20')).toBe(false);
  });
});
