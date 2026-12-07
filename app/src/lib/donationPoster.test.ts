import { afterEach, beforeEach, describe, expect, it, vi } from 'vitest';
import { DONATION_MAX_SHOWS, DONATION_PAUSE_MS, donationDue, markDonated, markDonationShown, readDonationState } from './donationPoster';

describe('locandina delle donazioni', () => {
  beforeEach(() => {
    localStorage.clear();
    vi.useFakeTimers();
    vi.setSystemTime(new Date('2026-12-08T10:00:00Z'));
  });
  afterEach(() => vi.useRealTimers());

  it('alla prima apertura dopo l aggiornamento compare subito', () => {
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(true);
  });

  it('dopo «Magari piu tardi» ricompare solo dopo 3 mesi', () => {
    markDonationShown(Date.now(), localStorage);
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(false);
    vi.setSystemTime(Date.now() + DONATION_PAUSE_MS - 1);
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(false);
    vi.setSystemTime(Date.now() + 1);
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(true);
  });

  it('al massimo 4 comparse in tutto', () => {
    for (let i = 0; i < DONATION_MAX_SHOWS; i++) {
      expect(donationDue(readDonationState(localStorage), Date.now())).toBe(true);
      markDonationShown(Date.now(), localStorage);
      vi.setSystemTime(Date.now() + DONATION_PAUSE_MS);
    }
    expect(readDonationState(localStorage).shown).toBe(4);
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(false);
  });

  it('«Ho gia donato»: mai piu', () => {
    markDonationShown(Date.now(), localStorage);
    markDonated(localStorage);
    vi.setSystemTime(Date.now() + 10 * DONATION_PAUSE_MS);
    expect(donationDue(readDonationState(localStorage), Date.now())).toBe(false);
  });

  it('un archivio rovinato vale come nuovo', () => {
    localStorage.setItem('aurora-locandina-donazioni', '{rotto');
    expect(readDonationState(localStorage)).toEqual({ shown: 0, nextAt: 0, donated: false });
  });
});
