import { readFileSync } from 'node:fs';
import { describe, expect, it } from 'vitest';

/** Il corpo di tutti i blocchi `@media <query> { ... }` del foglio, uno dopo l'altro (le parentesi graffe si contano, i blocchi possono avere regole dentro). */
function mediaBodies(css: string, query: string): string {
  const head = `@media ${query} {`;
  let out = '';
  let from = 0;
  for (;;) {
    const at = css.indexOf(head, from);
    if (at < 0) return out;
    let depth = 1;
    let i = at + head.length;
    while (i < css.length && depth > 0) {
      if (css[i] === '{') depth += 1;
      else if (css[i] === '}') depth -= 1;
      i += 1;
    }
    out += css.slice(at + head.length, i - 1) + '\n';
    from = i;
  }
}

// Pagina SSTV (menu laterale a sinistra, contenuto a destra): le informazioni della ricezione stanno nella colonna di destra, l'immagine ricevuta grande
// a sinistra di quella colonna; con una colonna sola (finestra stretta) tutto va in colonna e l'immagine sta sopra.
describe('SSTV: disposizione della pagina', () => {
  const css = readFileSync('src/styles/sstv.css', 'utf8');
  const wide = mediaBodies(css, '(min-width: 1180px) and (min-height: 640px)');
  const narrow = mediaBodies(css, '(max-width: 820px)');
  const S = '.sstv-page:not(.sstv-page--solo)';

  it('il menu laterale sta nella prima colonna (264 px), il contenuto nella seconda; con una colonna sola tutto va in colonna e il menu sopra', () => {
    expect(css).toMatch(/\.sstv-layout \{ display: grid; grid-template-columns: var\(--sstv-menu-w, 264px\) minmax\(0, 1fr\);/);
    expect(css).toMatch(/\.sstv-layout > \.sstv-menu \{ grid-column: 1; grid-row: 1; \}/);
    expect(css).toMatch(/\.sstv-layout > \.sstv-body > \.sstv-main \{ grid-column: 2; grid-row: 1; \}/);
    // le cronologie stanno sotto, larghe quanto la pagina
    expect(css).toMatch(/\.sstv-layout > \.sstv-body > \.sstv-side-col \{ grid-column: 1 \/ -1; \}/);
    // finestra stretta: una colonna sola per la pagina, per la ricezione e per il compositore; menu e contenuto uno sotto l'altro
    expect(narrow).toMatch(/\.sstv-layout \{ grid-template-columns: minmax\(0, 1fr\); \}/);
    expect(narrow).toMatch(/\.sstv-layout > \.sstv-body > \.sstv-main, \.sstv-layout > \.sstv-menu \{ grid-column: 1; grid-row: auto; \}/);
    expect(narrow).toMatch(/\.sstv-rx, \.sstv-editor \{ grid-template-columns: minmax\(0, 1fr\); \}/);
    // le informazioni stanno prima dell'immagine solo nella fascia intermedia; con una colonna sola e a schermo largo seguono l'ordine della pagina
    expect(css).toMatch(/\.sstv-rx \.sstv-side \{ order: -1; \}/);
    expect(narrow).toMatch(/\.sstv-rx \.sstv-side \{ order: 0; \}/);
    expect(wide).toContain(`${S} .sstv-rx .sstv-side { order: 0;`);
  });

  it('a schermo largo il visore ha la colonna fissa di destra (400 px) e il blocco e\' centrato; il menu segue con lo spostamento calcolato', () => {
    // ricezione e compositore hanno la stessa struttura: immagine (larga quanto serve) + colonna di destra da 400 px, centrate
    expect(wide).toContain(`${S} .sstv-rx--log { height: 100%; grid-template-columns: max-content 400px; justify-content: safe center;`);
    expect(wide).toContain(`${S} .sstv-editor { flex: 1 0 auto; min-height: 100%; grid-template-columns: max-content 400px; justify-content: safe center;`);
    expect(wide).toContain(`${S} .sstv-menu { transform: translateX(var(--sstv-shift, 0px)); }`);
    // la larghezza dell'immagine e' quella dello spazio che resta (meno la colonna da 400 px) e non supera l'altezza utile in 4:3
    expect(wide).toMatch(/--sstv-main-w: max\(12rem, min\(calc\(100cqw - 400px - 0\.8rem\), calc\(\(100cqh - var\(--sstv-below, 8\.5rem\)\) \* 4 \/ 3\)\)\);/);
    // il riquadro principale scorre da solo se non basta lo spazio, e in Trasmetti riserva anche lo spazio dello spettro e della cascata
    expect(wide).toMatch(/\.sstv-main \{\s*container-type: size; overflow: auto;/);
    // Trasmetti ha la stessa disposizione di Ricevi (#189): nessuno spazio in piu' sotto l'anteprima, quindi anteprima grande quanto l'immagine in ricezione
    expect(wide).not.toContain('.sstv-composer) { --sstv-below');
    // ricezione digitale: l'indicatore di sintonia e' piu' alto, lo spazio riservato sotto l'immagine e' maggiore (la riga di stato resta in vista);
    // lo spettro del segnale trasmesso non conta (sta sopra la striscia di ricezione, alto uguale)
    expect(wide).toContain(`${S} .sstv-main:has(> div:not([hidden]) .sstv-dtune:not(.sstv-dtune--tx)) { --sstv-below: 13.5rem; }`);
    // l'anteprima di Trasmetti prende la larghezza come l'immagine in ricezione (anche quella scelta a mano) e la riga di stato sta in fondo, su una riga
    expect(wide).toContain(`${S} .sstv-previewcard { flex: none; width: var(--mv-w, var(--sstv-main-w)); max-width: none; }`);
    expect(wide).toContain(`${S} .sstv-center .sstv-statusbar { margin-top: auto; }`);
    expect(wide).toContain(`${S} .sstv-center .sstv-statusbar { flex-wrap: nowrap; }`);
  });

  // la finestra dell'immagine non si allunga su tutta la colonna: resta a 4:3 (segnalazione del proprietario, 2026-11-24)
  it("lo schermo dell'immagine e' sempre 4:3 e la scheda laterale e' alta quanto il suo contenuto, col log che prende il resto della colonna", () => {
    expect(css).toMatch(/\.sstv-rx \.sstv-screen \{[^}]*max-width: var\(--sstv-art-w\);[^}]*aspect-ratio: 4 \/ 3 !important;/);
    // a schermo largo la larghezza dello schermo viene dal riquadro (o dal calcolo) e l'altezza segue il rapporto
    expect(wide).toContain(`${S} .sstv-rx .sstv-screen:not(.sstv-screen--native) { flex: none; width: var(--mv-w, var(--sstv-main-w)); max-width: none; height: auto; }`);
    // la colonna di destra e' una colonna: scheda del modo (non si allunga, flex: none) e sotto il log che occupa il resto
    expect(wide).toContain(`${S} .sstv-rx-aside { display: flex; flex-direction: column;`);
    expect(wide).toContain(`${S} .sstv-rx .sstv-side { order: 0; align-self: stretch; flex: none; }`);
    expect(wide).toMatch(/\.sstv-rx \.sstv-log \{[^}]*flex: 1 1 auto;/);
    // la scheda a destra del compositore non allunga la pagina: scorre solo il corpo della scheda
    expect(wide).toContain(`${S} .sstv-editor .sstv-tabs-panel { overflow: hidden; min-height: 0; }`);
    expect(wide).toMatch(/\.sstv-editor \.sstv-tabbody \{[^}]*overflow-y: auto;/);
  });

  // i riquadri dell'immagine e della sintonia (e lo spazio dello spettro di Trasmetti) si spostano e allargano a mano solo a schermo grande
  it("i riquadri spostabili hanno le maniglie solo a schermo largo e si muovono con le variabili --mv-*; lo spazio dello spettro in trasmissione e' sempre riservato", () => {
    // senza lo schermo largo le maniglie sono nascoste
    expect(css).toMatch(/\.sstv-grip, \.sstv-rs \{ display: none; \}/);
    expect(wide).toContain(`${S} .sstv-grip { display: block; position: absolute;`);
    expect(wide).toContain(`${S} .sstv-rs { display: block; position: absolute;`);
    expect(wide).toContain(`${S} .sstv-movable { transform: translate(var(--mv-x, 0px), var(--mv-y, 0px)); }`);
    expect(wide).toContain(`${S} .sstv-movable--tune { width: var(--mv-w, 100%); contain: inline-size; }`);
    // spettro e cascata del segnale trasmesso: stanno sopra la striscia di ricezione (nascosta, tiene la misura), l'altezza non cambia trasmettendo
    expect(css).toMatch(/\.sstv-txspec-slot\.is-sending \.sstv-txspec-rx \{ visibility: hidden; \}/);
    expect(css).toMatch(/\.sstv-txspec-tx \{ position: absolute; inset: 0;/);
    expect(css).toMatch(/\.sstv-txspec-slot--bare \{ min-height: 76px; \}/);
  });

  // le frecce di scorrimento spente non tengono occupato il lato sinistro: le miniature partono dal bordo (richiesta del proprietario)
  it('le frecce spente delle miniature non occupano posto', () => {
    expect(css).toMatch(/\.sstv-strip-wrap:not\(:has\(\.sstv-strip-arrow:not\(:disabled\)\)\) \.sstv-strip-arrow \{ display: none; \}/);
  });
});
