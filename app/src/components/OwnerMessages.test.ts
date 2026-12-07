import { afterEach, describe, expect, it } from 'vitest';
import { bytesHex, canonical, parseSigned, signText } from '../lib/ownerMessage';
import { noticeFor, type Messaggio } from './OwnerMessages';

const t = (k: string) => k;

async function keys() {
  const pair = (await crypto.subtle.generateKey({ name: 'Ed25519' }, true, ['sign', 'verify'])) as CryptoKeyPair;
  return { pair, pub: bytesHex(await crypto.subtle.exportKey('raw', pair.publicKey)) };
}

function v2(over: Record<string, unknown> = {}) {
  const m = parseSigned(JSON.stringify({ v: 2, titolo: { it: 'Ciao', en: 'Hi' }, testo: { it: 'Testo' }, dal: '2026-12-08T00:00:00Z', al: '2026-12-20T00:00:00Z', ...over }));
  if (typeof m === 'string') throw new Error(m);
  return canonical(m);
}

const row = (over: Partial<Messaggio>): Messaggio => ({ id: 'abcd1234', titolo: { it: 'Vecchio' }, testo: { it: 'x' }, link: '', tema: 'normale', ...over });

describe('messaggi dell autore nella finestra di Aurora', () => {
  afterEach(() => localStorage.clear());

  it('formato 2: solo con la firma giusta, e con pulsanti, posizione, misura e icona del messaggio', async () => {
    const { pair, pub } = await keys();
    const firmato = v2({ posizione: 'centro', misura: 'grande', icona: '🎄', pulsanti: [{ testo: { it: 'Sostieni' }, link: 'https://aurora.iu3wjq.com/sostieni/' }] });
    const firma = await signText(pair.privateKey, firmato);
    const n = await noticeFor(row({ firmato, firma }), 'it', t, pub);
    expect(n).toMatchObject({ title: 'Ciao', position: 'centro', size: { w: 480, h: 330 }, icon: '🎄', buttons: [{ label: 'Sostieni', link: 'https://aurora.iu3wjq.com/sostieni/' }] });
    expect(await noticeFor(row({ firmato: firmato.replace('Ciao', 'Falso'), firma }), 'it', t, pub)).toBeNull();
    expect(await noticeFor(row({ firmato, firma }), 'it', t)).toBeNull();
  });

  it('destinatari per lingua e «non mostrare piu» per serie', async () => {
    const { pair, pub } = await keys();
    const firmato = v2({ lingue: ['it'], serie: 'donazioni' });
    const firma = await signText(pair.privateKey, firmato);
    expect(await noticeFor(row({ firmato, firma }), 'fr', t, pub)).toBeNull();
    const n = await noticeFor(row({ firmato, firma }), 'it', t, pub);
    n?.never?.onClick();
    expect(await noticeFor(row({ firmato, firma }), 'it', t, pub)).toBeNull();
  });

  it('formato vecchio senza firma: solo i messaggi creati prima del 2026-12-08', async () => {
    expect(await noticeFor(row({ creato: '2026-11-30T10:00:00.000Z', link: 'https://aurora.iu3wjq.com/' }), 'it', t)).toMatchObject({ title: 'Vecchio', link: 'https://aurora.iu3wjq.com/' });
    expect(await noticeFor(row({ creato: '2026-12-09T10:00:00.000Z' }), 'it', t)).toBeNull();
    expect(await noticeFor(row({}), 'it', t)).toBeNull();
  });
});
