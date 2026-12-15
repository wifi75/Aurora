import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const strip = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, '');
const grid = strip(readFileSync('src/styles/decode-grid.css', 'utf8'));
const onair = strip(readFileSync('src/styles/onair.css', 'utf8'));

describe('Attivita\' di banda a griglia: celle nelle colonne dei titoli (#207)', () => {
  it('le regole vecchie spostano l\'ultima cella di una riga in colonna 4 (finestra stretta)', () => {
    // se sparisce questa regola il ripristino resta comunque innocuo; la prova serve a ricordare perche' c'e'
    expect(onair).toMatch(/\.decode-row > span:last-child\s*\{[^}]*grid-area:\s*1 \/ 4/);
  });

  it('a griglia ogni cella torna al posto automatico, con precedenza sulle regole vecchie', () => {
    const rule = grid.match(/\.decode-list\.decode-list--cols > \.decode-row > \.dl-cell\s*\{([^}]*)\}/);
    expect(rule?.[1]).toMatch(/grid-area:\s*auto\s*!important/);
  });
});
