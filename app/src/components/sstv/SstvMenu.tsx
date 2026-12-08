import type { ReactNode } from 'react';
import type { SstvSnapshot } from '../../api/client';
import { useT } from '../../i18n';
import { REMOTE_HOST } from '../../lib/phone';
import { openSettingsWindow } from '../../lib/settingsWindow';
import { Icon } from '../Icon';
import { DigitalAdvancedMenu, DigitalModeFields, FamilySwitch, familyOf } from './Digital';

/**
 * Il menu laterale della pagina SSTV: UNA colonna a sinistra, uguale in «Ricevi» e in «Componi»; a destra c'e' solo il contenuto.
 * Dall'alto: Analogico | Digitale, Componi | Ricevi, Frequenza (banda e kHz), Modo (modo analogico, oppure robustezza e banda del digitale), in «Ricevi» la Vista (originale o pulita, dimensione reale),
 * solo in «Componi» la Trasmissione (Trasmetti, Annulla, Ripeti, Nuova) e in fondo le Impostazioni SSTV.
 * Il modo analogico e i comandi della trasmissione li disegna la vista attiva (ricezione o compositore) dentro gli spazi `setModeSlot`,
 * `setTxSlot` e `setEditSlot` con un portale: cosi' lo stato (modo scelto, composizione) resta dove sta.
 * Lo stile dei controlli e' uno solo: le variabili --sb-* di sstv.css.
 */
export function SstvMenu({
  snap,
  view,
  onView,
  onChanged,
  sending,
  freq,
  setModeSlot,
  setViewSlot,
  setTxSlot,
  setEditSlot,
  top,
}: {
  snap: SstvSnapshot | undefined;
  view: 'rx' | 'tx';
  onView: (v: 'rx' | 'tx') => void;
  onChanged: () => void;
  sending: boolean;
  freq: ReactNode;
  setModeSlot: (el: HTMLElement | null) => void;
  setViewSlot: (el: HTMLElement | null) => void;
  setTxSlot: (el: HTMLElement | null) => void;
  setEditSlot: (el: HTMLElement | null) => void;
  /** In cima al menu: la scelta del modo (SSTV, PSK...) e il pulsante della finestra a parte. */
  top?: ReactNode;
}) {
  const t = useT();
  const digital = snap ? familyOf(snap) === 'digital' : false;
  return (
    <aside className="sstv-menu" aria-label={t('sstv.title')}>
      {top ? <div className="sstv-menu-top">{top}</div> : null}
      <div className="sstv-menu-grp">{snap ? <FamilySwitch snap={snap} onChanged={onChanged} disabled={sending} /> : null}</div>
      <div className="sstv-menu-grp">
        <div className="sstv-views" role="tablist">
          <button type="button" role="tab" aria-selected={view === 'tx'} className={view === 'tx' ? 'on' : ''} title={t('sstv.view.tx')} onClick={() => onView('tx')}>
            {t('sstv.menu.compose')}
          </button>
          <button type="button" role="tab" aria-selected={view === 'rx'} className={view === 'rx' ? 'on' : ''} onClick={() => onView('rx')}>
            {t('sstv.view.rx')}
          </button>
        </div>
      </div>
      <section className="sstv-menu-grp" aria-label={t('sstv.menu.freq')}>
        <h2 className="sstv-menu-title">{t('sstv.menu.freq')}</h2>
        {freq}
      </section>
      <section className="sstv-menu-grp" aria-label={t('sstv.menu.mode')}>
        <h2 className="sstv-menu-title">{t('sstv.menu.mode')}</h2>
        {digital && snap ? (
          <div className="sstv-menu-mode">
            <DigitalModeFields snap={snap} onChanged={onChanged} disabled={sending} />
            <DigitalAdvancedMenu snap={snap} onChanged={onChanged} disabled={sending} />
          </div>
        ) : (
          <div className="sstv-menu-mode" ref={setModeSlot} />
        )}
      </section>
      {view === 'rx' ? (
        <section className="sstv-menu-grp" aria-label={t('sstv.menu.view')}>
          <h2 className="sstv-menu-title">{t('sstv.menu.view')}</h2>
          <div className="sstv-menu-view" ref={setViewSlot} />
        </section>
      ) : null}
      {view === 'tx' ? (
        <section className="sstv-menu-grp" aria-label={t('sstv.menu.tx')}>
          <h2 className="sstv-menu-title">{t('sstv.menu.tx')}</h2>
          <div className="sstv-menu-tx" ref={setTxSlot} />
          <div className="sstv-menu-edit" ref={setEditSlot} />
        </section>
      ) : null}
      {/* la rotella di sempre: apre le Impostazioni sulle schede dell'SSTV (finestra a parte, cosi' la pagina e l'ascolto restano) */}
      {REMOTE_HOST ? null : (
        <div className="sstv-menu-end">
          <button type="button" className="solo-btn sstv-gear" title={t('sstv.set.title')} onClick={() => openSettingsWindow('sstv')}>
            <Icon name="gear" />
            <span>{t('sstv.set.title')}</span>
          </button>
        </div>
      )}
    </aside>
  );
}
