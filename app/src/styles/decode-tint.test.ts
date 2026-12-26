import { describe, expect, it } from 'vitest';
import { readFileSync } from 'node:fs';

// i fogli di stile si leggono dal disco (le prove girano dalla cartella `app`)
const grid = readFileSync('src/styles/decode-grid.css', 'utf8');

describe('Tinta piena e righe con uno sfondo proprio', () => {
  // ogni riga con un suo sfondo chiaro o dedicato: li' l'etichetta deve restare la pillola piena (non il riquadro trasparente con il testo della tinta)
  const own = ['decode-row--me-cyan', 'decode-row--me-yellow', 'decode-row--hl-bg', 'decode-row--selected', 'decode-row--pin'];

  it('the transparent label of the full tint skips the rows that have their own background', () => {
    const rules = [...grid.matchAll(/(\.decode-list \.decode-row\.decode-row--tint-full:not\(([^)]*)\)[^{]*)\{/g)];
    expect(rules.length).toBeGreaterThanOrEqual(4);
    for (const m of rules) {
      for (const cls of own) expect(m[2], m[1]).toContain(cls);
    }
    expect(grid).toMatch(/decode-row--tint-full:not\([^)]*\) \.badge--tag \{/);
  });

  it('the country and distance take the row ink too: their container is muted grey in narrow windows', () => {
    expect(grid).toMatch(/decode-row--tint-full:not\([^)]*\) :is\([^)]*\.decode-where[^)]*\) \{\s*color: inherit;/);
  });

  it('the soft tint skips them too', () => {
    const soft = [...grid.matchAll(/\.decode-row--tint:not\(([^)]*)\)/g)];
    expect(soft.length).toBeGreaterThanOrEqual(2);
    for (const m of soft) for (const cls of own) expect(m[1]).toContain(cls);
  });

  it('the DX highlight is only an outline: it does not switch the tint off', () => {
    expect(grid).not.toMatch(/:not\([^)]*decode-row--dx/);
  });
});
