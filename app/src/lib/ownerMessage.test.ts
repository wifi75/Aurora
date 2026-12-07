import { describe, expect, it } from 'vitest';
import { bytesHex, canonical, cardSize, forLang, MSG_LIMITS, parseSigned, signText, validIcon, verifySigned, type SignedMessage } from './ownerMessage';

const base = (over: Partial<SignedMessage> = {}): SignedMessage => {
  const m = parseSigned(
    JSON.stringify({ v: 2, titolo: { it: 'Prova' }, testo: { it: 'Testo' }, dal: '2026-12-08T00:00:00Z', al: '2026-12-10T00:00:00Z', ...over }),
  );
  if (typeof m === 'string') throw new Error(m);
  return m;
};

describe('messaggi firmati dell autore', () => {
  it('scadenza obbligatoria e al massimo 60 giorni', () => {
    expect(parseSigned(JSON.stringify({ v: 2, titolo: { it: 'a' }, testo: { it: 'b' }, dal: '2026-12-08T00:00:00Z' }))).toContain('scadenza');
    expect(parseSigned(JSON.stringify({ v: 2, titolo: { it: 'a' }, testo: { it: 'b' }, dal: '2026-12-08T00:00:00Z', al: '2027-03-08T00:00:00Z' }))).toContain('60');
  });

  it('destinatari per lingua: solo italiani, tutti tranne', () => {
    expect(forLang(base({ lingue: ['it'] }), 'it')).toBe(true);
    expect(forLang(base({ lingue: ['it'] }), 'fr')).toBe(false);
    expect(forLang(base({ escludi: ['it', 'fr'] }), 'fr')).toBe(false);
    expect(forLang(base({ escludi: ['it', 'fr'] }), 'de')).toBe(true);
    expect(forLang(base(), 'ru')).toBe(true);
    expect(parseSigned(JSON.stringify({ ...base(), lingue: ['it'], escludi: ['fr'] }))).toContain('non tutti e due');
  });

  it('misure: preset e valori liberi entro i limiti', () => {
    expect(cardSize(base({ misura: 'grande' }))).toEqual({ w: 480, h: 330 });
    expect(cardSize(base({ misura: 'libera', larghezza: 9999, altezza: 10 }))).toEqual({ w: MSG_LIMITS.wMax, h: MSG_LIMITS.hMin });
  });

  it('icone: emoji o immagini https solo dal sito o da GitHub; pulsanti al massimo 3 con https', () => {
    expect(validIcon('🎄')).toBe(true);
    expect(validIcon('https://aurora.iu3wjq.com/logo.png')).toBe(true);
    expect(validIcon('https://evil.example/x.png')).toBe(false);
    expect(validIcon('<img>')).toBe(false);
    const b = { testo: { it: 'Apri' }, link: 'https://aurora.iu3wjq.com/' };
    expect(parseSigned(JSON.stringify({ ...base(), pulsanti: [b, b, b, b] }))).toContain('3 pulsanti');
    expect(parseSigned(JSON.stringify({ ...base(), pulsanti: [{ ...b, link: 'javascript:alert(1)' }] }))).toContain('https');
  });

  it('la firma vale solo per il testo esatto e solo con la chiave giusta', async () => {
    const pair = (await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify'])) as CryptoKeyPair;
    const pub = bytesHex(await crypto.subtle.exportKey('raw', pair.publicKey));
    const text = canonical(base({ pulsanti: [{ testo: { it: 'Apri' }, link: 'https://aurora.iu3wjq.com/sostieni/' }] }));
    const sig = await signText(pair.privateKey, text);
    expect(await verifySigned(text, sig, pub)).toBe(true);
    expect(await verifySigned(text.replace('Prova', 'Truffa'), sig, pub)).toBe(false);
    expect(await verifySigned(text, sig)).toBe(false);
    expect(await verifySigned(text, 'zz', pub)).toBe(false);
    expect(parseSigned(text)).toEqual(base({ pulsanti: [{ testo: { it: 'Apri' }, link: 'https://aurora.iu3wjq.com/sostieni/' }] }));
  });
});
