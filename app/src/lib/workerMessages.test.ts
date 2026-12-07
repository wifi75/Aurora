import { describe, expect, it } from 'vitest';
import { firmaValida, leggiFirmato, perLingua } from '../../../servizi/rapporti/src/firmati';
import { bytesHex, canonical, parseSigned, signText, type SignedMessage } from './ownerMessage';

/** Prove del servizio dei messaggi (Worker `servizi/rapporti`): le stesse regole di Aurora e la compatibilita' con le versioni vecchie. */
describe('servizio dei messaggi, formato 2', () => {
  const msg = (over: Record<string, unknown> = {}): SignedMessage => {
    const m = parseSigned(JSON.stringify({ v: 2, titolo: { it: 'Ciao' }, testo: { it: 'Testo' }, dal: '2026-12-08T00:00:00Z', al: '2026-12-20T00:00:00Z', ...over }));
    if (typeof m === 'string') throw new Error(m);
    return m;
  };

  it('le versioni vecchie (senza lingua) ricevono solo i messaggi per tutti', () => {
    expect(perLingua([], [], '')).toBe(true);
    expect(perLingua(['it'], [], '')).toBe(false);
    expect(perLingua([], ['it'], '')).toBe(false);
    expect(perLingua(['it'], [], 'it')).toBe(true);
    expect(perLingua([], ['it', 'fr'], 'de')).toBe(true);
    expect(perLingua([], ['it', 'fr'], 'fr')).toBe(false);
  });

  it('legge il testo firmato di Aurora: date, destinatari, collegamento del primo pulsante per le versioni vecchie', () => {
    const f = leggiFirmato(canonical(msg({ lingue: ['it'], pulsanti: [{ testo: { it: 'Apri' }, link: 'https://aurora.iu3wjq.com/' }] })));
    expect(f).toMatchObject({ lingue: ['it'], escludi: [], link: 'https://aurora.iu3wjq.com/', al: '2026-12-20T00:00:00.000Z' });
    expect(leggiFirmato(JSON.stringify({ v: 2, titolo: { it: 'a' }, testo: { it: 'b' }, dal: '2026-12-08T00:00:00Z' }))).toContain('scadenza');
    expect(leggiFirmato('{"v":1}')).toBe('formato');
  });

  it('accetta solo la firma della chiave giusta sul testo esatto', async () => {
    const pair = (await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify'])) as CryptoKeyPair;
    const pub = bytesHex(await crypto.subtle.exportKey('raw', pair.publicKey));
    const text = canonical(msg());
    const sig = await signText(pair.privateKey, text);
    expect(await firmaValida(text, sig, pub)).toBe(true);
    expect(await firmaValida(text + ' ', sig, pub)).toBe(false);
    expect(await firmaValida(text, sig)).toBe(false);
  });
});
