import type { CSSProperties } from 'react';
import { useT, type Key } from '../i18n';
import { activateLayout, inkFor, useNamedLayouts, type NameError, type NamedLayout } from '../lib/namedLayouts';
import { toast } from '../lib/toast';

/** Stile di un pulsante: il colore scelto come fondo e il testo (nero o bianco) che ci si legge sopra. */
export function layoutButtonStyle(color: string | null): CSSProperties | undefined {
  return color ? { background: color, borderColor: color, color: inkFor(color) } : undefined;
}

/** Il testo dell'errore di un nome non valido. */
export function nameErrorKey(err: NameError): Key {
  return `lay.err.${err}` as Key;
}

/**
 * I pulsanti delle disposizioni con nome nella barra in alto della pagina FT8 (#247): un clic mette la disposizione e ricarica la pagina; «+» salva
 * quella di adesso con un nome. Non si vede se non e' acceso in Impostazioni › Aspetto e avvisi › Finestre.
 */
export function NamedLayoutsBar() {
  const t = useT();
  const show = useNamedLayouts((s) => s.show);
  const items = useNamedLayouts((s) => s.items);
  if (!show) return null;

  const apply = (l: NamedLayout) => {
    toast(t('lay.loading', { name: l.name }), 'ok');
    void activateLayout(l.id);
  };
  const add = () => {
    const name = window.prompt(t('lay.namePrompt'), '');
    if (name === null) return;
    const err = useNamedLayouts.getState().add(name, null);
    if (err) toast(t(nameErrorKey(err)), 'error');
    else toast(t('lay.saved', { name: name.trim() }), 'ok');
  };

  return (
    <div className="lay-bar" role="group" aria-label={t('lay.title')}>
      {items.map((l) => (
        <button key={l.id} type="button" className="lay-btn" style={layoutButtonStyle(l.color)} title={t('lay.applyTip', { name: l.name })} onClick={() => apply(l)}>
          {l.name}
        </button>
      ))}
      <button type="button" className="lay-btn lay-btn--add" title={t('lay.addTip')} aria-label={t('lay.addTip')} onClick={add}>
        +
      </button>
    </div>
  );
}
