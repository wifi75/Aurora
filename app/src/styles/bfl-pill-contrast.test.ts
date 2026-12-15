import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

const strip = (s: string) => s.replace(/\/\*[\s\S]*?\*\//g, '');
const files = ['onair.css', 'pulsanti-tema-scuro.css'].map((f) => strip(readFileSync(`src/styles/${f}`, 'utf8')));

describe('Attivita\' di banda: chip dei filtri accesi leggibili in ogni tema (#199)', () => {
  it('ogni regola di .bfl-pill--on prende il testo da --accent-ink, mai da un colore fisso', () => {
    const rules = files.flatMap((css) => [...css.matchAll(/[^{}]*\.bfl-pill--on[^{]*\{([^}]*)\}/g)].map((m) => m[1] ?? ''));
    expect(rules.length).toBeGreaterThan(0);
    for (const body of rules) {
      const color = body.match(/(?:^|;)\s*color:\s*([^;!]+)/);
      if (color) expect(color[1]?.trim()).toBe('var(--accent-ink)');
    }
  });
});
