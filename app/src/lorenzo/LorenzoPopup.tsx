import { useEffect, useRef, useState } from 'react';
import { flagCode } from '../lib/flags';
import { useT } from '../i18n';
import { usePrefs } from '../lib/prefs';
import { colorsOf, kindLabel } from './LorenzoWindow';
import { LORENZO_POPUP_KEY, closeLorenzoWindow, requestReply, useLorenzoPrefs, type PopupAlert } from './model';

function readPopups(): PopupAlert[] {
  try {
    const v = JSON.parse(localStorage.getItem(LORENZO_POPUP_KEY) ?? '[]') as unknown;
    return Array.isArray(v) ? (v as PopupAlert[]).filter((a) => a && typeof a.call === 'string' && Number.isFinite(a.at)) : [];
  } catch {
    return [];
  }
}

/**
 * La finestrella degli avvisi di Lorenzo (`#/finestra/lorenzopop`): gli ultimi arrivi con la regola «Popup», il piu' recente in cima. Si
 * ridimensiona e si sposta (barretta in alto); nel programma Windows sta sempre davanti. «Chiama» lo esegue la finestra principale.
 */
export function LorenzoPopup() {
  const t = useT();
  const prefs = useLorenzoPrefs((s) => s.prefs);
  // spegnendo Lorenzo nelle Impostazioni anche la finestrella si chiude
  const on = usePrefs((s) => s.prefs.lorenzo);
  const wasOn = useRef(on);
  useEffect(() => {
    if (wasOn.current && !on) closeLorenzoWindow();
    wasOn.current = on;
  }, [on]);
  const colors = colorsOf(prefs);
  const [list, setList] = useState<PopupAlert[]>(readPopups);
  useEffect(() => {
    document.title = `Lorenzo - ${t('lor.popupWin')}`;
    const on = (e: StorageEvent) => {
      if (e.key === LORENZO_POPUP_KEY) setList(readPopups());
    };
    window.addEventListener('storage', on);
    return () => window.removeEventListener('storage', on);
  }, [t]);
  const clear = () => {
    localStorage.setItem(LORENZO_POPUP_KEY, '[]');
    setList([]);
  };
  return (
    <div className="lor lor-pop">
      <header className="lor-head lor-pop-head" data-tauri-drag-region>
        <span className="lor-logo" aria-hidden="true" data-tauri-drag-region />
        <h1 className="lor-title" data-tauri-drag-region>
          {t('lor.popupWin')}
        </h1>
        <button type="button" className="lor-btn" onClick={clear}>
          {t('lor.popupClear')}
        </button>
        <button type="button" className="lor-btn" aria-label={t('lor.close')} onClick={closeLorenzoWindow}>
          ×
        </button>
      </header>
      <ul className="lor-list lor-pop-list">
        {list.length === 0 ? <li className="lor-empty">{t('lor.empty')}</li> : null}
        {list.map((a) => {
          const code = flagCode(a.country ?? undefined);
          return (
            <li key={a.call} className="lor-card lor-card--tile" style={{ '--k': colors[a.kind] } as React.CSSProperties} onDoubleClick={() => requestReply(a.decodeId)}>
              <span className="lor-flag">{code ? <span className={`fi fi-${code}`} aria-hidden="true" /> : null}</span>
              <span className="lor-main">
                <span className="lor-call">{a.call}</span>
                <span className="lor-country">
                  {a.country ?? '—'} · {a.band ?? '—'} · {a.snr} dB · {new Date(a.at).toISOString().slice(11, 16)}
                </span>
                <span className="lor-kinds">
                  <span className="lor-tag" style={{ '--k': colors[a.kind] } as React.CSSProperties}>
                    {t(kindLabel(a.kind))}
                  </span>
                </span>
              </span>
              <button type="button" className="lor-btn lor-btn--go" title={t('tip.lor.reply')} onClick={() => requestReply(a.decodeId)}>
                {t('lor.reply')}
              </button>
            </li>
          );
        })}
      </ul>
    </div>
  );
}
