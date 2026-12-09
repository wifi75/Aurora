import { useEffect, useRef } from 'react';
import { useT } from '../i18n';
import { usePrefs } from '../lib/prefs';
import { LorenzoDemo } from './demo';
import { closeLorenzoWindow } from './model';
import { LorenzoWindow } from './LorenzoWindow';

/** La finestra a parte di Lorenzo: con l'opzione spenta dice solo dove accenderla. `?demo=1`: la prova a schermo con dati finti. */
export function LorenzoPage() {
  const t = useT();
  const on = usePrefs((s) => s.prefs.lorenzo);
  // spegnendo Lorenzo nelle Impostazioni (altra finestra) questa si chiude da sola
  const wasOn = useRef(on);
  useEffect(() => {
    if (wasOn.current && !on && new URLSearchParams(location.search).get('demo') !== '1') closeLorenzoWindow();
    wasOn.current = on;
  }, [on]);
  if (new URLSearchParams(location.search).get('demo') === '1') return <LorenzoDemo />;
  if (!on) return <p className="lor-off">{t('tip.lor.set.enable')}</p>;
  return <LorenzoWindow />;
}
