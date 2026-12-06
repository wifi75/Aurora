import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';

// i fogli di stile si leggono dal disco (le prove girano dalla cartella `app`)
const adattabile = readFileSync('src/styles/stazione-adattabile.css', 'utf8');

describe('Stazione sotto 64rem', () => {
  it('gives the page and the board a height chain between the phone threshold and 64rem', () => {
    // senza questa catena (bozze.css la imposta solo da 64rem) il tabellone a blocchi usciva alto 0 e la pagina restava vuota
    const start = adattabile.indexOf('@media (min-width: 40.01rem) {');
    expect(start).toBeGreaterThanOrEqual(0);
    const block = adattabile.slice(start);
    expect(block).toMatch(/\.app-main:has\(> \.live\) \{[^}]*display: flex;[^}]*flex-direction: column;[^}]*overflow: hidden;/);
    expect(block).toMatch(/\.app-main > \.live \{[^}]*flex: 1 1 0;[^}]*min-height: 0;/);
  });
});
