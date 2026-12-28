import { describe, expect, it } from 'vitest';
import { MSG_LANGS, MSG_SIZES, parseSigned } from '../lib/ownerMessage';
import { TEMPLATES } from './OwnerMessagesTab';

describe('modello «Donazioni» dei messaggi agli utenti', () => {
  const m = TEMPLATES.find((x) => x.id === 'donazioni');

  it('esiste ed e\' scritto in tutte le lingue, con il pulsante di PayPal', () => {
    expect(m).toBeTruthy();
    for (const l of MSG_LANGS) {
      expect((m!.title as Record<string, string>)[l]?.length).toBeGreaterThan(5);
      expect((m!.text as Record<string, string>)[l]?.length).toBeGreaterThan(100);
      expect(m!.extras!.buttons[0]!.testo[l]?.length).toBeGreaterThan(2);
    }
    expect(m!.extras!.buttons[0]!.link).toMatch(/^https:\/\/www\.paypal\.com\/donate\//);
  });

  it('e\' un messaggio valido per Aurora: limiti di lunghezza, icona, misura e serie', () => {
    const x = m!.extras!;
    const draft = {
      v: 2,
      titolo: m!.title,
      testo: m!.text,
      dal: '2026-12-28T08:00:00.000Z',
      al: '2027-01-05T08:00:00.000Z',
      prima_di: '',
      lingue: [],
      escludi: [],
      stile: m!.id,
      festa: m!.festive,
      posizione: x.position,
      misura: x.size,
      larghezza: x.w,
      altezza: x.h,
      icona: x.icon,
      pulsanti: x.buttons,
      serie: x.series(2026),
    };
    const out = parseSigned(JSON.stringify(draft));
    expect(typeof out).toBe('object');
    if (typeof out === 'object') {
      expect(out.pulsanti).toHaveLength(1);
      expect(out.larghezza).toBeGreaterThan(MSG_SIZES.grande.w);
      expect(out.altezza).toBeGreaterThan(MSG_SIZES.grande.h);
    }
  });

  it('gli altri modelli non portano icona, pulsanti ne\' serie', () => {
    for (const t of TEMPLATES.filter((x) => x.id !== 'donazioni')) expect(t.extras).toBeUndefined();
  });
});
