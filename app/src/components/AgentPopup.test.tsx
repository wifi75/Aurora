import { act } from '@testing-library/react';
import { afterEach, describe, expect, it } from 'vitest';
import { linkHost, showAgentPopup } from './AgentPopup';

describe('cartolina dei messaggi', () => {
  afterEach(() => {
    document.body.innerHTML = '';
  });

  it('il nome del sito solo per indirizzi web veri', () => {
    expect(linkHost('https://aurora.iu3wjq.com/rapporti/v1/vai/abc')).toBe('aurora.iu3wjq.com');
    expect(linkHost('https://www.example.org/x')).toBe('example.org');
    expect(linkHost('')).toBe('');
    expect(linkHost(undefined)).toBe('');
    expect(linkHost('javascript:alert(1)')).toBe('');
  });

  it('un messaggio con collegamento mostra il sito e un pulsante che apre il link nel browser', async () => {
    const link = 'https://aurora.iu3wjq.com/rapporti/v1/vai/m1';
    await act(async () => {
      showAgentPopup({ kind: 'IU3WJQ', title: 'Titolo', text: 'Un testo molto lungo '.repeat(30), primary: 'Apri', secondary: 'Chiudi', link }, 20);
    });
    const links = [...document.querySelectorAll<HTMLAnchorElement>('.agent-card a')];
    expect(links.map((a) => a.getAttribute('href'))).toEqual([link, link]);
    expect(links.every((a) => a.target === '_blank')).toBe(true);
    expect(document.querySelector('.agent-card-link')?.textContent).toContain('aurora.iu3wjq.com');
    expect(document.querySelector('.agent-card-btn--main')?.textContent).toBe('Apri');
  });

  it('senza collegamento nessun link, solo il pulsante', async () => {
    await act(async () => {
      showAgentPopup({ kind: 'IU3WJQ', title: 'T', text: 'x', primary: 'OK', secondary: '' }, 20);
    });
    expect(document.querySelector('.agent-card a')).toBeNull();
    expect(document.querySelector('button.agent-card-btn--main')?.textContent).toBe('OK');
  });
});
