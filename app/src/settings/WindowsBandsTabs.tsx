import { useState } from 'react';
import { useT } from '../i18n';
import { useBandFilter } from '../lib/bandFilter';
import { BAND_NAMES } from '../lib/format';
import { defaultLayout, saveLayout } from '../lib/layout';
import { browserStorage } from '../lib/theme';
import { Help } from './common';
import { attachAll } from '../lib/detached';
import { WhereGroups } from './WhereTab';
import { NamedLayoutsGroup } from './NamedLayouts';
import { Actions, Field, Group, Notes, Page, Cells } from './layout';
import { useEditLayout } from '../lib/bottomLayout';
import { clearLayouts } from '../lib/resetLayouts';
import { toast } from '../lib/toast';

/** Scheda Finestre: ripristina la disposizione dei pannelli. */
export function WindowsTab() {
  const t = useT();
  const [note, setNote] = useState('');
  const editLayout = useEditLayout((s) => s.on);
  return (
    <Page>
      <WhereGroups />
      {/* le finestre della pagina FT8 (prima in Aspetto): sposta e ridimensiona, e il ripristino di TUTTE le disposizioni salvate */}
      <Group title={t('ap.board')}>
        <Cells>
          <Field label={t('ap.boardEdit')} hint={t('tip.ap.boardEdit')} wide>
            <input type="checkbox" checked={editLayout} onChange={(e) => useEditLayout.getState().set(e.target.checked)} />
          </Field>
          <Field label={t('ap.boardReset')} hint={t('tip.ap.boardReset')} wide>
            <button
              type="button"
              className="glass chip"
              onClick={() => {
                if (!window.confirm(t('ap.boardResetAsk'))) return;
                // si tolgono tutte le disposizioni salvate (anche dal server delle preferenze) e si ricarica: ogni pagina riparte da quella iniziale
                clearLayouts(window.localStorage);
                toast(t('ap.boardResetDone'), 'ok');
                window.setTimeout(() => window.location.reload(), 1600);
              }}
            >
              {t('ap.boardResetBtn')}
            </button>
          </Field>
        </Cells>
      </Group>
      <NamedLayoutsGroup />
      <Group title={t('tab.windows')}>
        <Actions>
          <button title={t('tip.ui.reset')}
            type="button"
            className="glass"
            onClick={() => {
              // tutto come all'inizio: disposizione di partenza, niente nascosto e niente in finestre a parte
              saveLayout(browserStorage(), defaultLayout());
              attachAll();
              setNote(t('win.done'));
            }}
          >
            {t('win.reset')}
          </button>
        </Actions>
        <p className="live-note sx-message" role="status">
          {note}
        </p>
      </Group>
      <Notes span={2}>
        <Help>{t('win.help')}</Help>
      </Notes>
    </Page>
  );
}

/** Scheda Bande: quali bande compaiono nella barra della stazione (effetto immediato). */
export function BandsTab() {
  const t = useT();
  const bands = useBandFilter((s) => s.bands);
  const { toggle, reset } = useBandFilter.getState();
  return (
    <Page>
      <Group title={t('tab.bands')} span={3}>
        <div className="band-choice">
          {BAND_NAMES.map((name) => (
            <label key={name} className={`glass${bands.includes(name) ? ' glass--on' : ''}`}>
              <input title={t('tip.ui.bandShown')} type="checkbox" checked={bands.includes(name)} onChange={() => toggle(name)} aria-label={name} />
              <span>{name}</span>
            </label>
          ))}
        </div>
        <Actions>
          <button title={t('tip.ui.allBands')} type="button" className="glass" onClick={reset}>
            {t('bands.all')}
          </button>
        </Actions>
      </Group>
      <Notes span={3}>
        <Help>{t('bands.help')}</Help>
      </Notes>
    </Page>
  );
}
